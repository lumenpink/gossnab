//! Webhook do GitHub e despacho do publish da dev (Ticket #94).
//!
//! O GitHub não publica artefato nenhum — só avisa. Este módulo é a
//! ponta do Gossnab no contrato com o kombinat#58: valida a
//! assinatura e os fatos do evento `check_suite`, decide (função
//! pura) e despacha exatamente uma vez por (repo, SHA) a ordem
//! `kn publish crate --repo <dono/nome> --sha <sha>` pro Kombinat.
//! Webhook perdido é coberto pela reconciliação por polling no fim
//! deste módulo: mesma decisão, mesma idempotência.

use crate::models::AppState;
use axum::http::StatusCode;
use sha2::{Digest, Sha256};
use std::sync::Arc;

// ---------- HMAC-SHA256 (RFC 2104 sobre a crate sha2) ----------

fn hmac_sha256(secret: &[u8], body: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut key = [0u8; BLOCK];
    if secret.len() > BLOCK {
        let hashed = Sha256::digest(secret);
        key[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key[..secret.len()].copy_from_slice(secret);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(body);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let result = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&result);
    out
}

/// HMAC-SHA256 em hex minúsculo — o formato do header
/// `X-Hub-Signature-256` do GitHub (sem o prefixo `sha256=`).
pub fn hmac_sha256_hex(secret: &str, body: &[u8]) -> String {
    hmac_sha256(secret.as_bytes(), body)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// Confere o header `X-Hub-Signature-256` (`sha256=<hex>`) contra o
/// corpo bruto recebido. Header ausente ou malformado é inválido.
pub fn verify_github_signature(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    let Some(header) = header else {
        return false;
    };
    let Some(hex_part) = header.trim().strip_prefix("sha256=") else {
        return false;
    };
    if hex_part.len() != 64 {
        return false;
    }
    let expected = hmac_sha256(secret.as_bytes(), body);
    // Compara em tempo constante sobre os bytes decodificados.
    let provided: Option<Vec<u8>> = (0..hex_part.len())
        .step_by(2)
        .map(|i| {
            hex_part
                .get(i..i + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect();
    match provided {
        Some(bytes) => constant_time_eq(&bytes, &expected),
        None => false,
    }
}

// ---------- Fatos do evento ----------

/// Fatos extraídos de um evento `check_suite` do GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSuiteFacts {
    pub repo_full_name: String,
    pub owner: String,
    pub repo: String,
    pub sha: String,
    pub conclusion: Option<String>,
    pub action: Option<String>,
    /// `head_commit.id` presente e diferente de `head_sha`.
    pub divergent_sha: bool,
}

/// Extrai os fatos de um payload com `check_suite`; `None` quando o
/// payload não é um evento de check suite.
pub fn parse_check_suite_event(payload: &serde_json::Value) -> Option<CheckSuiteFacts> {
    let suite = payload.get("check_suite")?;
    let full_name = payload["repository"]["full_name"].as_str()?.to_string();
    let (owner, repo) = match full_name.split_once('/') {
        Some((o, r)) => (o.to_string(), r.to_string()),
        None => (String::new(), full_name.clone()),
    };
    let sha = suite["head_sha"].as_str().unwrap_or("").to_string();
    let head_commit_id = suite["head_commit"]["id"].as_str();
    Some(CheckSuiteFacts {
        repo_full_name: full_name,
        owner,
        repo,
        divergent_sha: head_commit_id.is_some_and(|id| id != sha),
        sha,
        conclusion: suite["conclusion"].as_str().map(|s| s.to_string()),
        action: payload["action"].as_str().map(|s| s.to_string()),
    })
}

// ---------- Decisão (pura) ----------

/// Motivo nomeado de um evento não gerar despacho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreReason {
    NotCompleted,
    NotGreen,
    UnknownRepo,
    InvalidSha,
    DivergentSha,
    AlreadyDispatched,
}

impl std::fmt::Display for IgnoreReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            IgnoreReason::NotCompleted => "check suite ainda não concluída",
            IgnoreReason::NotGreen => "checks não estão verdes",
            IgnoreReason::UnknownRepo => "repo não catalogado no Gossnab",
            IgnoreReason::InvalidSha => "SHA inválido (esperado hex de 40 caracteres)",
            IgnoreReason::DivergentSha => "head_sha diverge de head_commit.id",
            IgnoreReason::AlreadyDispatched => "SHA já despachado (idempotência)",
        };
        write!(f, "{}", s)
    }
}

/// Decisão sobre um evento: despachar o publish da dev ou ignorar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishDecision {
    Dispatch {
        app: String,
        repo_full_name: String,
        sha: String,
    },
    Ignore(IgnoreReason),
}

fn is_full_sha(sha: &str) -> bool {
    sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit())
}

/// A decisão pura do contrato: `Dispatch` só quando a suíte
/// concluiu verde, o repo é catalogado, o SHA é íntegro e o despacho
/// ainda não existe.
pub fn decide_publish_dispatch(
    facts: &CheckSuiteFacts,
    repo_known: bool,
    already_dispatched: bool,
) -> PublishDecision {
    if facts.action.as_deref() != Some("completed") {
        return PublishDecision::Ignore(IgnoreReason::NotCompleted);
    }
    if facts.conclusion.as_deref() != Some("success") {
        return PublishDecision::Ignore(IgnoreReason::NotGreen);
    }
    if !repo_known {
        return PublishDecision::Ignore(IgnoreReason::UnknownRepo);
    }
    if !is_full_sha(&facts.sha) {
        return PublishDecision::Ignore(IgnoreReason::InvalidSha);
    }
    if facts.divergent_sha {
        return PublishDecision::Ignore(IgnoreReason::DivergentSha);
    }
    if already_dispatched {
        return PublishDecision::Ignore(IgnoreReason::AlreadyDispatched);
    }
    PublishDecision::Dispatch {
        app: facts.repo.clone(),
        repo_full_name: facts.repo_full_name.clone(),
        sha: facts.sha.clone(),
    }
}

/// Argumentos exatos do despacho pro Kombinat (contrato #94 ↔ #58).
pub fn kn_args_for_publish(repo_full_name: &str, sha: &str) -> Vec<String> {
    vec![
        "publish".to_string(),
        "crate".to_string(),
        "--repo".to_string(),
        repo_full_name.to_string(),
        "--sha".to_string(),
        sha.to_string(),
    ]
}

// ---------- Processamento (webhook e reconciliação usam o mesmo) ----------

fn repo_is_cataloged(state: &Arc<AppState>, facts: &CheckSuiteFacts) -> bool {
    if let Some(ref db) = state.db {
        if let Ok(repos) = db.get_all_repos() {
            return repos
                .iter()
                .any(|r| r.name == facts.repo || r.slug == facts.repo_full_name);
        }
    }
    let catalog = state.catalog_repos.read().unwrap();
    catalog.contains_key(&facts.repo) || catalog.contains_key(&facts.repo_full_name)
}

/// Aplica a decisão a um evento: resolve catálogo e idempotência no
/// estado persistido e, no `Dispatch`, enfileira a ordem pro
/// Kombinat. É o caminho único do webhook e da reconciliação.
pub fn process_github_event(state: &Arc<AppState>, facts: &CheckSuiteFacts) -> PublishDecision {
    let known = repo_is_cataloged(state, facts);
    let already = state
        .db
        .as_ref()
        .map(|db| db.dispatch_exists(&facts.repo, "publish-dev", &facts.sha))
        .unwrap_or(false);
    let decision = decide_publish_dispatch(facts, known, already);
    if let PublishDecision::Dispatch {
        app,
        repo_full_name,
        sha,
    } = &decision
    {
        let id = crate::enqueue_and_spawn_kn(
            state,
            app,
            sha,
            "dev",
            "publish-dev",
            kn_args_for_publish(repo_full_name, sha),
        );
        eprintln!(
            "★ [WEBHOOK/GITHUB] publish da dev despachado: {} @ {} (dispatch {})",
            repo_full_name, sha, id
        );
    }
    decision
}

/// Núcleo do handler HTTP, sem extractors: fail-closed sem segredo,
/// 401 sem assinatura válida, 400 sem JSON, 202 no resto (a decisão
/// acompanha o retorno para log e teste).
pub fn handle_github_webhook(
    state: &Arc<AppState>,
    secret: Option<&str>,
    event: Option<&str>,
    signature: Option<&str>,
    body: &[u8],
) -> (StatusCode, Option<PublishDecision>) {
    let Some(secret) = secret.filter(|s| !s.trim().is_empty()) else {
        // Fail-closed: sem segredo configurado o endpoint não aceita nada.
        return (StatusCode::SERVICE_UNAVAILABLE, None);
    };
    if !verify_github_signature(secret, body, signature) {
        return (StatusCode::UNAUTHORIZED, None);
    }
    if event != Some("check_suite") {
        return (StatusCode::ACCEPTED, None);
    }
    let Ok(payload) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (StatusCode::BAD_REQUEST, None);
    };
    let Some(facts) = parse_check_suite_event(&payload) else {
        return (StatusCode::ACCEPTED, None);
    };
    let decision = process_github_event(state, &facts);
    match &decision {
        PublishDecision::Ignore(reason) => {
            eprintln!(
                "★ [WEBHOOK/GITHUB] check_suite de {} @ {} sem despacho: {}",
                facts.repo_full_name, facts.sha, reason
            );
        }
        PublishDecision::Dispatch { .. } => {}
    }
    (StatusCode::ACCEPTED, Some(decision))
}

// ---------- Reconciliação: webhook perdido, polling cobre ----------

/// Busca as check suites recentes de um repo na API do GitHub e
/// devolve os fatos no mesmo formato do webhook. Token opcional via
/// env `GITHUB_TOKEN` (os espelhos são públicos; o token só folga o
/// limite de taxa).
pub fn fetch_check_suites(owner: &str, repo: &str) -> Result<Vec<CheckSuiteFacts>, String> {
    let url = format!(
        "https://api.github.com/repos/{}/{}/check-suites?per_page=30",
        owner, repo
    );
    let mut req = ureq::get(&url)
        .header("User-Agent", "gossnab/1.0.0")
        .header("Accept", "application/vnd.github+json");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.trim().is_empty() {
            req = req.header("Authorization", format!("Bearer {}", token));
        }
    }
    let mut resp = req.call().map_err(|e| {
        format!(
            "Falha ao consultar check-suites de {}/{}: {}",
            owner, repo, e
        )
    })?;
    let body: serde_json::Value = resp.body_mut().read_json().map_err(|e| {
        format!(
            "Falha ao interpretar check-suites de {}/{}: {}",
            owner, repo, e
        )
    })?;
    Ok(parse_check_suites_response(owner, repo, &body))
}

/// Converte a resposta de `GET /repos/{owner}/{repo}/check-suites`
/// nos mesmos fatos que o webhook produz (peça pura, testável).
pub fn parse_check_suites_response(
    owner: &str,
    repo: &str,
    body: &serde_json::Value,
) -> Vec<CheckSuiteFacts> {
    let mut facts = Vec::new();
    if let Some(suites) = body["check_suites"].as_array() {
        for suite in suites {
            let sha = suite["head_sha"].as_str().unwrap_or("").to_string();
            let head_commit_id = suite["head_commit"]["id"].as_str();
            facts.push(CheckSuiteFacts {
                repo_full_name: format!("{}/{}", owner, repo),
                owner: owner.to_string(),
                repo: repo.to_string(),
                divergent_sha: head_commit_id.is_some_and(|id| id != sha),
                sha,
                conclusion: suite["conclusion"].as_str().map(|s| s.to_string()),
                action: if suite["status"].as_str() == Some("completed") {
                    Some("completed".to_string())
                } else {
                    suite["status"].as_str().map(|s| s.to_string())
                },
            });
        }
    }
    facts
}

/// Um tique da reconciliação do GitHub: para cada repo catalogado,
/// confere as check suites recentes e aplica a mesma decisão do
/// webhook (que é idempotente). Erro num repo é logado e não derruba
/// os demais — polling só reconcilia, com orçamento de carga.
pub fn run_github_reconcile_tick(state: &Arc<AppState>) {
    let Some(ref db) = state.db else {
        return;
    };
    let repos = db.get_all_repos().unwrap_or_default();
    let mut seen: Vec<String> = Vec::new();
    for entry in &repos {
        if seen.contains(&entry.name) {
            continue;
        }
        seen.push(entry.name.clone());
        // O espelho no GitHub vive sob a proprietária dos espelhos.
        let owner = crate::scaffold::DEFAULT_MIRROR_OWNER;
        match fetch_check_suites(owner, &entry.name) {
            Ok(suites) => {
                for facts in &suites {
                    let decision = process_github_event(state, facts);
                    if matches!(decision, PublishDecision::Dispatch { .. }) {
                        eprintln!(
                            "★ [RECONCILIAÇÃO/GITHUB] webhook perdido recuperado: {} @ {}",
                            facts.repo_full_name, facts.sha
                        );
                    }
                }
            }
            Err(e) => {
                eprintln!("★ [RECONCILIAÇÃO/GITHUB] {}: {}", entry.name, e);
            }
        }
    }
}

// ---------- Notificação explícita de CI pronta (Ticket #111) ----------
//
// A última fase da CI (job `notify`, molde no #112) avisa uma única
// vez por (repo, SHA), com o manifesto de artefatos — contrato em
// docs/api-and-contracts.md §4.2.1. Este bloco é a ponta do
// receptor: parse com validação na borda (erros nomeados, recusa
// total), decisão pura e o caminho único de processamento, usado
// pelo webhook (`ci_ready`) e pela recuperação (pull do manifesto
// publicado na URL padronizada) — mesma decisão, mesma idempotência.

/// Um artefato do manifesto de CI pronta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactEntry {
    pub artifact_type: String,
    pub name: String,
    pub version: String,
    pub location: String,
    pub digest: String,
}

/// Fatos validados de uma notificação `ci_ready`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiReadyFacts {
    pub repo_full_name: String,
    pub owner: String,
    pub repo: String,
    pub sha: String,
    pub artifacts: Vec<ArtifactEntry>,
}

impl CiReadyFacts {
    /// O manifesto inclui um artefato de crate (publish da dev)?
    pub fn has_crate(&self) -> bool {
        self.artifacts.iter().any(|a| a.artifact_type == "crate")
    }

    /// A versão única dos artefatos de entrega (o parse garante que
    /// todos compartilham uma só); `None` quando não há entrega.
    pub fn delivery_version(&self) -> Option<&str> {
        self.artifacts
            .iter()
            .find(|a| a.artifact_type != "crate")
            .map(|a| a.version.as_str())
    }
}

const CI_READY_ARTIFACT_TYPES: [&str; 5] = ["crate", "image", "apk", "binary", "site"];

fn is_sha256_digest(digest: &str) -> bool {
    match digest.strip_prefix("sha256:") {
        Some(hex) => hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()),
        None => false,
    }
}

/// Parse e validação do payload `ci_ready` (parse, don't validate:
/// quem sai daqui é fato íntegro). Qualquer falha é um erro nomeado
/// `ERR_CI_READY_*` e recusa a notificação inteira — sem despacho
/// parcial.
pub fn parse_ci_ready_notification(payload: &serde_json::Value) -> Result<CiReadyFacts, String> {
    let full_name = payload["repo"].as_str().unwrap_or("");
    let Some((owner, repo)) = full_name.split_once('/') else {
        return Err("ERR_CI_READY_REPO_INVALID".to_string());
    };
    if owner.is_empty()
        || repo.is_empty()
        || repo.contains('/')
        || full_name.chars().any(char::is_whitespace)
    {
        return Err("ERR_CI_READY_REPO_INVALID".to_string());
    }
    let sha = payload["sha"].as_str().unwrap_or("");
    if !is_full_sha(sha) {
        return Err("ERR_CI_READY_SHA_INVALID".to_string());
    }
    let Some(items) = payload["artifacts"].as_array() else {
        return Err("ERR_CI_READY_MANIFEST_EMPTY".to_string());
    };
    if items.is_empty() {
        return Err("ERR_CI_READY_MANIFEST_EMPTY".to_string());
    }
    let mut artifacts = Vec::new();
    let mut delivery_version: Option<String> = None;
    for (i, item) in items.iter().enumerate() {
        let invalid = |campo: &str| {
            format!(
                "ERR_CI_READY_ARTIFACT_INVALID: artefato {} com {} inválido",
                i, campo
            )
        };
        let artifact_type = item["type"].as_str().unwrap_or("");
        if !CI_READY_ARTIFACT_TYPES.contains(&artifact_type) {
            return Err(invalid("type"));
        }
        let name = item["name"].as_str().unwrap_or("");
        if name.is_empty() {
            return Err(invalid("name"));
        }
        let version = item["version"].as_str().unwrap_or("");
        if version.is_empty() {
            return Err(invalid("version"));
        }
        let location = item["location"].as_str().unwrap_or("");
        if !(location.starts_with("https://") || location.starts_with("http://")) {
            return Err(invalid("location"));
        }
        let digest = item["digest"].as_str().unwrap_or("");
        if !is_sha256_digest(digest) {
            return Err(invalid("digest"));
        }
        if artifact_type != "crate" {
            match &delivery_version {
                None => delivery_version = Some(version.to_string()),
                Some(v) if v != version => return Err(invalid("version")),
                _ => {}
            }
        }
        artifacts.push(ArtifactEntry {
            artifact_type: artifact_type.to_string(),
            name: name.to_string(),
            version: version.to_string(),
            location: location.to_string(),
            digest: digest.to_string(),
        });
    }
    Ok(CiReadyFacts {
        repo_full_name: full_name.to_string(),
        owner: owner.to_string(),
        repo: repo.to_string(),
        sha: sha.to_string(),
        artifacts,
    })
}

/// Decisão sobre uma notificação `ci_ready`: um despacho ou ignorar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiReadyDecision {
    Dispatch {
        app: String,
        kind: String,
        kn_args: Vec<String>,
    },
    Ignore(IgnoreReason),
}

/// O plano de despacho do manifesto: (kind, argumentos do `kn`).
/// Com crate, é o `publish-dev` do contrato do #94; só de entrega,
/// é o `cd` via `kn delivery` na versão única da entrega.
pub fn kn_args_for_ci_ready(facts: &CiReadyFacts) -> (&'static str, Vec<String>) {
    if facts.has_crate() {
        (
            "publish-dev",
            kn_args_for_publish(&facts.repo_full_name, &facts.sha),
        )
    } else {
        let version = facts.delivery_version().unwrap_or("");
        (
            "cd",
            crate::catalog::build_kn_dispatch_args(
                std::path::Path::new("."),
                &facts.repo,
                version,
                "dev",
            ),
        )
    }
}

/// A decisão pura do #111: `Dispatch` só com repo catalogado e
/// (repo, SHA) ainda não despachado na kind do plano.
pub fn decide_ci_ready_dispatch(
    facts: &CiReadyFacts,
    repo_known: bool,
    already_dispatched: bool,
) -> CiReadyDecision {
    if !repo_known {
        return CiReadyDecision::Ignore(IgnoreReason::UnknownRepo);
    }
    if already_dispatched {
        return CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched);
    }
    let (kind, kn_args) = kn_args_for_ci_ready(facts);
    CiReadyDecision::Dispatch {
        app: facts.repo.clone(),
        kind: kind.to_string(),
        kn_args,
    }
}

fn repo_name_is_cataloged(state: &Arc<AppState>, repo: &str, full_name: &str) -> bool {
    if let Some(ref db) = state.db {
        if let Ok(repos) = db.get_all_repos() {
            return repos.iter().any(|r| r.name == repo || r.slug == full_name);
        }
    }
    let catalog = state.catalog_repos.read().unwrap();
    catalog.contains_key(repo) || catalog.contains_key(full_name)
}

/// Aplica a decisão a uma notificação já validada: resolve catálogo
/// e idempotência no estado persistido e, no `Dispatch`, enfileira
/// exatamente uma ordem pro Kombinat. É o caminho único do webhook
/// e da recuperação.
pub fn process_ci_ready_notification(
    state: &Arc<AppState>,
    facts: &CiReadyFacts,
) -> CiReadyDecision {
    let known = repo_name_is_cataloged(state, &facts.repo, &facts.repo_full_name);
    let (kind, _args) = kn_args_for_ci_ready(facts);
    let already = state
        .db
        .as_ref()
        .map(|db| db.dispatch_exists(&facts.repo, kind, &facts.sha))
        .unwrap_or(false);
    let decision = decide_ci_ready_dispatch(facts, known, already);
    if let CiReadyDecision::Dispatch { app, kind, kn_args } = &decision {
        let id = crate::enqueue_and_spawn_kn(state, app, &facts.sha, "dev", kind, kn_args.clone());
        eprintln!(
            "★ [WEBHOOK/GITHUB] ci_ready despachado: {} @ {} via {} (dispatch {})",
            facts.repo_full_name, facts.sha, kind, id
        );
    }
    decision
}

/// Núcleo do handler da notificação explícita, sem extractors:
/// fail-closed sem segredo (503), 401 sem assinatura válida, 400
/// com o erro nomeado quando o manifesto é recusado na borda, 202
/// com a decisão no resto.
pub fn handle_ci_ready_webhook(
    state: &Arc<AppState>,
    secret: Option<&str>,
    signature: Option<&str>,
    body: &[u8],
) -> (StatusCode, Option<CiReadyDecision>, Option<String>) {
    let Some(secret) = secret.filter(|s| !s.trim().is_empty()) else {
        return (StatusCode::SERVICE_UNAVAILABLE, None, None);
    };
    if !verify_github_signature(secret, body, signature) {
        return (StatusCode::UNAUTHORIZED, None, None);
    }
    let Ok(payload) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (
            StatusCode::BAD_REQUEST,
            None,
            Some("ERR_CI_READY_PAYLOAD_INVALID".to_string()),
        );
    };
    let facts = match parse_ci_ready_notification(&payload) {
        Ok(facts) => facts,
        Err(e) => return (StatusCode::BAD_REQUEST, None, Some(e)),
    };
    let decision = process_ci_ready_notification(state, &facts);
    if let CiReadyDecision::Ignore(reason) = &decision {
        eprintln!(
            "★ [WEBHOOK/GITHUB] ci_ready de {} @ {} sem despacho: {}",
            facts.repo_full_name, facts.sha, reason
        );
    }
    (StatusCode::ACCEPTED, Some(decision), None)
}

/// Busca o corpo de um manifesto publicado (o `fetch` de produção
/// da recuperação; o contrato é testado com um fetch injetado).
pub fn fetch_manifest_body(url: &str) -> Result<String, String> {
    let mut resp = ureq::get(url)
        .header("User-Agent", "gossnab/1.0.0")
        .call()
        .map_err(|e| format!("ERR_CI_READY_MANIFEST_FETCH: {}", e))?;
    resp.body_mut()
        .read_to_string()
        .map_err(|e| format!("ERR_CI_READY_MANIFEST_FETCH: {}", e))
}

/// Disparo por recuperação (Ticket #111): busca o manifesto na URL
/// padronizada onde o workflow o publicou, valida com o mesmo parse
/// do notify e aplica a mesma decisão — o despacho resultante é o
/// mesmo único que o notify produziria.
pub fn recover_ci_ready_notification(
    state: &Arc<AppState>,
    url: &str,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Result<CiReadyDecision, String> {
    let body = fetch(url).map_err(|e| {
        if e.starts_with("ERR_CI_READY_") {
            e
        } else {
            format!("ERR_CI_READY_MANIFEST_FETCH: {}", e)
        }
    })?;
    let payload: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("ERR_CI_READY_MANIFEST_PARSE: {}", e))?;
    let facts = parse_ci_ready_notification(&payload)?;
    Ok(process_ci_ready_notification(state, &facts))
}

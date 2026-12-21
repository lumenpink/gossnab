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

// ---------- OIDC do GitHub Actions (Ticket #119) ----------
//
// O `ci_ready` autentica com o token OIDC efêmero do run — sem
// segredo compartilhado (o HMAC do #111 está aposentado neste
// caminho, sem fallback). A validação é na borda e fail-closed:
// assinatura RS256 contra o JWKS do GitHub, emissor e audiência
// exatos, janela de validade do run, vínculo dos claims com o
// manifesto e replay por `jti`. Contrato em
// docs/api-and-contracts.md §4.2.1.

/// Emissor canônico dos tokens OIDC do GitHub Actions.
pub const GITHUB_OIDC_ISSUER: &str = "https://token.actions.githubusercontent.com";
/// Documento JWKS do emissor (chaves de assinatura, com rotação).
pub const GITHUB_OIDC_JWKS_URL: &str =
    "https://token.actions.githubusercontent.com/.well-known/jwks";
/// Audiência declarada do Gossnab: o molde pede o token com ela e
/// o receptor só aceita ela (constante do contrato, §4.2.1).
pub const CI_READY_OIDC_AUDIENCE: &str = "gossnab.2lp.in";

const ERR_OIDC_MISSING: &str = "ERR_CI_READY_OIDC_MISSING";
const ERR_OIDC_MALFORMED: &str = "ERR_CI_READY_OIDC_MALFORMED";
const ERR_OIDC_UNKNOWN_KID: &str = "ERR_CI_READY_OIDC_UNKNOWN_KID";
const ERR_OIDC_SIGNATURE_INVALID: &str = "ERR_CI_READY_OIDC_SIGNATURE_INVALID";
const ERR_OIDC_ISSUER_INVALID: &str = "ERR_CI_READY_OIDC_ISSUER_INVALID";
const ERR_OIDC_AUDIENCE_INVALID: &str = "ERR_CI_READY_OIDC_AUDIENCE_INVALID";
const ERR_OIDC_EXPIRED: &str = "ERR_CI_READY_OIDC_EXPIRED";
const ERR_OIDC_REPO_MISMATCH: &str = "ERR_CI_READY_OIDC_REPO_MISMATCH";
const ERR_OIDC_SHA_MISMATCH: &str = "ERR_CI_READY_OIDC_SHA_MISMATCH";
const ERR_OIDC_WORKFLOW_MISMATCH: &str = "ERR_CI_READY_OIDC_WORKFLOW_MISMATCH";
const ERR_OIDC_EVENT_MISMATCH: &str = "ERR_CI_READY_OIDC_EVENT_MISMATCH";
const ERR_OIDC_REPLAY: &str = "ERR_CI_READY_OIDC_REPLAY";
const ERR_OIDC_JWKS_UNAVAILABLE: &str = "ERR_CI_READY_OIDC_JWKS_UNAVAILABLE";

/// Claims validados de um token OIDC do GitHub Actions — quem sai
/// da validação é fato íntegro (parse, don't validate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubOidcClaims {
    pub repository: String,
    pub sha: String,
    pub jti: String,
    pub exp: i64,
    pub iat: i64,
    pub workflow_ref: String,
    pub job_workflow_ref: Option<String>,
    pub event_name: String,
}

/// Fonte do documento JWKS: a de produção busca no GitHub e
/// cacheia; os testes injetam um documento fixo. `force_refresh`
/// ignora o cache (rotação de chaves: `kid` desconhecido).
pub trait JwksSource: Send + Sync {
    fn jwks(&self, force_refresh: bool) -> Result<serde_json::Value, String>;
}

/// Fonte de produção: GET no JWKS do GitHub com cache de 1h.
pub struct GithubJwksCache {
    cache: std::sync::Mutex<Option<(std::time::Instant, serde_json::Value)>>,
    fetcher: fn() -> Result<serde_json::Value, String>,
}

impl GithubJwksCache {
    pub fn new() -> Self {
        Self::with_fetcher(Self::fetch)
    }

    /// O cache com a função de busca injetada: a de produção é o
    /// GET no GitHub (`Self::fetch`); os testes injetam uma função
    /// contável para provar a política de cache sem rede.
    pub fn with_fetcher(fetcher: fn() -> Result<serde_json::Value, String>) -> Self {
        Self {
            cache: std::sync::Mutex::new(None),
            fetcher,
        }
    }

    fn fetch() -> Result<serde_json::Value, String> {
        let mut resp = ureq::get(GITHUB_OIDC_JWKS_URL)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("{}: {}", ERR_OIDC_JWKS_UNAVAILABLE, e))?;
        resp.body_mut()
            .read_json()
            .map_err(|e| format!("{}: {}", ERR_OIDC_JWKS_UNAVAILABLE, e))
    }
}

impl Default for GithubJwksCache {
    fn default() -> Self {
        Self::new()
    }
}

impl JwksSource for GithubJwksCache {
    fn jwks(&self, force_refresh: bool) -> Result<serde_json::Value, String> {
        const TTL: std::time::Duration = std::time::Duration::from_secs(3600);
        if !force_refresh {
            let guard = self.cache.lock().unwrap();
            if let Some((at, doc)) = guard.as_ref() {
                if at.elapsed() < TTL {
                    return Ok(doc.clone());
                }
            }
        }
        let doc = (self.fetcher)()?;
        *self.cache.lock().unwrap() = Some((std::time::Instant::now(), doc.clone()));
        Ok(doc)
    }
}

/// A fonte JWKS do processo (cache compartilhado entre requests).
pub fn production_jwks_source() -> &'static GithubJwksCache {
    static SOURCE: std::sync::OnceLock<GithubJwksCache> = std::sync::OnceLock::new();
    SOURCE.get_or_init(GithubJwksCache::new)
}

/// Decodifica base64url (RFC 4648 §5, sem padding obrigatório).
/// Caractere fora do alfabeto ou comprimento impossível → `None`.
fn base64url_decode(s: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(s.len());
    for c in s.chars() {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '-' => 62,
            '_' => 63,
            '=' => break,
            _ => return None,
        };
        vals.push(v);
    }
    if vals.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        let n = chunk.iter().fold(0u32, |acc, &v| (acc << 6) | v) << (6 * (4 - chunk.len()));
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// O `kid` do header de um JWT, sem confiar em nada dele — serve
/// só pra decidir a rebusca do JWKS antes da validação de verdade.
pub fn oidc_token_kid(token: &str) -> Option<String> {
    let header_b64 = token.split('.').next()?;
    let header: serde_json::Value = serde_json::from_slice(&base64url_decode(header_b64)?).ok()?;
    header["kid"].as_str().map(|s| s.to_string())
}

/// O JWKS tem uma chave com este `kid`?
pub fn jwks_has_kid(jwks: &serde_json::Value, kid: &str) -> bool {
    jwks["keys"]
        .as_array()
        .is_some_and(|keys| keys.iter().any(|k| k["kid"].as_str() == Some(kid)))
}

fn der_write_len(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
    } else if len < 0x100 {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push(len as u8);
    }
}

fn der_write_integer(out: &mut Vec<u8>, bytes: &[u8]) {
    let mut content: &[u8] = bytes;
    while content.len() > 1 && content[0] == 0 {
        content = &content[1..];
    }
    let pad = content.first().is_some_and(|b| b & 0x80 != 0);
    out.push(0x02);
    der_write_len(out, content.len() + usize::from(pad));
    if pad {
        out.push(0);
    }
    out.extend_from_slice(content);
}

/// Monta o DER de `RSAPublicKey ::= SEQUENCE { modulus, exponent }`
/// a partir dos inteiros crus do JWK — o formato que o `ring`
/// espera pra verificação RSA.
fn rsa_public_key_der(n: &[u8], e: &[u8]) -> Vec<u8> {
    let mut content = Vec::new();
    der_write_integer(&mut content, n);
    der_write_integer(&mut content, e);
    let mut der = vec![0x30];
    der_write_len(&mut der, content.len());
    der.extend_from_slice(&content);
    der
}

/// Valida um token OIDC do GitHub Actions contra o JWKS: forma,
/// assinatura RS256, emissor, audiência e janela de validade.
/// Qualquer recusa é um erro nomeado `ERR_CI_READY_OIDC_*`.
pub fn validate_github_oidc_token(
    token: &str,
    jwks: &serde_json::Value,
    expected_audience: &str,
    now: i64,
) -> Result<GithubOidcClaims, String> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(ERR_OIDC_MALFORMED.to_string());
    }
    let header_bytes = base64url_decode(parts[0]).ok_or(ERR_OIDC_MALFORMED)?;
    let header: serde_json::Value =
        serde_json::from_slice(&header_bytes).map_err(|_| ERR_OIDC_MALFORMED)?;
    if header["alg"].as_str() != Some("RS256") {
        return Err(ERR_OIDC_MALFORMED.to_string());
    }
    let kid = header["kid"].as_str().ok_or(ERR_OIDC_MALFORMED)?;
    let key = jwks["keys"]
        .as_array()
        .and_then(|keys| {
            keys.iter()
                .find(|k| k["kid"].as_str() == Some(kid) && k["kty"].as_str() == Some("RSA"))
        })
        .ok_or(ERR_OIDC_UNKNOWN_KID)?;
    let n = key["n"]
        .as_str()
        .and_then(base64url_decode)
        .ok_or(ERR_OIDC_UNKNOWN_KID)?;
    let e = key["e"]
        .as_str()
        .and_then(base64url_decode)
        .ok_or(ERR_OIDC_UNKNOWN_KID)?;
    let payload_bytes = base64url_decode(parts[1]).ok_or(ERR_OIDC_MALFORMED)?;
    let signature = base64url_decode(parts[2]).ok_or(ERR_OIDC_MALFORMED)?;
    let public_key = ring::signature::UnparsedPublicKey::new(
        &ring::signature::RSA_PKCS1_2048_8192_SHA256,
        rsa_public_key_der(&n, &e),
    );
    public_key
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .map_err(|_| ERR_OIDC_SIGNATURE_INVALID)?;
    let claims: serde_json::Value =
        serde_json::from_slice(&payload_bytes).map_err(|_| ERR_OIDC_MALFORMED)?;
    if claims["iss"].as_str() != Some(GITHUB_OIDC_ISSUER) {
        return Err(ERR_OIDC_ISSUER_INVALID.to_string());
    }
    let audience_ok = match &claims["aud"] {
        serde_json::Value::String(a) => a == expected_audience,
        serde_json::Value::Array(list) => {
            list.iter().any(|a| a.as_str() == Some(expected_audience))
        }
        _ => false,
    };
    if !audience_ok {
        return Err(ERR_OIDC_AUDIENCE_INVALID.to_string());
    }
    // Folga de 60s pra relógios desencontrados; o GitHub cunha o
    // token no próprio run, então a janela é a do run.
    const LEEWAY: i64 = 60;
    let exp = claims["exp"].as_i64().ok_or(ERR_OIDC_MALFORMED)?;
    if exp <= now {
        return Err(ERR_OIDC_EXPIRED.to_string());
    }
    let iat = claims["iat"].as_i64().ok_or(ERR_OIDC_MALFORMED)?;
    if iat > now + LEEWAY {
        return Err(ERR_OIDC_EXPIRED.to_string());
    }
    if let Some(nbf) = claims["nbf"].as_i64() {
        if nbf > now + LEEWAY {
            return Err(ERR_OIDC_EXPIRED.to_string());
        }
    }
    let claim_str = |name: &str| {
        claims[name]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .ok_or_else(|| ERR_OIDC_MALFORMED.to_string())
    };
    Ok(GithubOidcClaims {
        repository: claim_str("repository")?,
        sha: claim_str("sha")?,
        jti: claim_str("jti")?,
        exp,
        iat,
        workflow_ref: claim_str("workflow_ref")?,
        job_workflow_ref: claims["job_workflow_ref"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string()),
        event_name: claim_str("event_name")?,
    })
}

/// Confere o vínculo dos claims com o manifesto: o token é do
/// repo e do SHA do manifesto, nasceu no workflow de CI dele e num
/// evento `push` (tag chega como `push`). Recusa nomeada por campo.
pub fn check_oidc_manifest_binding(
    claims: &GithubOidcClaims,
    facts: &CiReadyFacts,
) -> Result<(), String> {
    if claims.repository != facts.repo_full_name {
        return Err(ERR_OIDC_REPO_MISMATCH.to_string());
    }
    if claims.sha != facts.sha {
        return Err(ERR_OIDC_SHA_MISMATCH.to_string());
    }
    let workflow_prefix = format!("{}/.github/workflows/ci.yml@", facts.repo_full_name);
    if !claims.workflow_ref.starts_with(&workflow_prefix) {
        return Err(ERR_OIDC_WORKFLOW_MISMATCH.to_string());
    }
    if let Some(job_ref) = &claims.job_workflow_ref {
        if !job_ref.starts_with(&workflow_prefix) {
            return Err(ERR_OIDC_WORKFLOW_MISMATCH.to_string());
        }
    }
    if claims.event_name != "push" {
        return Err(ERR_OIDC_EVENT_MISMATCH.to_string());
    }
    Ok(())
}

/// Núcleo do handler da notificação explícita, sem extractors:
/// 401 com o erro nomeado pras recusas OIDC (sem token, token
/// inválido, vínculo quebrado, replay), 503 com o JWKS
/// indisponível, 400 com o erro nomeado quando o manifesto é
/// recusado na borda, 202 com a decisão no resto. Sem token OIDC
/// válido nada é aceito — o HMAC antigo não é fallback.
pub fn handle_ci_ready_webhook(
    state: &Arc<AppState>,
    authorization: Option<&str>,
    body: &[u8],
    jwks_source: &dyn JwksSource,
    now: i64,
) -> (StatusCode, Option<CiReadyDecision>, Option<String>) {
    let Some(authorization) = authorization.filter(|a| !a.trim().is_empty()) else {
        return (
            StatusCode::UNAUTHORIZED,
            None,
            Some(ERR_OIDC_MISSING.to_string()),
        );
    };
    let Some(token) = authorization
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
    else {
        return (
            StatusCode::UNAUTHORIZED,
            None,
            Some(ERR_OIDC_MALFORMED.to_string()),
        );
    };
    // JWKS com cache; `kid` fora do cache força uma rebusca — é a
    // rotação de chaves do GitHub, não erro.
    let mut jwks = match jwks_source.jwks(false) {
        Ok(doc) => doc,
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                None,
                Some(ERR_OIDC_JWKS_UNAVAILABLE.to_string()),
            )
        }
    };
    if let Some(kid) = oidc_token_kid(token) {
        if !jwks_has_kid(&jwks, &kid) {
            match jwks_source.jwks(true) {
                Ok(doc) => jwks = doc,
                Err(_) => {
                    return (
                        StatusCode::SERVICE_UNAVAILABLE,
                        None,
                        Some(ERR_OIDC_JWKS_UNAVAILABLE.to_string()),
                    )
                }
            }
        }
    }
    let claims = match validate_github_oidc_token(token, &jwks, CI_READY_OIDC_AUDIENCE, now) {
        Ok(claims) => claims,
        Err(e) => return (StatusCode::UNAUTHORIZED, None, Some(e)),
    };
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
    if let Err(e) = check_oidc_manifest_binding(&claims, &facts) {
        return (StatusCode::UNAUTHORIZED, None, Some(e));
    }
    // Replay: o `jti` aceito fica registrado até o `exp` do token;
    // o mesmo token não autentica duas notificações.
    {
        let mut seen = state.ci_ready_oidc_jti.write().unwrap();
        seen.retain(|_, exp| *exp > now);
        if seen.contains_key(&claims.jti) {
            return (
                StatusCode::UNAUTHORIZED,
                None,
                Some(ERR_OIDC_REPLAY.to_string()),
            );
        }
        seen.insert(claims.jti.clone(), claims.exp);
    }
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

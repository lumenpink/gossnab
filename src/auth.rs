//! Autenticação de entrada segmentada (Ticket #83, spec
//! `docs/specs/spec-83-autenticacao-de-entrada-segmentada.md`).
//!
//! Toda rota do router pertence a exatamente um segmento da matriz
//! [`ROUTE_SEGMENTS`]; rota fora da matriz não é servida (fail-closed).
//! Segmentos:
//!
//! - `public`: sem credencial (`/healthz`, update público de app);
//! - `read`/`admin`: humana via Authelia atrás do proxy confiável ou
//!   token de serviço com o escopo correspondente;
//! - `deploy`: só token de serviço com escopo `write` (Kombinat);
//! - `webhook-*`: máquinas; a verificação do segredo é do handler
//!   (HMAC do corpo), o middleware só roteia o segmento.
//!
//! "Veio do proxy confiável" = a requisição traz o header
//! `x-gossnab-proxy-secret` com o segredo compartilhado com o proxy
//! reverso (comparação em tempo constante). Sem ele, `Remote-User` é
//! tratado como forjado e descartado (anti-spoofing).
//!
//! Token de serviço: prefixo obrigatório `goss_svc_` (contrato do
//! tulipa-infra#142), verificação por hash SHA-256 com comparação em
//! tempo constante; o servidor guarda só os hashes.

use axum::{
    body::Body,
    http::{header, HeaderMap, Method, Request, StatusCode},
    response::Response,
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::models::AppState;

/// Header com o segredo compartilhado entre o proxy reverso confiável
/// e o gossnabd. É ele — e não o IP — que marca "veio do proxy", de
/// forma testável.
pub const PROXY_SECRET_HEADER: &str = "x-gossnab-proxy-secret";

/// Prefixo obrigatório dos tokens de serviço (contrato tulipa-infra#142).
pub const SERVICE_TOKEN_PREFIX: &str = "goss_svc_";

/// Escopo de um token de serviço. `Admin` implica `Read` e `Write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Read,
    Write,
    Admin,
}

impl Scope {
    pub fn parse(raw: &str) -> Option<Scope> {
        match raw.trim() {
            "read" => Some(Scope::Read),
            "write" => Some(Scope::Write),
            "admin" => Some(Scope::Admin),
            _ => None,
        }
    }

    /// O portador satisfaz o escopo exigido?
    fn satisfies(self, required: Scope) -> bool {
        self == required || self == Scope::Admin
    }
}

/// Token de serviço cadastrado: só o hash do token vive no servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceToken {
    pub name: String,
    pub sha256_hex: String,
    pub scopes: Vec<Scope>,
}

impl ServiceToken {
    fn grants(&self, required: Scope) -> bool {
        self.scopes.iter().any(|s| s.satisfies(required))
    }
}

/// SHA-256 hex minúsculo de um token de serviço — a forma guardada e
/// comparada. (A emissão de tokens é do ticket #84.)
pub fn hash_service_token(token: &str) -> String {
    Sha256::digest(token.as_bytes())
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

/// Configuração de autenticação do processo. `Default` é desarmada
/// (comportamento histórico, testes e uso local); o daemon arma via
/// [`AuthConfig::from_env`].
#[derive(Debug, Clone, Default)]
pub struct AuthConfig {
    pub armed: bool,
    pub proxy_secret: Option<String>,
    pub service_tokens: Vec<ServiceToken>,
    pub forgejo_webhook_secret: Option<String>,
}

const ENV_PROXY_SECRET: &str = "GOSSNAB_PROXY_SECRET";
const ENV_SERVICE_TOKENS: &str = "GOSSNAB_SERVICE_TOKENS";
const ENV_FORGEJO_SECRET: &str = "GOSSNAB_FORGEJO_WEBHOOK_SECRET";
const ENV_GITHUB_SECRET: &str = "GOSSNAB_GITHUB_WEBHOOK_SECRET";

impl AuthConfig {
    /// Lê a configuração do ambiente. Nenhuma variável → desarmada.
    /// Parte das variáveis → `ERR_AUTH_CONFIG` (fail-fast: configuração
    /// parcial é defeito). Todas válidas → armada.
    pub fn from_env() -> Result<AuthConfig, String> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<AuthConfig, String> {
        let present = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
        let proxy = present(get(ENV_PROXY_SECRET));
        let tokens_raw = present(get(ENV_SERVICE_TOKENS));
        let forgejo = present(get(ENV_FORGEJO_SECRET));
        let github = present(get(ENV_GITHUB_SECRET));

        let defined = [
            (ENV_PROXY_SECRET, proxy.is_some()),
            (ENV_SERVICE_TOKENS, tokens_raw.is_some()),
            (ENV_FORGEJO_SECRET, forgejo.is_some()),
            (ENV_GITHUB_SECRET, github.is_some()),
        ];
        if defined.iter().all(|(_, ok)| !ok) {
            return Ok(AuthConfig::default());
        }
        let missing: Vec<&str> = defined
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(name, _)| *name)
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "ERR_AUTH_CONFIG: configuração de autenticação parcial; faltam {}",
                missing.join(", ")
            ));
        }
        let service_tokens = Self::parse_service_tokens(tokens_raw.as_deref().unwrap_or(""))?;
        if service_tokens.is_empty() {
            return Err(
                "ERR_AUTH_CONFIG: GOSSNAB_SERVICE_TOKENS sem nenhum token válido".to_string(),
            );
        }
        Ok(AuthConfig {
            armed: true,
            proxy_secret: proxy,
            service_tokens,
            forgejo_webhook_secret: forgejo,
        })
    }

    /// Formato de `GOSSNAB_SERVICE_TOKENS`: entradas separadas por
    /// `;`, cada uma `nome:sha256hex:escopo1,escopo2`.
    pub fn parse_service_tokens(raw: &str) -> Result<Vec<ServiceToken>, String> {
        let mut tokens = Vec::new();
        for entry in raw.split(';') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let parts: Vec<&str> = entry.split(':').collect();
            if parts.len() != 3 {
                return Err(format!(
                    "ERR_AUTH_CONFIG: entrada de token malformada (esperado nome:sha256hex:escopos): '{}'",
                    entry
                ));
            }
            let name = parts[0].trim();
            let hash = parts[1].trim().to_ascii_lowercase();
            if name.is_empty() || hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!(
                    "ERR_AUTH_CONFIG: entrada de token com nome ou hash inválido: '{}'",
                    entry
                ));
            }
            let mut scopes = Vec::new();
            for raw_scope in parts[2].split(',') {
                match Scope::parse(raw_scope) {
                    Some(scope) => scopes.push(scope),
                    None => {
                        return Err(format!(
                            "ERR_AUTH_CONFIG: escopo desconhecido '{}' no token '{}'",
                            raw_scope.trim(),
                            name
                        ))
                    }
                }
            }
            if scopes.is_empty() {
                return Err(format!("ERR_AUTH_CONFIG: token '{}' sem escopos", name));
            }
            tokens.push(ServiceToken {
                name: name.to_string(),
                sha256_hex: hash,
                scopes,
            });
        }
        Ok(tokens)
    }

    /// Confere um token apresentado (`goss_svc_...`) contra os hashes
    /// cadastrados e devolve o cadastro quando ele concede o escopo.
    fn authorize_token(&self, presented: &str, required: Scope) -> Option<&ServiceToken> {
        if !presented.starts_with(SERVICE_TOKEN_PREFIX) {
            return None;
        }
        let presented_hash = hash_service_token(presented);
        self.service_tokens.iter().find(|t| {
            constant_time_eq(t.sha256_hex.as_bytes(), presented_hash.as_bytes())
                && t.grants(required)
        })
    }

    /// A requisição veio do proxy confiável? Exige o segredo do proxy
    /// (tempo constante) **e** um `Remote-User` não vazio injetado por
    /// ele. Header direto sem o segredo é spoofing e é descartado.
    fn is_trusted_proxy_human(&self, headers: &HeaderMap) -> bool {
        let Some(expected) = self.proxy_secret.as_deref() else {
            return false;
        };
        let provided = headers
            .get(PROXY_SECRET_HEADER)
            .and_then(|v| v.to_str().ok());
        let secret_ok = provided
            .map(|p| constant_time_eq(p.as_bytes(), expected.as_bytes()))
            .unwrap_or(false);
        if !secret_ok {
            return false;
        }
        headers
            .get("remote-user")
            .and_then(|v| v.to_str().ok())
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false)
    }

    fn bearer_token<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().strip_prefix("Bearer "))
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
    }
}

/// Segmento de acesso de uma rota (spec 83, matriz rota→segmento).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment {
    Public,
    Read,
    Admin,
    Deploy,
    WebhookForgejo,
    WebhookGithub,
    WebhookSourcehut,
}

/// Matriz rota→segmento: a fonte da verdade em código, espelho da
/// tabela da spec 83. `:param` casa um segmento qualquer do caminho;
/// `*` casa o restante (Swagger UI).
pub const ROUTE_SEGMENTS: &[(&str, &str, Segment)] = &[
    ("GET", "/healthz", Segment::Public),
    ("GET", "/api/v1/apps/:slug/update", Segment::Public),
    ("GET", "/", Segment::Read),
    ("GET", "/swagger-ui/*", Segment::Read),
    ("GET", "/api/v1/openapi.json", Segment::Read),
    ("GET", "/api/v1/openapi.yaml", Segment::Read),
    ("GET", "/api/v1/queue", Segment::Read),
    ("GET", "/api/v1/ci/runs", Segment::Read),
    ("GET", "/api/v1/dispatches", Segment::Read),
    ("GET", "/api/v1/dispatches/summary", Segment::Read),
    ("GET", "/api/v1/dispatches/:id", Segment::Read),
    ("GET", "/api/v1/artifacts/pending-cd", Segment::Read),
    ("GET", "/api/v1/catalog", Segment::Read),
    ("GET", "/api/v1/repos/:owner/:repo/health", Segment::Read),
    ("POST", "/api/v1/dispatches/:id/retry", Segment::Admin),
    ("POST", "/api/v1/catalog/ingest", Segment::Admin),
    ("POST", "/api/v1/convergence/reconcile", Segment::Admin),
    ("POST", "/api/v1/repos/:owner/:repo/hooks", Segment::Admin),
    ("POST", "/api/v1/events/deployment", Segment::Deploy),
    ("POST", "/api/v1/webhooks/forgejo", Segment::WebhookForgejo),
    ("POST", "/api/v1/webhooks/github", Segment::WebhookGithub),
    (
        "POST",
        "/api/v1/webhooks/github/recover",
        Segment::Admin,
    ),
    (
        "POST",
        "/api/v1/webhooks/sourcehut",
        Segment::WebhookSourcehut,
    ),
];

fn pattern_matches(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    let seg: Vec<&str> = path.split('/').collect();
    let mut i = 0;
    while i < pat.len() {
        if pat[i] == "*" {
            return true;
        }
        if i >= seg.len() {
            return false;
        }
        if !pat[i].starts_with(':') && pat[i] != seg[i] {
            return false;
        }
        i += 1;
    }
    i == seg.len()
}

/// Segmento de `(método, caminho)`; `None` = rota fora da matriz.
/// `HEAD` segue o `GET` correspondente.
pub fn segment_for(method: &Method, path: &str) -> Option<Segment> {
    let wanted = if method == Method::HEAD {
        "GET"
    } else {
        method.as_str()
    };
    ROUTE_SEGMENTS
        .iter()
        .find(|(m, pattern, _)| *m == wanted && pattern_matches(pattern, path))
        .map(|(_, _, segment)| *segment)
}

fn unauthorized() -> Response {
    Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .body(Body::empty())
        .expect("resposta 401 estática")
}

/// Linha de auditoria de um acesso com token de serviço (Ticket
/// #84): só nome do token (ou `rejeitado`), método e rota — nunca o
/// valor do token, o conteúdo da requisição ou a resposta.
pub fn audit_line(token_name: Option<&str>, method: &str, path: &str) -> String {
    match token_name {
        Some(name) => format!("[AUDITORIA] token={} {} {}", name, method, path),
        None => format!("[AUDITORIA] token=rejeitado {} {}", method, path),
    }
}

/// Middleware de autenticação segmentada. Desarmado → passa tudo
/// (comportamento histórico). Armado → aplica a matriz: público
/// passa; webhook passa (o handler verifica o segredo); `read` e
/// `admin` aceitam humana via proxy confiável ou token com escopo;
/// `deploy` só token com escopo `write`; rota fora da matriz → 404.
pub async fn auth_middleware(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    request: Request<Body>,
    next: axum::middleware::Next,
) -> Response {
    let config = &state.auth;
    if !config.armed {
        return next.run(request).await;
    }
    let segment = match segment_for(request.method(), request.uri().path()) {
        Some(segment) => segment,
        None => {
            // Fail-closed: rota sem segmento definido não é servida.
            return Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::empty())
                .expect("resposta 404 estática");
        }
    };
    let headers = request.headers();
    let allowed = match segment {
        Segment::Public => true,
        Segment::WebhookForgejo | Segment::WebhookGithub | Segment::WebhookSourcehut => true,
        Segment::Read => {
            config.is_trusted_proxy_human(headers)
                || config
                    .bearer_token(headers)
                    .and_then(|t| config.authorize_token(t, Scope::Read))
                    .is_some()
        }
        Segment::Admin => {
            config.is_trusted_proxy_human(headers)
                || config
                    .bearer_token(headers)
                    .and_then(|t| config.authorize_token(t, Scope::Admin))
                    .is_some()
        }
        Segment::Deploy => config
            .bearer_token(headers)
            .and_then(|t| config.authorize_token(t, Scope::Write))
            .is_some(),
    };
    // Auditoria (Ticket #84): acesso autenticado por token de serviço
    // e apresentação de Bearer rejeitada geram uma linha em stderr —
    // nome do token, método e rota, nunca o valor.
    let required_scope = match segment {
        Segment::Read => Some(Scope::Read),
        Segment::Admin => Some(Scope::Admin),
        Segment::Deploy => Some(Scope::Write),
        _ => None,
    };
    if let (Some(scope), Some(presented)) = (required_scope, config.bearer_token(headers)) {
        match config.authorize_token(presented, scope) {
            Some(token) => eprintln!(
                "{}",
                audit_line(
                    Some(&token.name),
                    request.method().as_str(),
                    request.uri().path()
                )
            ),
            None if !allowed => eprintln!(
                "{}",
                audit_line(None, request.method().as_str(), request.uri().path())
            ),
            _ => {}
        }
    }
    if allowed {
        next.run(request).await
    } else {
        unauthorized()
    }
}

/// Verifica o segredo compartilhado de um webhook estilo Forgejo:
/// HMAC-SHA256 do corpo bruto, hex minúsculo, nos headers
/// `x-forgejo-signature` ou `x-gitea-signature` (tempo constante).
pub fn verify_forgejo_signature(secret: &str, body: &[u8], headers: &HeaderMap) -> bool {
    let provided = headers
        .get("x-forgejo-signature")
        .or_else(|| headers.get("x-gitea-signature"))
        .and_then(|v| v.to_str().ok());
    let Some(provided) = provided else {
        return false;
    };
    let expected = crate::github_webhook::hmac_sha256_hex(secret, body);
    constant_time_eq(provided.trim().as_bytes(), expected.as_bytes())
}

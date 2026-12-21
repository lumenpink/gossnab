use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct App {
    #[schema(example = "lauda")]
    pub slug: String,
    #[schema(example = "Lauda")]
    pub name: String,
    #[schema(example = "Editor e formatador tipográfico")]
    pub description: String,
    #[schema(example = "https://gambi.2lp.in/lumen/lauda")]
    pub primary_forge: String,
    #[schema(example = json!(["https://github.com/lumenpink/lauda"]))]
    pub mirrors: Vec<String>,
    #[schema(example = "https://lauda.2lp.in")]
    pub site_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PipelineRun {
    #[schema(example = 412)]
    pub run_id: u64,
    #[schema(example = "forgejo")]
    pub forge: String,
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "a1b2c3d4e5f67890abcdef1234567890abcdef12")]
    pub commit_sha: String,
    #[schema(example = "refs/heads/main")]
    pub ref_name: String,
    #[schema(example = "success")]
    pub status: String,
    #[schema(example = 184)]
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StagingArtifact {
    #[schema(example = "550e8400-e29b-41d4-a716-446655440000")]
    pub id: Uuid,
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "1.4.0")]
    pub version: String,
    #[schema(example = "stable")]
    pub channel: String,
    #[schema(example = "a1b2c3d4e5f67890abcdef1234567890abcdef12")]
    pub commit_sha: String,
    #[schema(example = "lauda-x86_64-linux.tar.gz")]
    pub file_name: String,
    #[schema(example = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")]
    pub sha256: String,
    #[schema(example = "https://gambi.2lp.in/api/packages/lumen/generic/lauda/1.4.0/lauda.tar.gz")]
    pub staging_download_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DispatchRecord {
    pub id: String,
    pub app: String,
    pub version: String,
    pub channel: String,
    #[serde(default = "default_dispatch_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_dispatch_kind() -> String {
    "cd".to_string()
}

/// Totais de dispatches calculados no banco (Ticket #80):
/// os cartões do painel usam este resumo, nunca a página filtrada.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct DispatchSummary {
    pub total: usize,
    pub success: usize,
    pub failed: usize,
    pub running: usize,
    pub pending: usize,
    pub bumps: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_updated_at: Option<String>,
}

/// Evento de deployment Gossnab↔Kombinat (contrato único versionado,
/// gossnab#82): notificação do Kombinat ao concluir uma implantação.
/// O Gossnab é a fonte da verdade deste formato; a rota é
/// `POST /api/v1/events/deployment` e a deserialização é estrita
/// (`deny_unknown_fields`): campo desconhecido, ausente ou com tipo
/// errado é rejeitado com erro explícito, sem efeito colateral.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeploymentEvent {
    /// UUID do StagingArtifact que foi despachado (o `id` devolvido por GET /api/v1/artifacts/pending-cd)
    #[schema(example = "550e8400-e29b-41d4-a716-446655440000")]
    pub artifact_id: Uuid,
    /// Slug do aplicativo implantado
    #[schema(example = "lauda")]
    pub app: String,
    /// Versão implantada
    #[schema(example = "1.4.0")]
    pub version: String,
    /// Canal de distribuição do artefato (ex.: stable, dev)
    #[schema(example = "stable")]
    pub channel: String,
    /// Resultado do deploy: valores canônicos "success" e "failure", registrados como relatados pelo Kombinat
    #[schema(example = "success")]
    pub status: String,
    /// true se o pacote de staging foi purgado do registry ao concluir o deploy
    #[schema(example = true)]
    pub staging_purged: bool,
    /// Nós atualizados pela implantação (ex.: ["obizero"])
    #[schema(example = json!(["obizero"]))]
    pub nodes_updated: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueItem {
    pub job_id: String,
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "forgejo")]
    pub forge: String,
    #[schema(example = "in_progress")]
    pub status: String,
    #[schema(example = "build-binaries")]
    pub job: String,
    #[schema(example = "a1b2c3d")]
    pub commit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueResponse {
    pub active_jobs_count: usize,
    pub queue: Vec<QueueItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CiRunEntry {
    pub id: u64,
    pub repo: String,
    pub title: String,
    pub status: String,
    pub commit: String,
    pub html_url: String,
    pub updated_at: String,
    /// Última conferência da reconciliação para esta entrada (Ticket #79).
    #[serde(default)]
    pub fetched_at: String,
}

/// Registro persistido de uma transição de CI (Ticket #78).
/// Fonte primária: webhooks `workflow_job`/`workflow_run`; o polling só reconcilia.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct CiStateRecord {
    pub repo: String,
    /// Chave estável da transição: `job:<id>` ou `run:<id>`.
    pub run_key: String,
    pub run_id: u64,
    pub title: String,
    /// Status normalizado (`running`, `na fila`, `ok`, `falha`).
    pub status: String,
    /// Status bruto vindo da forja (`in_progress`, `completed`, ...).
    pub raw_status: String,
    pub commit: String,
    pub html_url: String,
    /// Momento da transição real, não de uma varredura.
    pub updated_at: String,
    /// Última vez que a reconciliação conferiu este repo na forja (Ticket #79).
    #[serde(default)]
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CiRunsResponse {
    pub total: usize,
    pub running: usize,
    pub queued: usize,
    pub ok: usize,
    pub failed: usize,
    pub runs: Vec<CiRunEntry>,
    /// Divergências corrigidas pela reconciliação desde o boot (Ticket #79).
    #[serde(default)]
    pub divergences_corrected: u64,
}

/// Estado operacional da reconciliação de CI (Ticket #79):
/// backoff por repo, marcapasso de requisições e contadores.
#[derive(Default)]
pub struct CiReconcileState {
    pub backoff: HashMap<String, (u32, std::time::Instant)>,
    pub request_log: std::collections::VecDeque<std::time::Instant>,
    pub fetched_at: HashMap<String, String>,
    pub divergences_corrected: u64,
    pub checks: u64,
    pub cursor: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AppUpdateResponse {
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "stable")]
    pub channel: String,
    #[schema(example = "1.4.0")]
    pub latest_version: String,
    #[schema(example = "https://banca.2lp.in/downloads/lauda/lauda-latest-x86_64-linux.tar.gz")]
    pub download_url: String,
    #[schema(example = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")]
    pub sha256: String,
    #[schema(example = "2026-11-08T11:50:00Z")]
    pub published_at: String,
}

/// Release publicada de um app (Ticket #86): SSOT de
/// `GET /api/v1/apps/{slug}/update` e dos `apps` do catálogo.
/// Nasce só de `DeploymentEvent` com `status = "success"`, com
/// snapshot do `StagingArtifact` despachado (SHA-256 e URL reais
/// registrados para aquele artefato) antes da purga do staging.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AppRelease {
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "1.4.0")]
    pub version: String,
    #[schema(example = "stable")]
    pub channel: String,
    #[schema(example = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")]
    pub sha256: String,
    #[schema(example = "https://gambi.2lp.in/api/packages/lumen/generic/lauda/1.4.0/lauda.tar.gz")]
    pub download_url: String,
    #[schema(example = "2026-11-08T11:50:00Z")]
    pub published_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogApp {
    #[schema(example = "lauda")]
    pub slug: String,
    #[schema(example = "Lauda")]
    pub name: String,
    #[schema(example = "Editor e formatador tipográfico")]
    pub description: String,
    #[schema(example = "1.4.0")]
    pub latest_version: String,
    #[schema(example = "stable")]
    pub channel: String,
    #[schema(example = "https://banca.2lp.in/downloads/lauda/lauda-latest-x86_64-linux.tar.gz")]
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct RepoCiStatus {
    pub name: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct RepoEntry {
    pub name: String,
    pub forge: String,
    pub slug: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub is_upstream: bool,
    #[serde(default)]
    pub is_mirror: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_tickets: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ci_status: Vec<RepoCiStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_host: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoHookRegistration {
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoHealthResponse {
    pub repo: String,
    pub cataloged: bool,
    pub hooks_configured: bool,
    pub last_checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogResponse {
    pub apps: Vec<CatalogApp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<RepoEntry>,
}

#[derive(Default)]
pub struct AppState {
    /// Autenticação de entrada segmentada (Ticket #83); `Default` é
    /// desarmada, o daemon arma via `AuthConfig::from_env`.
    pub auth: crate::auth::AuthConfig,
    pub db: Option<std::sync::Arc<crate::db::Database>>,
    /// Notificador de despacho (Ticket #85): desligado por padrão;
    /// o daemon o monta a partir do ambiente.
    pub notifier: std::sync::Arc<crate::notifications::Notifier>,
    pub active_jobs: std::sync::RwLock<HashMap<String, QueueItem>>,
    pub staging_artifacts: std::sync::RwLock<Vec<StagingArtifact>>,
    pub deployments: std::sync::RwLock<Vec<DeploymentEvent>>,
    pub app_releases: std::sync::RwLock<Vec<AppRelease>>,
    pub catalog_repos: std::sync::RwLock<HashMap<String, RepoEntry>>,
    pub repo_hooks: std::sync::RwLock<HashMap<String, Vec<RepoHookRegistration>>>,
    /// Debounce de borda final dos webhooks de pacote (Ticket #103):
    /// eventos da mesma rajada de uploads aguardam a janela de
    /// silêncio antes de virar um único dispatch.
    pub package_debounce: std::sync::RwLock<crate::package_debounce::PackageDebouncer>,
    pub ci_runs_cache: std::sync::RwLock<Option<(std::time::Instant, CiRunsResponse)>>,
    pub ci_runs_dirty_repos: std::sync::RwLock<std::collections::HashSet<String>>,
    pub ci_reconcile: std::sync::RwLock<CiReconcileState>,
    /// Registro anti-replay do `ci_ready` (Ticket #119): `jti` dos
    /// tokens OIDC já aceitos, cada um com o `exp` dele — a entrada
    /// só vale enquanto o token estiver na janela de validade.
    pub ci_ready_oidc_jti: std::sync::RwLock<HashMap<String, i64>>,
}

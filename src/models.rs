use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Registro de um projeto gerenciado no ecossistema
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

/// Status de execução da esteira de integração contínua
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

/// Pacote efêmero armazenado no Generic Package Registry da forja aguardando a CD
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

/// Notificação enviada pelo Kombinat ao concluir deploy e purga
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeploymentEvent {
    #[schema(example = "550e8400-e29b-41d4-a716-446655440000")]
    pub artifact_id: Uuid,
    #[schema(example = "lauda")]
    pub app: String,
    #[schema(example = "1.4.0")]
    pub version: String,
    #[schema(example = "stable")]
    pub channel: String,
    #[schema(example = "success")]
    pub status: String,
    #[schema(example = true)]
    pub staging_purged: bool,
    #[schema(example = json!(["obizero"]))]
    pub nodes_updated: Vec<String>,
}

/// Visão panorâmica consolidada em tempo real da fila integrada
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QueueItem {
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

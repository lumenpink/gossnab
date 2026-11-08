pub mod models;
pub mod webhooks;

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use models::*;
use std::sync::Arc;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use webhooks::WebhookPayload;

#[derive(OpenApi)]
#[openapi(
    paths(
        get_queue,
        get_pending_cd,
        post_deployment_event,
        post_forgejo_webhook,
        post_github_webhook,
        post_sourcehut_webhook,
    ),
    components(
        schemas(
            App,
            PipelineRun,
            StagingArtifact,
            DeploymentEvent,
            QueueItem,
            QueueResponse,
            WebhookPayload,
        )
    ),
    tags(
        (name = "Gossnab", description = "Fonte Única da Verdade de Releases, Artefatos e Fila Integrada")
    ),
    info(
        title = "Gossnab API",
        version = "1.0.0",
        description = "API canônica do Órgão Central de Abastecimento e Estado do Ecossistema Gosplan."
    )
)]
pub struct ApiDoc;

/// Retorna a representação YAML da especificação OpenAPI 3.1
pub fn openapi_yaml() -> Result<String, serde_yaml::Error> {
    let doc = ApiDoc::openapi();
    doc.to_yaml()
}

#[utoipa::path(
    get,
    path = "/api/v1/queue",
    responses(
        (status = 200, description = "Fila integrada de CI/CD em tempo real", body = QueueResponse)
    )
)]
pub async fn get_queue(State(state): State<Arc<AppState>>) -> Json<QueueResponse> {
    let jobs = state.active_jobs.read().unwrap();
    let queue: Vec<QueueItem> = jobs.values().cloned().collect();
    Json(QueueResponse {
        active_jobs_count: queue.len(),
        queue,
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/artifacts/pending-cd",
    responses(
        (status = 200, description = "Lista de artefatos de staging pendentes para CD", body = Vec<StagingArtifact>)
    )
)]
pub async fn get_pending_cd(State(state): State<Arc<AppState>>) -> Json<Vec<StagingArtifact>> {
    let artifacts = state.staging_artifacts.read().unwrap();
    Json(artifacts.clone())
}

#[utoipa::path(
    post,
    path = "/api/v1/events/deployment",
    request_body = DeploymentEvent,
    responses(
        (status = 200, description = "Deploy e purga de staging confirmados")
    )
)]
pub async fn post_deployment_event(
    State(state): State<Arc<AppState>>,
    Json(event): Json<DeploymentEvent>,
) -> &'static str {
    let mut artifacts = state.staging_artifacts.write().unwrap();
    artifacts.retain(|a| a.id != event.artifact_id);
    "OK"
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/forgejo",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook Forgejo aceito para processamento assíncrono")
    )
)]
pub async fn post_forgejo_webhook(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> StatusCode {
    if let Some(job) = payload.get("workflow_job") {
        let app = payload["repository"]["name"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        let job_id = job["id"].to_string();
        let status = job["status"].as_str().unwrap_or("in_progress").to_string();
        let job_name = job["name"].as_str().unwrap_or("job").to_string();
        let commit = job["head_sha"].as_str().unwrap_or("").to_string();

        let mut active = state.active_jobs.write().unwrap();
        if status == "completed" {
            active.remove(&job_id);
        } else {
            active.insert(
                job_id.clone(),
                QueueItem {
                    job_id,
                    app,
                    forge: "forgejo".to_string(),
                    status,
                    job: job_name,
                    commit,
                },
            );
        }
    }
    StatusCode::ACCEPTED
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/github",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook GitHub aceito para processamento assíncrono")
    )
)]
pub async fn post_github_webhook(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<serde_json::Value>,
) -> StatusCode {
    StatusCode::ACCEPTED
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/sourcehut",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook SourceHut aceito para processamento assíncrono")
    )
)]
pub async fn post_sourcehut_webhook(
    State(_state): State<Arc<AppState>>,
    Json(_payload): Json<serde_json::Value>,
) -> StatusCode {
    StatusCode::ACCEPTED
}

/// Cria o router oficial com Swagger UI e endpoints de webhook e consulta
pub fn app_router() -> Router {
    let state = Arc::new(AppState::default());
    app_router_with_state(state)
}

pub fn app_router_with_state(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .route("/api/v1/queue", get(get_queue))
        .route("/api/v1/artifacts/pending-cd", get(get_pending_cd))
        .route("/api/v1/events/deployment", post(post_deployment_event))
        .route("/api/v1/webhooks/forgejo", post(post_forgejo_webhook))
        .route("/api/v1/webhooks/github", post(post_github_webhook))
        .route("/api/v1/webhooks/sourcehut", post(post_sourcehut_webhook))
        .route(
            "/api/v1/openapi.yaml",
            get(|| async {
                match openapi_yaml() {
                    Ok(yaml) => (
                        [(axum::http::header::CONTENT_TYPE, "application/yaml")],
                        yaml,
                    ),
                    Err(e) => (
                        [(axum::http::header::CONTENT_TYPE, "text/plain")],
                        e.to_string(),
                    ),
                }
            }),
        )
        .with_state(state)
}

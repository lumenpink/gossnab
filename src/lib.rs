pub mod models;
pub mod webhooks;

use axum::{
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use models::*;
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
pub async fn get_queue() -> Json<QueueResponse> {
    Json(QueueResponse {
        active_jobs_count: 0,
        queue: vec![],
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/artifacts/pending-cd",
    responses(
        (status = 200, description = "Lista de artefatos de staging pendentes para CD", body = Vec<StagingArtifact>)
    )
)]
pub async fn get_pending_cd() -> Json<Vec<StagingArtifact>> {
    Json(vec![])
}

#[utoipa::path(
    post,
    path = "/api/v1/events/deployment",
    request_body = DeploymentEvent,
    responses(
        (status = 200, description = "Deploy e purga de staging confirmados")
    )
)]
pub async fn post_deployment_event(Json(_event): Json<DeploymentEvent>) -> &'static str {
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
pub async fn post_forgejo_webhook(Json(_payload): Json<serde_json::Value>) -> StatusCode {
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
pub async fn post_github_webhook(Json(_payload): Json<serde_json::Value>) -> StatusCode {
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
pub async fn post_sourcehut_webhook(Json(_payload): Json<serde_json::Value>) -> StatusCode {
    StatusCode::ACCEPTED
}

/// Cria o router oficial com Swagger UI e endpoints de webhook e consulta
pub fn app_router() -> Router {
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .route("/api/v1/queue", get(get_queue))
        .route("/api/v1/artifacts/pending-cd", get(get_pending_cd))
        .route("/api/v1/events/deployment", post(post_deployment_event))
        .route("/api/v1/webhooks/forgejo", post(post_forgejo_webhook))
        .route("/api/v1/webhooks/github", post(post_github_webhook))
        .route("/api/v1/webhooks/sourcehut", post(post_sourcehut_webhook))
        .route("/api/v1/openapi.yaml", get(|| async {
            match openapi_yaml() {
                Ok(yaml) => ([(axum::http::header::CONTENT_TYPE, "application/yaml")], yaml),
                Err(e) => ([(axum::http::header::CONTENT_TYPE, "text/plain")], e.to_string()),
            }
        }))
}

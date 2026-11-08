pub mod models;

use axum::{routing::get, routing::post, Json, Router};
use models::*;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

#[derive(OpenApi)]
#[openapi(
    paths(
        get_queue,
        get_pending_cd,
        post_deployment_event,
    ),
    components(
        schemas(
            App,
            PipelineRun,
            StagingArtifact,
            DeploymentEvent,
            QueueItem,
            QueueResponse,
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

/// Cria o router oficial com Swagger UI e raw openapi.yaml
pub fn app_router() -> Router {
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.yaml", ApiDoc::openapi()))
        .route("/api/v1/queue", get(get_queue))
        .route("/api/v1/artifacts/pending-cd", get(get_pending_cd))
        .route("/api/v1/events/deployment", post(post_deployment_event))
        .route("/api/v1/openapi.yaml", get(|| async {
            match openapi_yaml() {
                Ok(yaml) => ([(axum::http::header::CONTENT_TYPE, "application/yaml")], yaml),
                Err(e) => ([(axum::http::header::CONTENT_TYPE, "text/plain")], e.to_string()),
            }
        }))
}

pub mod ai;
pub mod catalog;
pub mod cli;
pub mod config;
pub mod db;
pub mod forges;
pub mod hooks;
pub mod models;
pub mod scaffold;
pub mod server_cli;
pub mod tickets;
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
        get_healthz,
        get_queue,
        get_pending_cd,
        post_deployment_event,
        get_app_update,
        get_catalog,
        post_catalog_ingest,
        post_repo_hook,
        get_repo_health,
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
            AppUpdateResponse,
            CatalogApp,
            CatalogResponse,
            RepoEntry,
            RepoCiStatus,
            RepoHookRegistration,
            RepoHealthResponse,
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
    path = "/healthz",
    responses(
        (status = 200, description = "Probe de vitalidade e integridade do Gossnab")
    )
)]
pub async fn get_healthz() -> &'static str {
    "OK"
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
    let mut deps = state.deployments.write().unwrap();
    deps.push(event);
    "OK"
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateQuery {
    pub channel: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/apps/{slug}/update",
    params(
        ("slug" = String, Path, description = "Slug do aplicativo"),
    ),
    responses(
        (status = 200, description = "Informações de atualização para o app e canal solicitado", body = AppUpdateResponse)
    )
)]
pub async fn get_app_update(
    axum::extract::Path(slug): axum::extract::Path<String>,
    axum::extract::Query(query): axum::extract::Query<UpdateQuery>,
) -> Json<AppUpdateResponse> {
    let channel = query.channel.unwrap_or_else(|| "stable".to_string());
    Json(AppUpdateResponse {
        app: slug.clone(),
        channel: channel.clone(),
        latest_version: "1.4.0".to_string(),
        download_url: format!(
            "https://banca.2lp.in/downloads/{}/{}-latest-x86_64-linux.tar.gz",
            slug, slug
        ),
        sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
        published_at: "2026-11-08T11:50:00Z".to_string(),
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/catalog",
    responses(
        (status = 200, description = "Catálogo consolidado de aplicativos e repositórios do ecossistema", body = CatalogResponse)
    )
)]
pub async fn get_catalog(State(state): State<Arc<AppState>>) -> Json<CatalogResponse> {
    let repos: Vec<RepoEntry> = if let Some(ref db) = state.db {
        db.get_all_repos().unwrap_or_else(|_| {
            state
                .catalog_repos
                .read()
                .unwrap()
                .values()
                .cloned()
                .collect()
        })
    } else {
        state
            .catalog_repos
            .read()
            .unwrap()
            .values()
            .cloned()
            .collect()
    };
    Json(CatalogResponse {
        apps: vec![
            CatalogApp {
                slug: "lauda".to_string(),
                name: "Lauda".to_string(),
                description: "Editor e formatador tipográfico".to_string(),
                latest_version: "1.4.0".to_string(),
                channel: "stable".to_string(),
                download_url:
                    "https://banca.2lp.in/downloads/lauda/lauda-latest-x86_64-linux.tar.gz"
                        .to_string(),
            },
            CatalogApp {
                slug: "cccp".to_string(),
                name: "CCCP".to_string(),
                description: "Maestro central do ecossistema Gosplan".to_string(),
                latest_version: "3.2.0".to_string(),
                channel: "stable".to_string(),
                download_url: "https://banca.2lp.in/downloads/cccp/cccp-latest-x86_64-linux.tar.gz"
                    .to_string(),
            },
        ],
        repos,
    })
}

#[utoipa::path(
    post,
    path = "/api/v1/catalog/ingest",
    request_body = Vec<RepoEntry>,
    responses(
        (status = 200, description = "Ingestão de repositórios no catálogo concluída")
    )
)]
pub async fn post_catalog_ingest(
    State(state): State<Arc<AppState>>,
    Json(repos): Json<Vec<RepoEntry>>,
) -> StatusCode {
    if let Some(ref db) = state.db {
        let _ = db.upsert_repos(&repos);
    }
    let mut catalog = state.catalog_repos.write().unwrap();
    for repo in repos {
        catalog.insert(repo.slug.clone(), repo);
    }
    StatusCode::OK
}

#[utoipa::path(
    post,
    path = "/api/v1/repos/{owner}/{repo}/hooks",
    params(
        ("owner" = String, Path, description = "Proprietário ou organização do repositório"),
        ("repo" = String, Path, description = "Nome do repositório"),
    ),
    request_body = RepoHookRegistration,
    responses(
        (status = 201, description = "Webhook do repositório cadastrado com sucesso")
    )
)]
pub async fn post_repo_hook(
    State(state): State<Arc<AppState>>,
    axum::extract::Path((owner, repo)): axum::extract::Path<(String, String)>,
    Json(reg): Json<RepoHookRegistration>,
) -> StatusCode {
    let slug = format!("{}/{}", owner, repo);
    let mut hooks = state.repo_hooks.write().unwrap();
    hooks.entry(slug).or_default().push(reg);
    StatusCode::CREATED
}

#[utoipa::path(
    get,
    path = "/api/v1/repos/{owner}/{repo}/health",
    params(
        ("owner" = String, Path, description = "Proprietário ou organização do repositório"),
        ("repo" = String, Path, description = "Nome do repositório"),
    ),
    responses(
        (status = 200, description = "Diagnóstico de saúde e estado do repositório", body = RepoHealthResponse)
    )
)]
pub async fn get_repo_health(
    State(state): State<Arc<AppState>>,
    axum::extract::Path((owner, repo)): axum::extract::Path<(String, String)>,
) -> Json<RepoHealthResponse> {
    let slug = format!("{}/{}", owner, repo);
    let cataloged = state.catalog_repos.read().unwrap().contains_key(&slug);
    let hooks_configured = state
        .repo_hooks
        .read()
        .unwrap()
        .get(&slug)
        .map(|h| !h.is_empty())
        .unwrap_or(false);
    Json(RepoHealthResponse {
        repo: slug,
        cataloged,
        hooks_configured,
        last_checked_at: chrono::Utc::now().to_rfc3339(),
    })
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

    if let Some(pkg) = payload.get("package") {
        let app = pkg["name"]
            .as_str()
            .or_else(|| payload["repository"]["name"].as_str())
            .unwrap_or("unknown")
            .to_string();
        let version = pkg["version"].as_str().unwrap_or("0.1.0").to_string();
        let channel = if version.contains("dev") || version.contains("nightly") {
            "nightly".to_string()
        } else {
            "stable".to_string()
        };

        let now = chrono::Utc::now().to_rfc3339();
        let dispatch_id = format!("disp-{}", uuid::Uuid::new_v4());

        let record = DispatchRecord {
            id: dispatch_id.clone(),
            app: app.clone(),
            version: version.clone(),
            channel: channel.clone(),
            status: "pending".to_string(),
            error_message: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        };

        if let Some(ref db) = state.db {
            let _ = db.insert_dispatch(&record);
        }

        {
            let mut artifacts = state.staging_artifacts.write().unwrap();
            artifacts.push(StagingArtifact {
                id: uuid::Uuid::new_v4(),
                app: app.clone(),
                version: version.clone(),
                channel: channel.clone(),
                commit_sha: "head".to_string(),
                file_name: format!("{}-{}.tar.gz", app, version),
                sha256: "".to_string(),
                staging_download_url: format!(
                    "https://gambi.2lp.in/api/packages/lumen/generic/{}/{}/{}-{}.tar.gz",
                    app, version, app, version
                ),
            });
        }

        let app_task = app.clone();
        let version_task = version.clone();
        let channel_task = channel.clone();
        let id_task = dispatch_id;
        let db_task = state.db.clone();
        let workspace_task = crate::config::resolve_workspace_root()
            .unwrap_or_else(|_| std::path::PathBuf::from("."));

        tokio::spawn(async move {
            let mut cmd = tokio::process::Command::new("kn");
            let args = crate::catalog::build_kn_dispatch_args(
                &workspace_task,
                &app_task,
                &version_task,
                &channel_task,
            );
            cmd.args(&args);

            match cmd.output().await {
                Ok(out) => {
                    if out.status.success() {
                        if let Some(ref db) = db_task {
                            let _ = db.update_dispatch_status(&id_task, "success", None);
                        }
                    } else {
                        let err = String::from_utf8_lossy(&out.stderr).to_string();
                        if let Some(ref db) = db_task {
                            let _ = db.update_dispatch_status(&id_task, "failed", Some(&err));
                        }
                    }
                }
                Err(e) => {
                    let err = format!("Falha ao invocar kn dispatch: {}", e);
                    if let Some(ref db) = db_task {
                        let _ = db.update_dispatch_status(&id_task, "failed", Some(&err));
                    }
                }
            }
        });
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
    let db_path = crate::db::default_db_path();
    let db = crate::db::Database::open(&db_path).ok().map(Arc::new);
    let state = AppState {
        db,
        ..Default::default()
    };
    app_router_with_state(Arc::new(state))
}

pub fn app_router_with_state(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .route("/healthz", get(get_healthz))
        .route("/api/v1/queue", get(get_queue))
        .route("/api/v1/artifacts/pending-cd", get(get_pending_cd))
        .route("/api/v1/events/deployment", post(post_deployment_event))
        .route("/api/v1/apps/:slug/update", get(get_app_update))
        .route("/api/v1/catalog", get(get_catalog))
        .route("/api/v1/catalog/ingest", post(post_catalog_ingest))
        .route("/api/v1/repos/:owner/:repo/hooks", post(post_repo_hook))
        .route("/api/v1/repos/:owner/:repo/health", get(get_repo_health))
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

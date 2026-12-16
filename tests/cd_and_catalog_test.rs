use axum::{
    body::to_bytes,
    http::{Request, StatusCode},
};
use gossnab::app_router_with_state;
use gossnab::models::{AppState, DeploymentEvent, StagingArtifact};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn test_pending_cd_and_deployment_events() {
    let state = Arc::new(AppState::default());
    let artifact_id = Uuid::new_v4();
    let artifact = StagingArtifact {
        id: artifact_id,
        app: "lauda".to_string(),
        version: "1.4.0".to_string(),
        channel: "stable".to_string(),
        commit_sha: "a1b2c3d4e5f67890abcdef1234567890abcdef12".to_string(),
        file_name: "lauda-x86_64-linux.tar.gz".to_string(),
        sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
        staging_download_url:
            "https://gambi.2lp.in/api/packages/lumen/generic/lauda/1.4.0/lauda.tar.gz".to_string(),
    };

    // Insere artefato de teste na lista de staging
    {
        let mut list = state.staging_artifacts.write().unwrap();
        list.push(artifact);
    }

    let app = app_router_with_state(state.clone());

    // 1. GET /api/v1/artifacts/pending-cd
    let req = Request::builder()
        .uri("/api/v1/artifacts/pending-cd")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let artifacts: Vec<StagingArtifact> = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].app, "lauda");

    // 2. POST /api/v1/events/deployment
    let event = DeploymentEvent {
        artifact_id,
        app: "lauda".to_string(),
        version: "1.4.0".to_string(),
        channel: "stable".to_string(),
        status: "success".to_string(),
        staging_purged: true,
        nodes_updated: vec!["obizero".to_string()],
    };

    let req = Request::builder()
        .uri("/api/v1/events/deployment")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&event).unwrap(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Valida que a lista de staging foi limpa/purgada
    let req = Request::builder()
        .uri("/api/v1/artifacts/pending-cd")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body_bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let artifacts: Vec<StagingArtifact> = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(artifacts.len(), 0);
}

#[tokio::test]
async fn test_app_update_and_catalog() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());

    // 1. GET /api/v1/apps/lauda/update — Ticket #86: sem release
    // registrada para o slug, a resposta é 404 explícito, nunca
    // uma versão inventada (o comportamento antigo devolvia 200
    // com constantes). O fluxo completo release → update vive em
    // tests/app_releases_update_test.rs.
    let req = Request::builder()
        .uri("/api/v1/apps/lauda/update?channel=stable")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // 2. GET /api/v1/catalog
    let req = Request::builder()
        .uri("/api/v1/catalog")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

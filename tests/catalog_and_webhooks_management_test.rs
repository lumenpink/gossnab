use axum::{
    body::to_bytes,
    http::{Request, StatusCode},
};
use gossnab::app_router_with_state;
use gossnab::models::{AppState, RepoEntry, RepoHealthResponse, RepoHookRegistration};
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn test_catalog_ingestion_and_repo_retrieval() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());

    let sample_repo = RepoEntry {
        name: "test-app".to_string(),
        forge: "forgejo".to_string(),
        slug: "lumen/test-app".to_string(),
        aliases: vec!["gambi:test-app".to_string()],
        description: "Test application".to_string(),
        topics: vec!["rust".to_string(), "gost".to_string()],
        license: "GPL-3.0".to_string(),
        website: "https://test.2lp.in".to_string(),
        is_upstream: false,
        is_mirror: false,
        open_tickets: Some(2),
        ci_status: vec![],
        canonical_url: Some("https://gambi.2lp.in/lumen/test-app".to_string()),
        server_host: Some("gambi.2lp.in".to_string()),
    };

    // 1. Ingest via POST /api/v1/catalog/ingest
    let req = Request::builder()
        .uri("/api/v1/catalog/ingest")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&vec![sample_repo.clone()]).unwrap(),
        ))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 2. Retrieve via GET /api/v1/catalog
    let req = Request::builder()
        .uri("/api/v1/catalog")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let body_str = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(
        body_str.contains("test-app"),
        "Catalog must contain ingested repo: {}",
        body_str
    );
}

#[tokio::test]
async fn test_repo_webhook_registration_and_health_check() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());

    let reg = RepoHookRegistration {
        events: vec!["push".to_string(), "pull_request".to_string()],
        target_url: Some("https://gossnab.2lp.in/api/v1/webhooks/forgejo".to_string()),
    };

    // 1. POST /api/v1/repos/lumen/test-app/hooks
    let req = Request::builder()
        .uri("/api/v1/repos/lumen/test-app/hooks")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(serde_json::to_string(&reg).unwrap()))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // 2. GET /api/v1/repos/lumen/test-app/health
    let req = Request::builder()
        .uri("/api/v1/repos/lumen/test-app/health")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let health: RepoHealthResponse = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(health.repo, "lumen/test-app");
    assert!(health.hooks_configured);
}

#[tokio::test]
async fn test_mutation_unknown_repo_health() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());

    let req = Request::builder()
        .uri("/api/v1/repos/nonexistent/app/health")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body_bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let health: RepoHealthResponse = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(health.repo, "nonexistent/app");
    assert!(!health.cataloged);
    assert!(!health.hooks_configured);
}

#[test]
fn test_mutation_repo_entry_rejects_unknown_fields() {
    let json_with_unknown = r#"{
        "name": "app",
        "forge": "forgejo",
        "slug": "lumen/app",
        "description": "desc",
        "license": "GPL-3.0",
        "website": "https://app.2lp.in",
        "is_upstream": false,
        "is_mirror": false,
        "unknown_mutant_field": true
    }"#;

    let res: Result<RepoEntry, _> = serde_json::from_str(json_with_unknown);
    assert!(
        res.is_err(),
        "RepoEntry must reject unknown fields fail-fast"
    );
}

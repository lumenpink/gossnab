use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::sync::Arc;
use tower::ServiceExt;

use gossnab::db::Database;
use gossnab::models::{AppState, DispatchRecord};

#[tokio::test]
async fn test_dispatch_retry_endpoint() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_gossnab.db");
    let db = Database::open(&db_path).unwrap();

    let original = DispatchRecord {
        id: "disp-failed-123".to_string(),
        app: "banca".to_string(),
        version: "0.1.0-dev.524".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: Some(
            "kn delivery --app banca --channel nightly --version 0.1.0-dev.524".to_string(),
        ),
        status: "failed".to_string(),
        error_message: Some("Network timeout".to_string()),
        log_output: Some("Error: timeout".to_string()),
        duration_ms: Some(150),
        created_at: "2026-11-23T10:00:00Z".to_string(),
        updated_at: "2026-11-23T10:00:01Z".to_string(),
    };
    db.insert_dispatch(&original).unwrap();

    let state = Arc::new(AppState {
        db: Some(Arc::new(db)),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    // 1. Invoca retry sobre dispatch existente
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/dispatches/disp-failed-123/retry")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let new_id = json_res["new_dispatch_id"].as_str().unwrap();
    assert!(
        new_id.starts_with("disp-"),
        "Novo id deve comecar com disp-: {}",
        new_id
    );
    assert_ne!(
        new_id, "disp-failed-123",
        "Novo id nao pode ser igual ao anterior"
    );

    // 2. Invoca retry sobre dispatch inexistente -> 404
    let req_not_found = Request::builder()
        .method("POST")
        .uri("/api/v1/dispatches/disp-inexistente/retry")
        .body(Body::empty())
        .unwrap();

    let res_not_found = app.oneshot(req_not_found).await.unwrap();
    assert_eq!(res_not_found.status(), StatusCode::NOT_FOUND);
}

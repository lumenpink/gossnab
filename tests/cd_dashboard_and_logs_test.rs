use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, DispatchRecord};
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::NamedTempFile;
use tower::ServiceExt;

#[test]
fn test_sanitize_log_output_redacts_tokens() {
    let raw = "Authorization: Bearer my-secret-jwt-123\nHeader: token deadbeef9876\nGAMBI_2LP_IN_TOKEN=supersecret\nCLOUDFLARE_API_TOKEN=cf_tok_999\nOK: deploy concluido";
    let clean = gossnab::sanitize_log_output(raw);
    assert!(!clean.contains("my-secret-jwt-123"));
    assert!(!clean.contains("deadbeef9876"));
    assert!(!clean.contains("supersecret"));
    assert!(!clean.contains("cf_tok_999"));
    assert!(clean.contains("OK: deploy concluido"));
}

#[tokio::test]
async fn test_cd_dashboard_html_and_dispatches_api() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());

    let cd_rec = DispatchRecord {
        id: "disp-cd-1".to_string(),
        app: "lauda".to_string(),
        version: "1.5.0".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        command: Some("kn delivery --app lauda --version 1.5.0".to_string()),
        status: "success".to_string(),
        error_message: None,
        log_output: Some("★ [KOMBINAT] Deploy concluido em obizero".to_string()),
        duration_ms: Some(1420),
        created_at: "2026-11-21T07:00:00Z".to_string(),
        updated_at: "2026-11-21T07:00:01Z".to_string(),
    };
    let bump_rec = DispatchRecord {
        id: "disp-bump-1".to_string(),
        app: "urupema".to_string(),
        version: "0.2.0".to_string(),
        channel: "stable".to_string(),
        kind: "bump".to_string(),
        command: Some("kn cascade --source urupema --version 0.2.0".to_string()),
        status: "success".to_string(),
        error_message: None,
        log_output: Some("★ Bump propagado para lauda".to_string()),
        duration_ms: Some(830),
        created_at: "2026-11-21T07:05:00Z".to_string(),
        updated_at: "2026-11-21T07:05:01Z".to_string(),
    };
    db.insert_dispatch(&cd_rec).unwrap();
    db.insert_dispatch(&bump_rec).unwrap();

    let state = Arc::new(AppState {
        db: Some(db),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    // 1. GET / deve servir painel HTML embutido
    let res = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&html_bytes);
    assert!(html.contains("Gossnab") && html.contains("Kombinat"));

    // 2. GET /api/v1/dispatches?kind=bump deve filtrar apenas bumps
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/dispatches?kind=bump")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let list: Vec<DispatchRecord> = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "disp-bump-1");
    assert_eq!(list[0].kind, "bump");

    // 3. GET /api/v1/dispatches/disp-cd-1 deve retornar log completo
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dispatches/disp-cd-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let detail: DispatchRecord = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        detail.log_output.as_deref(),
        Some("★ [KOMBINAT] Deploy concluido em obizero")
    );
    assert_eq!(detail.duration_ms, Some(1420));
}

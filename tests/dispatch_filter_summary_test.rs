//! Ticket #80: filtros de dispatches no SQL (antes do LIMIT),
//! resumo com totais reais do banco e painel usando o resumo.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, DispatchRecord, DispatchSummary};
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;

fn rec(id: &str, app: &str, status: &str, kind: &str, created: &str) -> DispatchRecord {
    DispatchRecord {
        id: id.to_string(),
        app: app.to_string(),
        version: "1.0.0".to_string(),
        channel: "stable".to_string(),
        kind: kind.to_string(),
        command: None,
        status: status.to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: created.to_string(),
        updated_at: created.to_string(),
    }
}

fn seeded_db() -> (Arc<Database>, tempfile::TempDir) {
    let dir = tempdir().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("gossnab.db")).unwrap());
    // 150 dispatches recentes de outro app empurram os do app "antigo"
    // para fora da primeira página de 100.
    for i in 0..150 {
        db.insert_dispatch(&rec(
            &format!("disp-outro-{}", i),
            "outro",
            "success",
            "cd",
            &format!("2026-12-15T10:{:02}:{:02}Z", i / 60, i % 60),
        ))
        .unwrap();
    }
    for i in 0..3 {
        db.insert_dispatch(&rec(
            &format!("disp-antigo-{}", i),
            "antigo",
            "failed",
            "bump",
            &format!("2026-12-01T08:00:0{}Z", i),
        ))
        .unwrap();
    }
    (db, dir)
}

#[test]
fn test_list_dispatches_filters_in_sql_before_limit() {
    let (db, _dir) = seeded_db();
    let found = db
        .list_dispatches(Some("antigo"), None, None, 100)
        .unwrap();
    assert_eq!(found.len(), 3, "filtro deve achar registros fora da 1ª página");
    assert!(found.iter().all(|d| d.app == "antigo"));

    let by_status = db
        .list_dispatches(None, Some("failed"), None, 100)
        .unwrap();
    assert_eq!(by_status.len(), 3);

    let by_kind = db.list_dispatches(None, None, Some("bump"), 100).unwrap();
    assert_eq!(by_kind.len(), 3);
}

#[test]
fn test_dispatch_summary_counts_from_database() {
    let (db, _dir) = seeded_db();
    let summary: DispatchSummary = db.dispatch_summary().unwrap();
    assert_eq!(summary.total, 153);
    assert_eq!(summary.success, 150);
    assert_eq!(summary.failed, 3);
    assert_eq!(summary.running, 0);
    assert_eq!(summary.pending, 0);
    assert_eq!(summary.bumps, 3);
    assert_eq!(
        summary.latest_updated_at.as_deref(),
        Some("2026-12-15T10:02:29Z")
    );
}

#[tokio::test]
async fn test_summary_endpoint_and_dashboard_use_real_totals() {
    let (db, _dir) = seeded_db();
    let state = Arc::new(AppState {
        db: Some(db),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/dispatches/summary")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let summary: DispatchSummary = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(summary.total, 153);
    assert_eq!(summary.failed, 3);

    // O painel busca o resumo e mostra a idade dos dados, não a hora local.
    let res = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let html = String::from_utf8_lossy(
        &res.into_body().collect().await.unwrap().to_bytes(),
    )
    .to_string();
    assert!(html.contains("/api/v1/dispatches/summary"));
    assert!(html.contains("Dados até"));
    assert!(!html.contains("Atualizado às ' + new Date()"));
}

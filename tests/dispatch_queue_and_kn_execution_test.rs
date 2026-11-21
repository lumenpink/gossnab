use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::DispatchRecord;
use tempfile::NamedTempFile;
use tower::ServiceExt;

#[test]
fn test_database_dispatch_persistence_and_transition() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Database::open(tmp.path()).unwrap();

    let record = DispatchRecord {
        id: "disp-101".to_string(),
        app: "lauda".to_string(),
        version: "1.4.0".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        status: "pending".to_string(),
        error_message: None,
        created_at: "2026-11-16T20:00:00Z".to_string(),
        updated_at: "2026-11-16T20:00:00Z".to_string(),
        ..Default::default()
    };

    db.insert_dispatch(&record).expect("insert dispatch");

    let pending = db.get_dispatches_by_status("pending").unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].app, "lauda");

    db.update_dispatch_status("disp-101", "success", None)
        .expect("update dispatch");

    let pending_after = db.get_dispatches_by_status("pending").unwrap();
    assert_eq!(pending_after.len(), 0);

    let success = db.get_dispatches_by_status("success").unwrap();
    assert_eq!(success.len(), 1);
}

#[tokio::test]
async fn test_forgejo_package_created_webhook_enqueues_dispatch() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "created",
        "repository": {
            "name": "lauda"
        },
        "package": {
            "name": "lauda",
            "version": "1.4.0",
            "package_type": "generic"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "package")
        .body(Body::from(payload))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
}

#[test]
fn test_mutation_dispatch_status_failed_and_channel_variants() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Database::open(tmp.path()).unwrap();

    let d_nightly = DispatchRecord {
        id: "disp-nightly-1".to_string(),
        app: "cccp".to_string(),
        version: "3.3.0-dev.12".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        status: "pending".to_string(),
        error_message: None,
        created_at: "2026-11-16T20:10:00Z".to_string(),
        updated_at: "2026-11-16T20:10:00Z".to_string(),
        ..Default::default()
    };
    db.insert_dispatch(&d_nightly).unwrap();

    db.update_dispatch_status("disp-nightly-1", "failed", Some("R2 upload timeout 30s"))
        .unwrap();

    let failed = db.get_dispatches_by_status("failed").unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].app, "cccp");
    assert_eq!(failed[0].channel, "nightly");
    assert_eq!(
        failed[0].error_message.as_deref(),
        Some("R2 upload timeout 30s")
    );
}

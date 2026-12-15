//! Ticket #81: artefatos de staging e deployments persistidos em SQLite
//! e reaper de dispatches órfãos (nada de `running` eterno).

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, DeploymentEvent, DispatchRecord, StagingArtifact};
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;

fn artifact(id: uuid::Uuid, app: &str) -> StagingArtifact {
    StagingArtifact {
        id,
        app: app.to_string(),
        version: "1.0.0".to_string(),
        channel: "stable".to_string(),
        commit_sha: "head".to_string(),
        file_name: format!("{}-1.0.0.tar.gz", app),
        sha256: String::new(),
        staging_download_url: format!(
            "https://gambi.2lp.in/api/packages/lumen/generic/{}/1.0.0/x.tar.gz",
            app
        ),
    }
}

fn dispatch(id: &str, status: &str, updated: &str) -> DispatchRecord {
    DispatchRecord {
        id: id.to_string(),
        app: "lauda".to_string(),
        version: "1.0.0".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        command: Some("kn delivery".to_string()),
        status: status.to_string(),
        error_message: None,
        log_output: Some("log parcial".to_string()),
        duration_ms: None,
        created_at: updated.to_string(),
        updated_at: updated.to_string(),
    }
}

#[test]
fn test_staging_and_deployments_persist_across_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("gossnab.db");
    let id = uuid::Uuid::new_v4();
    {
        let db = Database::open(&path).unwrap();
        db.upsert_staging_artifact(&artifact(id, "lauda")).unwrap();
        db.insert_deployment(&DeploymentEvent {
            artifact_id: id,
            app: "lauda".to_string(),
            version: "1.0.0".to_string(),
            channel: "stable".to_string(),
            status: "success".to_string(),
            staging_purged: true,
            nodes_updated: vec!["obizero".to_string()],
        })
        .unwrap();
    }
    let db = Database::open(&path).unwrap();
    let arts = db.list_staging_artifacts().unwrap();
    assert_eq!(arts.len(), 1);
    assert_eq!(arts[0].app, "lauda");
    let deps = db.list_deployments().unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].nodes_updated, vec!["obizero".to_string()]);

    db.delete_staging_artifact(&id).unwrap();
    assert!(db.list_staging_artifacts().unwrap().is_empty());
}

#[tokio::test]
async fn test_pending_cd_and_deployment_survive_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("gossnab.db");
    let id = uuid::Uuid::new_v4();
    let db = Arc::new(Database::open(&path).unwrap());
    db.upsert_staging_artifact(&artifact(id, "kombinat"))
        .unwrap();

    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    // pending-cd lê do banco
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/artifacts/pending-cd")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let pending: Vec<StagingArtifact> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(pending.len(), 1);

    // Evento de deployment remove o artefato e persiste o deployment
    let event = DeploymentEvent {
        artifact_id: id,
        app: "kombinat".to_string(),
        version: "1.0.0".to_string(),
        channel: "stable".to_string(),
        status: "success".to_string(),
        staging_purged: true,
        nodes_updated: vec!["obizero".to_string()],
    };
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/events/deployment")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&event).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    drop(app);
    drop(db);

    // "Restart": novo estado e router sobre o mesmo arquivo
    let db2 = Arc::new(Database::open(&path).unwrap());
    let state2 = Arc::new(AppState {
        db: Some(db2.clone()),
        ..Default::default()
    });
    let app2 = gossnab::app_router_with_state(state2);
    let res = app2
        .oneshot(
            Request::builder()
                .uri("/api/v1/artifacts/pending-cd")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let pending2: Vec<StagingArtifact> = serde_json::from_slice(&bytes).unwrap();
    assert!(
        pending2.is_empty(),
        "artefato despachado não volta após restart"
    );
    assert_eq!(db2.list_deployments().unwrap().len(), 1);
}

#[test]
fn test_reaper_collects_orphan_dispatches() {
    let dir = tempdir().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("gossnab.db")).unwrap());
    db.insert_dispatch(&dispatch("d-old", "running", "2026-12-01T00:00:00Z"))
        .unwrap();
    db.insert_dispatch(&dispatch(
        "d-fresh",
        "running",
        &chrono::Utc::now().to_rfc3339(),
    ))
    .unwrap();
    db.insert_dispatch(&dispatch("d-done", "success", "2026-12-01T00:00:00Z"))
        .unwrap();

    let state = AppState {
        db: Some(db.clone()),
        ..Default::default()
    };

    // Com idade máxima de 1h, só o antigo é órfão.
    let reaped =
        gossnab::reap_orphan_dispatches(&state, Some(std::time::Duration::from_secs(3600)));
    assert_eq!(reaped, 1);
    let old = db.get_dispatch_by_id("d-old").unwrap().unwrap();
    assert_eq!(old.status, "failed");
    assert!(old.error_message.as_deref().unwrap_or("").contains("órfão"));
    assert_eq!(old.log_output.as_deref(), Some("log parcial"));
    let fresh = db.get_dispatch_by_id("d-fresh").unwrap().unwrap();
    assert_eq!(fresh.status, "running");

    // Sem limite de idade (boot): todo pending/running é órfão por definição.
    let reaped_boot = gossnab::reap_orphan_dispatches(&state, None);
    assert_eq!(reaped_boot, 1);
    let fresh2 = db.get_dispatch_by_id("d-fresh").unwrap().unwrap();
    assert_eq!(fresh2.status, "failed");
    let done = db.get_dispatch_by_id("d-done").unwrap().unwrap();
    assert_eq!(done.status, "success");
}

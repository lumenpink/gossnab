//! Ticket #78: webhook como fonte primária do estado de CI, persistido em SQLite.
//! O estado de CI deve nascer das transições `workflow_job`/`workflow_run`,
//! sobreviver a restart e alimentar `/api/v1/ci/runs` e `/api/v1/queue`
//! a partir da mesma fonte persistida, sem nenhuma consulta à forja.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, CiRunsResponse, QueueResponse};
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;

fn state_with_db(db: &Arc<Database>) -> Arc<AppState> {
    Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    })
}

async fn post_webhook(app: &axum::Router, payload: &str) {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
}

async fn get_json<T: serde::de::DeserializeOwned>(app: &axum::Router, uri: &str) -> T {
    let res = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn test_ci_state_persists_across_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("gossnab.db");
    let db = Database::open(&path).unwrap();
    let rec = gossnab::models::CiStateRecord {
        repo: "lauda".to_string(),
        run_key: "job:101".to_string(),
        run_id: 101,
        title: "compile-binaries".to_string(),
        status: "running".to_string(),
        raw_status: "in_progress".to_string(),
        commit: "abc1234".to_string(),
        html_url: String::new(),
        updated_at: "2026-12-15T09:00:00Z".to_string(),
        fetched_at: String::new(),
    };
    db.upsert_ci_state(&rec).unwrap();
    drop(db);

    let db2 = Database::open(&path).unwrap();
    let all = db2.list_ci_state().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].repo, "lauda");
    assert_eq!(all[0].status, "running");

    // Upsert da mesma chave atualiza, não duplica.
    let mut rec2 = rec.clone();
    rec2.status = "ok".to_string();
    rec2.raw_status = "completed".to_string();
    db2.upsert_ci_state(&rec2).unwrap();
    let all2 = db2.list_ci_state().unwrap();
    assert_eq!(all2.len(), 1);
    assert_eq!(all2[0].status, "ok");
}

#[tokio::test]
async fn test_webhook_job_and_run_feed_ci_runs_and_queue_from_db() {
    let dir = tempdir().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("gossnab.db")).unwrap());
    let app = gossnab::app_router_with_state(state_with_db(&db));

    // workflow_job em execução -> ci/runs mostra running e a fila tem 1 ativo
    post_webhook(
        &app,
        r#"{
            "action": "in_progress",
            "repository": {"name": "lauda"},
            "workflow_job": {
                "id": 101, "run_id": 55, "name": "compile-binaries",
                "status": "in_progress", "head_sha": "abc1234def"
            }
        }"#,
    )
    .await;

    let runs: CiRunsResponse = get_json(&app, "/api/v1/ci/runs").await;
    assert_eq!(runs.total, 1);
    assert_eq!(runs.running, 1);
    assert_eq!(runs.runs[0].repo, "lauda");
    assert_eq!(runs.runs[0].status, "running");

    let queue: QueueResponse = get_json(&app, "/api/v1/queue").await;
    assert_eq!(queue.active_jobs_count, 1);
    assert_eq!(queue.queue[0].app, "lauda");

    // workflow_run concluído com falha -> ci/runs mostra falha e a fila esvazia
    post_webhook(
        &app,
        r#"{
            "action": "completed",
            "repository": {"name": "lauda"},
            "workflow_run": {
                "id": 55, "name": "CI", "status": "completed",
                "conclusion": "failure", "head_sha": "abc1234def",
                "html_url": "https://gambi.2lp.in/lumen/lauda/actions/runs/55"
            }
        }"#,
    )
    .await;

    let runs2: CiRunsResponse = get_json(&app, "/api/v1/ci/runs").await;
    let lauda = runs2
        .runs
        .iter()
        .find(|r| r.repo == "lauda")
        .expect("lauda deve constar");
    assert_eq!(lauda.status, "falha");

    let queue2: QueueResponse = get_json(&app, "/api/v1/queue").await;
    assert_eq!(queue2.active_jobs_count, 0);
}

#[tokio::test]
async fn test_ci_state_survives_restart_with_same_db() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("gossnab.db");
    let db = Arc::new(Database::open(&path).unwrap());
    let app = gossnab::app_router_with_state(state_with_db(&db));

    post_webhook(
        &app,
        r#"{
            "action": "queued",
            "repository": {"name": "kombinat"},
            "workflow_job": {
                "id": 202, "run_id": 77, "name": "test-suite",
                "status": "queued", "head_sha": "f4e5d6a789"
            }
        }"#,
    )
    .await;
    drop(app);
    drop(db);

    // "Restart": novo AppState e novo router sobre o mesmo arquivo de banco.
    let db2 = Arc::new(Database::open(&path).unwrap());
    let app2 = gossnab::app_router_with_state(state_with_db(&db2));
    let runs: CiRunsResponse = get_json(&app2, "/api/v1/ci/runs").await;
    assert_eq!(runs.total, 1);
    assert_eq!(runs.queued, 1);
    assert_eq!(runs.runs[0].repo, "kombinat");
}

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::json;
use std::sync::Arc;
use tower::ServiceExt;

use gossnab::forges::{parse_action_runs_json, ForgeActionRun};
use gossnab::models::{AppState, QueueItem, QueueResponse};

#[test]
fn test_parse_forgejo_action_runs_json() {
    let raw = json!({
        "workflow_runs": [
            {
                "id": 2472,
                "title": "Rust Test Lint E2E GOST CI",
                "status": "running",
                "event": "push",
                "head_branch": "main",
                "head_sha": "a1b2c3d4e5f6",
                "html_url": "https://gambi.2lp.in/lumen/lauda/actions/runs/2472",
                "created_at": "2026-11-23T21:58:10Z",
                "updated_at": "2026-11-23T22:30:00Z"
            },
            {
                "id": 2474,
                "title": "CI/CD Pipeline",
                "status": "waiting",
                "event": "push",
                "head_branch": "main",
                "head_sha": "f1e2d3c4b5a6",
                "html_url": "https://gambi.2lp.in/lumen/joaju-markdown/actions/runs/2474",
                "created_at": "2026-11-23T22:00:00Z",
                "updated_at": "2026-11-23T22:00:00Z"
            }
        ]
    });

    let runs: Vec<ForgeActionRun> = parse_action_runs_json(&raw);
    assert_eq!(runs.len(), 2, "deve analisar exatamente 2 runs");

    let r1 = &runs[0];
    assert_eq!(r1.id, 2472);
    assert_eq!(r1.status, "running");
    assert_eq!(r1.event, "push");
    assert_eq!(r1.head_branch, "main");
    assert_eq!(r1.head_sha, "a1b2c3d4e5f6");
    assert_eq!(
        r1.html_url,
        "https://gambi.2lp.in/lumen/lauda/actions/runs/2472"
    );

    let r2 = &runs[1];
    assert_eq!(r2.id, 2474);
    assert_eq!(r2.status, "waiting");
}

#[tokio::test]
async fn test_get_queue_endpoint_returns_active_actions_runs() {
    let state = Arc::new(AppState::default());

    // Injeta manualmente duas runs ativas no estado (simulando a sincronização da forja)
    {
        let mut active = state.active_jobs.write().unwrap();
        active.insert(
            "2472".to_string(),
            QueueItem {
                job_id: "2472".to_string(),
                app: "lauda".to_string(),
                forge: "forgejo".to_string(),
                status: "running".to_string(),
                job: "Rust Test Lint E2E GOST CI".to_string(),
                commit: "a1b2c3d".to_string(),
            },
        );
        active.insert(
            "2474".to_string(),
            QueueItem {
                job_id: "2474".to_string(),
                app: "joaju-markdown".to_string(),
                forge: "forgejo".to_string(),
                status: "waiting".to_string(),
                job: "CI/CD Pipeline".to_string(),
                commit: "f1e2d3c".to_string(),
            },
        );
    }

    let app = gossnab::app_router_with_state(state);

    let req = Request::builder()
        .method("GET")
        .uri("/api/v1/queue")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = res.into_body().collect().await.unwrap().to_bytes();
    let resp: QueueResponse =
        serde_json::from_slice(&body).expect("deve deserializar QueueResponse");

    assert_eq!(resp.active_jobs_count, 2);
    assert_eq!(resp.queue.len(), 2);

    let statuses: Vec<String> = resp.queue.iter().map(|q| q.status.clone()).collect();
    assert!(statuses.contains(&"running".to_string()));
    assert!(statuses.contains(&"waiting".to_string()));
}

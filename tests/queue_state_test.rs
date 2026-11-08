use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn test_queue_real_time_state_aggregation() {
    let state = std::sync::Arc::new(gossnab::models::AppState::default());
    let app = gossnab::app_router_with_state(state.clone());

    // 1. Injeta job em fila via webhook Forgejo
    let job_payload = r#"{
        "action": "in_progress",
        "repository": {
            "name": "lauda"
        },
        "workflow_job": {
            "id": 101,
            "name": "compile-binaries",
            "status": "in_progress",
            "head_sha": "abc1234"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "workflow_job")
        .body(Body::from(job_payload))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    // 2. Consulta GET /api/v1/queue e valida presença do job ativo
    let queue_req = Request::builder()
        .method("GET")
        .uri("/api/v1/queue")
        .body(Body::empty())
        .unwrap();

    let queue_res = app.clone().oneshot(queue_req).await.unwrap();
    assert_eq!(queue_res.status(), StatusCode::OK);

    let bytes = queue_res.into_body().collect().await.unwrap().to_bytes();
    let queue: gossnab::models::QueueResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(queue.active_jobs_count, 1);
    assert_eq!(queue.queue[0].app, "lauda");
    assert_eq!(queue.queue[0].status, "in_progress");

    // 3. Simula conclusão do job
    let completed_payload = r#"{
        "action": "completed",
        "repository": {
            "name": "lauda"
        },
        "workflow_job": {
            "id": 101,
            "name": "compile-binaries",
            "status": "completed",
            "head_sha": "abc1234"
        }
    }"#;

    let req_done = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "workflow_job")
        .body(Body::from(completed_payload))
        .unwrap();

    app.clone().oneshot(req_done).await.unwrap();

    // 4. Valida que o job foi purgado da fila ativa
    let queue_req2 = Request::builder()
        .method("GET")
        .uri("/api/v1/queue")
        .body(Body::empty())
        .unwrap();

    let queue_res2 = app.oneshot(queue_req2).await.unwrap();
    let bytes2 = queue_res2.into_body().collect().await.unwrap().to_bytes();
    let queue2: gossnab::models::QueueResponse = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(queue2.active_jobs_count, 0);
}

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn test_forgejo_webhook_workflow_job_queued() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "queued",
        "repository": {
            "name": "lauda",
            "full_name": "lumen/lauda"
        },
        "workflow_job": {
            "id": 101,
            "name": "test-suite",
            "status": "queued",
            "head_sha": "a1b2c3d4e5f6"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "workflow_job")
        .body(Body::from(payload))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn test_forgejo_webhook_package_created() {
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

#[tokio::test]
async fn test_github_webhook_accepted() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "completed",
        "repository": {
            "name": "kombinat"
        },
        "workflow_run": {
            "id": 202,
            "conclusion": "success",
            "head_sha": "f1e2d3c4"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/github")
        .header("content-type", "application/json")
        .header("x-github-event", "workflow_run")
        .body(Body::from(payload))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn test_forgejo_webhook_package_deduplication() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "published",
        "repository": {
            "name": "banca"
        },
        "package": {
            "name": "banca",
            "version": "1.0.0",
            "package_type": "generic"
        }
    }"#;

    let req1 = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "package")
        .body(Body::from(payload))
        .unwrap();

    let res1 = app.clone().oneshot(req1).await.unwrap();
    assert_eq!(res1.status(), StatusCode::ACCEPTED);

    // Segundo webhook imediato do mesmo pacote/versao deve ser aceito mas deduplicado
    let req2 = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "package")
        .body(Body::from(payload))
        .unwrap();

    let res2 = app.oneshot(req2).await.unwrap();
    assert_eq!(res2.status(), StatusCode::ACCEPTED);
}

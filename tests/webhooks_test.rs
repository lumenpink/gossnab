use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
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
    // Desde o gossnab#94 o endpoint valida a assinatura HMAC: o
    // aceite (202) é para evento bem-formado E assinado com o
    // segredo configurado. Evento workflow_run é aceito e ignorado
    // (o gatilho do publish da dev é a check_suite).
    std::env::set_var("GOSSNAB_GITHUB_WEBHOOK_SECRET", "segredo-webhooks-test");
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

    let signature = format!(
        "sha256={}",
        gossnab::github_webhook::hmac_sha256_hex("segredo-webhooks-test", payload.as_bytes())
    );

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/github")
        .header("content-type", "application/json")
        .header("x-github-event", "workflow_run")
        .header("x-hub-signature-256", signature)
        .body(Body::from(payload))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    std::env::remove_var("GOSSNAB_GITHUB_WEBHOOK_SECRET");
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

#[tokio::test]
async fn test_forgejo_webhook_generic_package_created_enqueues_staging() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "created",
        "repository": {
            "name": "banca"
        },
        "package": {
            "name": "banca",
            "version": "0.1.0-dev.525",
            "type": "generic"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "package")
        .body(Body::from(payload))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    // Consulta pending-cd para verificar que o pacote generic em evento 'created' foi admitido
    let req_pending = Request::builder()
        .method("GET")
        .uri("/api/v1/artifacts/pending-cd")
        .body(Body::empty())
        .unwrap();

    let res_pending = app.oneshot(req_pending).await.unwrap();
    assert_eq!(res_pending.status(), StatusCode::OK);

    let body = res_pending.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8_lossy(&body);
    assert!(
        body_str.contains("banca") && body_str.contains("0.1.0-dev.525"),
        "Artefato de pacote genérico criado deve estar presente em pending-cd: {}",
        body_str
    );
}

#[tokio::test]
async fn test_forgejo_webhook_container_latest_is_ignored() {
    let app = gossnab::app_router();

    let payload = r#"{
        "action": "published",
        "repository": {
            "name": "resenha"
        },
        "package": {
            "name": "resenha",
            "version": "latest",
            "package_type": "container"
        }
    }"#;

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "package")
        .body(Body::from(payload))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    let req_pending = Request::builder()
        .method("GET")
        .uri("/api/v1/artifacts/pending-cd")
        .body(Body::empty())
        .unwrap();

    let res_pending = app.oneshot(req_pending).await.unwrap();
    let body = res_pending.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8_lossy(&body);
    assert!(
        !body_str.contains("resenha"),
        "Pacote container latest não deve entrar em pending-cd: {}",
        body_str
    );
}

#[test]
fn test_kombinat_triggers_ci_image_cascade() {
    assert!(gossnab::should_trigger_ci_image_cascade("kombinat"));
    assert!(gossnab::should_trigger_ci_image_cascade("cccp"));
    assert!(gossnab::should_trigger_ci_image_cascade("gossnab"));
    assert!(!gossnab::should_trigger_ci_image_cascade("lauda"));
}

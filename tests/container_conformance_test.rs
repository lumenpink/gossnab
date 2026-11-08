use axum::http::{Request, StatusCode};
use gossnab::app_router;
use std::fs;
use tower::ServiceExt;

#[test]
fn test_dockerfile_and_compose_manifest_conformance() {
    let dockerfile =
        fs::read_to_string("Dockerfile").expect("Dockerfile deve existir na raiz do repositorio");
    assert!(
        dockerfile.contains("AS builder"),
        "Dockerfile deve ser multi-stage"
    );
    assert!(
        dockerfile.contains("USER 1000:1000"),
        "Dockerfile deve exigir usuario 1000:1000 nao-root"
    );

    let compose = fs::read_to_string("compose.yaml")
        .expect("compose.yaml deve existir na raiz do repositorio");
    assert!(
        compose.contains("user: \"1000:1000\""),
        "compose.yaml deve declarar usuario 1000:1000"
    );
    assert!(
        compose.contains("healthcheck:"),
        "compose.yaml deve configurar healthcheck"
    );
    assert!(
        compose.contains("/healthz"),
        "compose.yaml deve verificar a rota /healthz"
    );
}

#[tokio::test]
async fn test_healthz_endpoint() {
    let app = app_router();
    let req = Request::builder()
        .uri("/healthz")
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

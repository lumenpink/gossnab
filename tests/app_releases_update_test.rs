//! Ticket #86: `GET /api/v1/apps/{slug}/update` e `apps` do catálogo
//! leem as releases reais registradas (SSOT `app_releases`, alimentada
//! por `DeploymentEvent` de sucesso com snapshot do `StagingArtifact`),
//! nunca constantes. Slug sem release → 404 explícito.

use axum::{
    body::to_bytes,
    http::{Request, StatusCode},
};
use gossnab::app_router_with_state;
use gossnab::db::Database;
use gossnab::models::{
    AppState, AppUpdateResponse, CatalogResponse, DeploymentEvent, StagingArtifact,
};
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use uuid::Uuid;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const URL: &str =
    "https://gambi.2lp.in/api/packages/lumen/generic/exemplo/2.7.1/exemplo-2.7.1.tar.gz";

fn artifact(id: Uuid) -> StagingArtifact {
    StagingArtifact {
        id,
        app: "exemplo".to_string(),
        version: "2.7.1".to_string(),
        channel: "stable".to_string(),
        commit_sha: "a1b2c3d4e5f67890abcdef1234567890abcdef12".to_string(),
        file_name: "exemplo-2.7.1.tar.gz".to_string(),
        sha256: SHA.to_string(),
        staging_download_url: URL.to_string(),
    }
}

async fn publish(state: &Arc<AppState>, app_router: axum::Router, status: &str) {
    let id = Uuid::new_v4();
    let art = artifact(id);
    if let Some(ref db) = state.db {
        db.upsert_staging_artifact(&art).unwrap();
    }
    state.staging_artifacts.write().unwrap().push(art);
    let event = DeploymentEvent {
        artifact_id: id,
        app: "exemplo".to_string(),
        version: "2.7.1".to_string(),
        channel: "stable".to_string(),
        status: status.to_string(),
        staging_purged: true,
        nodes_updated: vec!["obizero".to_string()],
    };
    let req = Request::builder()
        .uri("/api/v1/events/deployment")
        .method("POST")
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(
            serde_json::to_string(&event).unwrap(),
        ))
        .unwrap();
    let res = app_router.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

async fn get(app_router: axum::Router, uri: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::builder()
        .uri(uri)
        .method("GET")
        .body(axum::body::Body::empty())
        .unwrap();
    let res = app_router.oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, bytes)
}

#[tokio::test]
async fn test_update_returns_registered_release_with_real_sha_and_url() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());
    publish(&state, app.clone(), "success").await;

    let (status, bytes) = get(app, "/api/v1/apps/exemplo/update?channel=stable").await;
    assert_eq!(status, StatusCode::OK);
    let upd: AppUpdateResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(upd.app, "exemplo");
    assert_eq!(upd.channel, "stable");
    assert_eq!(upd.latest_version, "2.7.1");
    assert_eq!(upd.sha256, SHA);
    assert_eq!(upd.download_url, URL);
    assert!(!upd.published_at.is_empty());
}

#[tokio::test]
async fn test_update_unknown_slug_is_404() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());
    let (status, _) = get(app, "/api/v1/apps/nunca-publicado/update").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_update_wrong_channel_is_404() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());
    publish(&state, app.clone(), "success").await;
    let (status, _) = get(app, "/api/v1/apps/exemplo/update?channel=dev").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_failed_deployment_does_not_publish_release() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());
    publish(&state, app.clone(), "failure").await;
    let (status, _) = get(app, "/api/v1/apps/exemplo/update").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_catalog_apps_derived_from_releases() {
    let state = Arc::new(AppState::default());
    let app = app_router_with_state(state.clone());

    // Sem releases: nenhum app inventado.
    let (status, bytes) = get(app.clone(), "/api/v1/catalog").await;
    assert_eq!(status, StatusCode::OK);
    let cat: CatalogResponse = serde_json::from_slice(&bytes).unwrap();
    assert!(
        cat.apps.is_empty(),
        "apps sem release devem ser vazios: {:?}",
        cat.apps
    );

    publish(&state, app.clone(), "success").await;
    let (status, bytes) = get(app, "/api/v1/catalog").await;
    assert_eq!(status, StatusCode::OK);
    let cat: CatalogResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(cat.apps.len(), 1);
    assert_eq!(cat.apps[0].slug, "exemplo");
    assert_eq!(cat.apps[0].latest_version, "2.7.1");
    assert_eq!(cat.apps[0].download_url, URL);
}

#[tokio::test]
async fn test_releases_persist_in_db_across_state_rebuild() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("gossnab.db");
    let state = Arc::new(AppState {
        db: Some(Arc::new(Database::open(&path).unwrap())),
        ..Default::default()
    });
    let app = app_router_with_state(state.clone());
    publish(&state, app.clone(), "success").await;
    drop(app);
    drop(state);

    // Novo estado só com o mesmo banco: a release continua consultável.
    let state2 = Arc::new(AppState {
        db: Some(Arc::new(Database::open(&path).unwrap())),
        ..Default::default()
    });
    let app2 = app_router_with_state(state2);
    let (status, bytes) = get(app2, "/api/v1/apps/exemplo/update").await;
    assert_eq!(status, StatusCode::OK);
    let upd: AppUpdateResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(upd.latest_version, "2.7.1");
    assert_eq!(upd.sha256, SHA);
}

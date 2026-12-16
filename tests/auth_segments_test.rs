//! Testes de aceite do ticket #83: autenticação de entrada segmentada.
//!
//! A `AuthConfig` de teste é explícita no estado (sem depender de
//! ambiente); todos os segredos são sintéticos.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use gossnab::auth::{hash_service_token, AuthConfig, Scope, ServiceToken};
use gossnab::models::AppState;
use std::sync::Arc;
use tower::ServiceExt;

const PROXY_SECRET: &str = "proxy-segredo-sintetico";
const FORGEJO_SECRET: &str = "forgejo-segredo-sintetico";
const READER_TOKEN: &str = "goss_svc_leitor-segredo-sintetico";
const WRITER_TOKEN: &str = "goss_svc_kombinat-segredo-sintetico";
const ADMIN_TOKEN: &str = "goss_svc_admin-segredo-sintetico";

fn token(name: &str, raw: &str, scopes: Vec<Scope>) -> ServiceToken {
    ServiceToken {
        name: name.to_string(),
        sha256_hex: hash_service_token(raw),
        scopes,
    }
}

fn armed_state() -> Arc<AppState> {
    let auth = AuthConfig {
        armed: true,
        proxy_secret: Some(PROXY_SECRET.to_string()),
        service_tokens: vec![
            token("leitor", READER_TOKEN, vec![Scope::Read]),
            token("kombinat", WRITER_TOKEN, vec![Scope::Write]),
            token("admin", ADMIN_TOKEN, vec![Scope::Admin]),
        ],
        forgejo_webhook_secret: Some(FORGEJO_SECRET.to_string()),
    };
    Arc::new(AppState {
        auth,
        ..Default::default()
    })
}

fn armed_app() -> axum::Router {
    gossnab::app_router_with_state(armed_state())
}

fn req(method: &str, uri: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

fn with_proxy(req: Request<Body>) -> Request<Body> {
    let (mut parts, body) = req.into_parts();
    parts
        .headers
        .insert("x-gossnab-proxy-secret", PROXY_SECRET.parse().unwrap());
    parts
        .headers
        .insert("remote-user", "lumen".parse().unwrap());
    Request::from_parts(parts, body)
}

fn with_bearer(req: Request<Body>, token: &str) -> Request<Body> {
    let (mut parts, body) = req.into_parts();
    parts.headers.insert(
        header::AUTHORIZATION,
        format!("Bearer {}", token).parse().unwrap(),
    );
    Request::from_parts(parts, body)
}

// ---------- Segmento público ----------

#[tokio::test]
async fn healthz_publico_sem_auth() {
    let res = armed_app().oneshot(req("GET", "/healthz")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn app_update_publico_sem_auth() {
    // Segmento público: a requisição sem credencial alcança o handler
    // (nunca 401). Desde o #86, slug sem release registrada responde
    // 404 explícito — nunca uma versão inventada com 200.
    let res = armed_app()
        .oneshot(req("GET", "/api/v1/apps/lauda/update"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn app_update_publico_com_release_sem_auth_200() {
    // Com release registrada (#86), o segmento público devolve 200
    // sem credencial, com os dados reais da release.
    let state = armed_state();
    state
        .app_releases
        .write()
        .unwrap()
        .push(gossnab::models::AppRelease {
            app: "lauda".to_string(),
            version: "2.0.0".to_string(),
            channel: "stable".to_string(),
            sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
            download_url:
                "https://gambi.2lp.in/api/packages/lumen/generic/lauda/2.0.0/lauda.tar.gz"
                    .to_string(),
            published_at: "2026-12-16T00:00:00Z".to_string(),
        });
    let app = gossnab::app_router_with_state(state);
    let res = app
        .oneshot(req("GET", "/api/v1/apps/lauda/update"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

// ---------- Segmento read ----------

#[tokio::test]
async fn leitura_sem_credencial_401() {
    let res = armed_app()
        .oneshot(req("GET", "/api/v1/queue"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn leitura_remote_user_forjado_direto_401() {
    // Remote-User sem o segredo do proxy confiável é spoofing: descarta.
    let (mut parts, body) = req("GET", "/api/v1/queue").into_parts();
    parts
        .headers
        .insert("remote-user", "lumen".parse().unwrap());
    let forged = Request::from_parts(parts, body);
    let res = armed_app().oneshot(forged).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn leitura_remote_user_segredo_de_proxy_errado_401() {
    let (mut parts, body) = req("GET", "/api/v1/queue").into_parts();
    parts
        .headers
        .insert("x-gossnab-proxy-secret", "errado".parse().unwrap());
    parts
        .headers
        .insert("remote-user", "lumen".parse().unwrap());
    let forged = Request::from_parts(parts, body);
    let res = armed_app().oneshot(forged).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn leitura_via_proxy_confiavel_200() {
    let res = armed_app()
        .oneshot(with_proxy(req("GET", "/api/v1/queue")))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn leitura_com_token_read_200() {
    let res = armed_app()
        .oneshot(with_bearer(req("GET", "/api/v1/queue"), READER_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn leitura_com_token_admin_200() {
    // admin implica read.
    let res = armed_app()
        .oneshot(with_bearer(req("GET", "/api/v1/queue"), ADMIN_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn token_sem_prefixo_goss_svc_401() {
    let res = armed_app()
        .oneshot(with_bearer(
            req("GET", "/api/v1/queue"),
            "token-qualquer-sem-prefixo",
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_desconhecido_401() {
    let res = armed_app()
        .oneshot(with_bearer(
            req("GET", "/api/v1/queue"),
            "goss_svc_nao-cadastrado",
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

// ---------- Segmento admin ----------

#[tokio::test]
async fn retry_com_token_read_401() {
    let res = armed_app()
        .oneshot(with_bearer(
            req("POST", "/api/v1/dispatches/disp-x/retry"),
            READER_TOKEN,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn retry_com_token_admin_passa_da_auth() {
    // Dispatch inexistente sem banco: o handler responde 404, o que
    // prova que a autenticação deixou passar (não é 401).
    let res = armed_app()
        .oneshot(with_bearer(
            req("POST", "/api/v1/dispatches/disp-x/retry"),
            ADMIN_TOKEN,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn retry_via_proxy_confiavel_passa_da_auth() {
    let res = armed_app()
        .oneshot(with_proxy(req("POST", "/api/v1/dispatches/disp-x/retry")))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn reconcile_sem_credencial_401() {
    let res = armed_app()
        .oneshot(req("POST", "/api/v1/convergence/reconcile"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

// ---------- Segmento deploy (só token de escrita) ----------

fn deployment_body() -> Body {
    Body::from(
        r#"{"artifact_id":"550e8400-e29b-41d4-a716-446655440000","app":"lauda","version":"1.0.0","channel":"stable","status":"success","staging_purged":true,"nodes_updated":[]}"#,
    )
}

#[tokio::test]
async fn deployment_com_token_write_200() {
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/events/deployment")
        .header("content-type", "application/json")
        .body(deployment_body())
        .unwrap();
    let res = armed_app()
        .oneshot(with_bearer(request, WRITER_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn deployment_com_token_read_401() {
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/events/deployment")
        .header("content-type", "application/json")
        .body(deployment_body())
        .unwrap();
    let res = armed_app()
        .oneshot(with_bearer(request, READER_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn deployment_via_humana_401() {
    // Segmento deploy não tem via humana: só o token do Kombinat.
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/events/deployment")
        .header("content-type", "application/json")
        .body(deployment_body())
        .unwrap();
    let res = armed_app().oneshot(with_proxy(request)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

// ---------- Webhook Forgejo (segredo compartilhado, HMAC) ----------

fn forgejo_payload() -> &'static str {
    r#"{
        "action": "queued",
        "repository": { "name": "lauda", "full_name": "lumen/lauda" },
        "workflow_job": {
            "id": 101,
            "name": "test-suite",
            "status": "queued",
            "head_sha": "a1b2c3d4e5f6"
        }
    }"#
}

fn forgejo_req(signature: Option<String>) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri("/api/v1/webhooks/forgejo")
        .header("content-type", "application/json")
        .header("x-forgejo-event", "workflow_job");
    if let Some(sig) = signature {
        builder = builder.header("x-forgejo-signature", sig);
    }
    builder.body(Body::from(forgejo_payload())).unwrap()
}

#[tokio::test]
async fn webhook_forgejo_sem_segredo_401() {
    let res = armed_app().oneshot(forgejo_req(None)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn webhook_forgejo_segredo_errado_401() {
    let bad =
        gossnab::github_webhook::hmac_sha256_hex("segredo-errado", forgejo_payload().as_bytes());
    let res = armed_app().oneshot(forgejo_req(Some(bad))).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn webhook_forgejo_segredo_certo_202() {
    let good =
        gossnab::github_webhook::hmac_sha256_hex(FORGEJO_SECRET, forgejo_payload().as_bytes());
    let res = armed_app().oneshot(forgejo_req(Some(good))).await.unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
}

// ---------- Fail-closed: rota fora da matriz não é servida ----------

#[tokio::test]
async fn rota_fora_da_matriz_404() {
    let res = armed_app()
        .oneshot(with_bearer(req("GET", "/api/v1/nao-existe"), ADMIN_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

// ---------- Fronteiras de segmento (fase 7) ----------

#[tokio::test]
async fn head_de_rota_get_segue_o_segmento_read() {
    let res = armed_app()
        .oneshot(with_bearer(req("HEAD", "/api/v1/queue"), READER_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = armed_app()
        .oneshot(req("HEAD", "/api/v1/queue"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn catalog_ingest_exige_admin_e_nao_write() {
    let res = armed_app()
        .oneshot(with_bearer(
            req("POST", "/api/v1/catalog/ingest"),
            WRITER_TOKEN,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn hooks_exige_admin_e_nao_read() {
    let res = armed_app()
        .oneshot(with_bearer(
            req("POST", "/api/v1/repos/lumen/app/hooks"),
            READER_TOKEN,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn deployment_com_token_admin_200() {
    // admin implica write.
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/events/deployment")
        .header("content-type", "application/json")
        .body(deployment_body())
        .unwrap();
    let res = armed_app()
        .oneshot(with_bearer(request, ADMIN_TOKEN))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn swagger_e_openapi_sao_segmento_read() {
    let res = armed_app()
        .oneshot(req("GET", "/api/v1/openapi.yaml"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let res = armed_app()
        .oneshot(with_bearer(
            req("GET", "/api/v1/openapi.yaml"),
            READER_TOKEN,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn matriz_cobre_todas_as_rotas_do_router() {
    // Guarda da matriz: cada par (método, rota) conhecido tem segmento.
    for (method, path, _) in gossnab::auth::ROUTE_SEGMENTS {
        let m = if *method == "GET" {
            axum::http::Method::GET
        } else {
            axum::http::Method::POST
        };
        assert!(
            gossnab::auth::segment_for(&m, path).is_some(),
            "rota da matriz sem segmento: {} {}",
            method,
            path
        );
    }
    assert!(gossnab::auth::segment_for(&axum::http::Method::DELETE, "/api/v1/queue").is_none());
    assert!(gossnab::auth::segment_for(&axum::http::Method::GET, "/nada").is_none());
}

// ---------- Contrato de configuração (from_env) ----------

#[test]
fn from_env_desarmado_sem_variaveis() {
    for var in [
        "GOSSNAB_PROXY_SECRET",
        "GOSSNAB_SERVICE_TOKENS",
        "GOSSNAB_FORGEJO_WEBHOOK_SECRET",
        "GOSSNAB_GITHUB_WEBHOOK_SECRET",
    ] {
        std::env::remove_var(var);
    }
    let cfg = AuthConfig::from_env().expect("sem variáveis deve ser Ok desarmado");
    assert!(!cfg.armed);
}

#[test]
fn from_env_parcial_e_erro_fail_fast() {
    std::env::set_var("GOSSNAB_PROXY_SECRET", PROXY_SECRET);
    let err = AuthConfig::from_env().expect_err("config parcial deve falhar");
    assert!(
        err.contains("ERR_AUTH_CONFIG"),
        "erro deve carregar o código ERR_AUTH_CONFIG: {}",
        err
    );
    std::env::remove_var("GOSSNAB_PROXY_SECRET");
}

#[test]
fn parse_service_tokens_formato() {
    let raw = format!(
        "leitor:{}:read;kombinat:{}:write,admin",
        hash_service_token(READER_TOKEN),
        hash_service_token(WRITER_TOKEN)
    );
    let tokens = AuthConfig::parse_service_tokens(&raw).expect("formato válido");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].name, "leitor");
    assert_eq!(tokens[0].scopes, vec![Scope::Read]);
    assert_eq!(tokens[1].scopes, vec![Scope::Write, Scope::Admin]);

    assert!(AuthConfig::parse_service_tokens("sem-formato").is_err());
    assert!(AuthConfig::parse_service_tokens("nome:zzzz:read").is_err());
    assert!(AuthConfig::parse_service_tokens("nome::read").is_err());
}

//! Testes de aceite do ticket #84: token de serviço read-only para a
//! Blau (emissão/gestão reconciliada com a env do #83), auditoria do
//! middleware e comandos `dispatches`/`queue`/`ci` do cliente.
//!
//! Todos os segredos são sintéticos; nenhum valor real é usado.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use clap::Parser;
use gossnab::auth::{AuthConfig, Scope};
use gossnab::models::{
    AppState, CiRunEntry, CiRunsResponse, DispatchRecord, QueueItem, QueueResponse,
};
use std::sync::Arc;
use tower::ServiceExt;

// ---------- Emissão e gestão (src/service_tokens.rs) ----------

#[test]
fn geracao_de_token_tem_prefixo_goss_svc_e_hash_confere() {
    let value = gossnab::service_tokens::generate_service_token().expect("geração deve funcionar");
    assert!(
        value.starts_with("goss_svc_"),
        "prefixo obrigatório: {}",
        value
    );
    assert_eq!(value.len(), "goss_svc_".len() + 64, "32 bytes em hex");

    let entry = gossnab::service_tokens::entry_for("blau", &value, &[Scope::Read]);
    let parsed =
        AuthConfig::parse_service_tokens(&entry).expect("a entrada deve ser válida pro #83");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name, "blau");
    assert_eq!(
        parsed[0].sha256_hex,
        gossnab::auth::hash_service_token(&value)
    );
    assert_eq!(parsed[0].scopes, vec![Scope::Read]);
}

#[test]
fn compose_env_acrescenta_entrada_sem_quebrar_formato() {
    let e1 = gossnab::service_tokens::entry_for("blau", "goss_svc_a", &[Scope::Read]);
    let e2 = gossnab::service_tokens::entry_for("kombinat", "goss_svc_b", &[Scope::Write]);

    let env = gossnab::service_tokens::compose_env(None, &e1);
    assert_eq!(env, e1);

    let env = gossnab::service_tokens::compose_env(Some(&env), &e2);
    let parsed = AuthConfig::parse_service_tokens(&env).expect("env composta deve parsear");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[1].name, "kombinat");

    // Env existente com `;` no fim não gera entrada vazia quebrada.
    let env2 = gossnab::service_tokens::compose_env(Some(&format!("{};", e1)), &e2);
    assert_eq!(AuthConfig::parse_service_tokens(&env2).unwrap().len(), 2);
}

#[test]
fn revogar_remove_so_a_entrada_do_nome() {
    let e1 = gossnab::service_tokens::entry_for("blau", "goss_svc_a", &[Scope::Read]);
    let e2 = gossnab::service_tokens::entry_for("kombinat", "goss_svc_b", &[Scope::Write]);
    let env = gossnab::service_tokens::compose_env(Some(&e1), &e2);

    let nova = gossnab::service_tokens::remove_entry(&env, "blau").expect("revogar existente");
    let parsed = AuthConfig::parse_service_tokens(&nova).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name, "kombinat");

    assert!(gossnab::service_tokens::remove_entry(&env, "ninguem").is_err());
}

// ---------- Aceite ponta a ponta: token emitido autentica no #83 ----------

fn app_com_env(env: &str) -> axum::Router {
    let auth = AuthConfig {
        armed: true,
        proxy_secret: Some("proxy-sintetico".to_string()),
        service_tokens: AuthConfig::parse_service_tokens(env).unwrap(),
        forgejo_webhook_secret: Some("forgejo-sintetico".to_string()),
    };
    let state = Arc::new(AppState {
        auth,
        ..Default::default()
    });
    gossnab::app_router_with_state(state)
}

fn req_com_bearer(method: &str, uri: &str, token: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(t) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {}", t));
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn token_da_blau_le_dispatches_e_queue_mas_nao_faz_retry() {
    let value = gossnab::service_tokens::generate_service_token().unwrap();
    let env = gossnab::service_tokens::entry_for("blau", &value, &[Scope::Read]);
    let app = app_com_env(&env);

    let res = app
        .clone()
        .oneshot(req_com_bearer("GET", "/api/v1/dispatches", Some(&value)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(req_com_bearer("GET", "/api/v1/queue", Some(&value)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(req_com_bearer("GET", "/api/v1/ci/runs", Some(&value)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Escopo read não passa no segmento admin (semântica do #83: 401).
    let res = app
        .clone()
        .oneshot(req_com_bearer(
            "POST",
            "/api/v1/dispatches/disp-x/retry",
            Some(&value),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // Sem token, nada de fallback anônimo.
    let res = app
        .oneshot(req_com_bearer("GET", "/api/v1/dispatches", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_revogado_para_de_autenticar() {
    let value = gossnab::service_tokens::generate_service_token().unwrap();
    let env = gossnab::service_tokens::entry_for("blau", &value, &[Scope::Read]);
    let env_revogada = gossnab::service_tokens::remove_entry(&env, "blau").unwrap();
    let app = app_com_env(&env_revogada);

    let res = app
        .oneshot(req_com_bearer("GET", "/api/v1/dispatches", Some(&value)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

// ---------- Auditoria (src/auth.rs) ----------

#[test]
fn linha_de_auditoria_so_tem_nome_metodo_e_rota() {
    assert_eq!(
        gossnab::auth::audit_line(Some("blau"), "GET", "/api/v1/dispatches"),
        "[AUDITORIA] token=blau GET /api/v1/dispatches"
    );
    assert_eq!(
        gossnab::auth::audit_line(None, "POST", "/api/v1/dispatches/x/retry"),
        "[AUDITORIA] token=rejeitado POST /api/v1/dispatches/x/retry"
    );
}

// ---------- Cliente: formatadores (src/server_reads.rs) ----------

fn dispatch(id: &str, status: &str) -> DispatchRecord {
    DispatchRecord {
        id: id.to_string(),
        app: "lauda".to_string(),
        version: "1.2.3".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: status.to_string(),
        error_message: None,
        log_output: Some("linha de log do kn".to_string()),
        duration_ms: Some(42),
        created_at: "2026-12-16T10:00:00Z".to_string(),
        updated_at: "2026-12-16T10:01:00Z".to_string(),
    }
}

#[test]
fn formatadores_do_cliente_mostram_o_essencial() {
    let lista = gossnab::server_reads::format_dispatch_list(&[dispatch("disp-1", "failed")]);
    assert!(lista.contains("disp-1"), "lista: {}", lista);
    assert!(lista.contains("lauda"), "lista: {}", lista);
    assert!(lista.contains("failed"), "lista: {}", lista);

    let detalhe = gossnab::server_reads::format_dispatch_detail(&dispatch("disp-1", "failed"));
    assert!(
        detalhe.contains("linha de log do kn"),
        "detalhe: {}",
        detalhe
    );

    let fila = gossnab::server_reads::format_queue(&QueueResponse {
        active_jobs_count: 1,
        queue: vec![QueueItem {
            job_id: "job-9".to_string(),
            app: "lauda".to_string(),
            forge: "forgejo".to_string(),
            status: "in_progress".to_string(),
            job: "build".to_string(),
            commit: "a1b2c3d".to_string(),
        }],
    });
    assert!(fila.contains("job-9"), "fila: {}", fila);
    assert!(fila.contains("in_progress"), "fila: {}", fila);

    let ci = gossnab::server_reads::format_ci_runs(&CiRunsResponse {
        total: 1,
        running: 1,
        queued: 0,
        ok: 0,
        failed: 0,
        runs: vec![CiRunEntry {
            id: 7,
            repo: "lumen/lauda".to_string(),
            title: "checks".to_string(),
            status: "running".to_string(),
            commit: "a1b2c3d4".to_string(),
            html_url: "https://gambi.2lp.in/lumen/lauda/actions/runs/7".to_string(),
            updated_at: "2026-12-16T10:00:00Z".to_string(),
            fetched_at: "2026-12-16T10:00:30Z".to_string(),
        }],
        divergences_corrected: 0,
    });
    assert!(ci.contains("lumen/lauda"), "ci: {}", ci);
    assert!(ci.contains("running"), "ci: {}", ci);
}

// ---------- Cliente: HTTP com Bearer (fake local) ----------

fn fake_server(status: u16, body: &str) -> (String, std::thread::JoinHandle<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body = body.to_string();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        use std::io::{Read, Write};
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap();
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        let response = format!(
            "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            status,
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
        request
    });
    (format!("http://{}", addr), handle)
}

#[test]
fn cliente_envia_bearer_e_interpreta_status() {
    let (base, handle) = fake_server(200, "[]");
    let value =
        gossnab::server_reads::get_json(&base, "/api/v1/dispatches", Some("goss_svc_teste"))
            .expect("200 deve decodificar");
    assert!(value.is_array());
    let request = handle.join().unwrap();
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer goss_svc_teste"),
        "requisição capturada: {}",
        request
    );

    let (base, _handle) = fake_server(401, "{}");
    let err = gossnab::server_reads::get_json(&base, "/api/v1/dispatches", Some("goss_svc_teste"))
        .expect_err("401 deve virar erro nomeado");
    assert!(err.contains("401"), "erro: {}", err);
}

// ---------- Parsing dos comandos novos ----------

#[test]
fn cli_do_cliente_aceita_dispatches_queue_e_ci() {
    let cli = gossnab::cli::Cli::try_parse_from([
        "gossnab",
        "dispatches",
        "--app",
        "lauda",
        "--status",
        "failed",
    ])
    .unwrap();
    match cli.command {
        Some(gossnab::cli::Commands::Dispatches(args)) => {
            assert_eq!(args.app.as_deref(), Some("lauda"));
            assert_eq!(args.status.as_deref(), Some("failed"));
            assert!(args.id.is_none());
        }
        other => panic!("comando inesperado: {:?}", other),
    }

    let cli = gossnab::cli::Cli::try_parse_from(["gossnab", "dispatches", "disp-1"]).unwrap();
    match cli.command {
        Some(gossnab::cli::Commands::Dispatches(args)) => {
            assert_eq!(args.id.as_deref(), Some("disp-1"));
        }
        other => panic!("comando inesperado: {:?}", other),
    }

    assert!(gossnab::cli::Cli::try_parse_from(["gossnab", "queue"]).is_ok());
    assert!(gossnab::cli::Cli::try_parse_from(["gossnab", "ci"]).is_ok());
}

#[test]
fn cli_do_daemon_aceita_gestao_de_tokens() {
    assert!(gossnab::server_cli::DaemonCli::try_parse_from([
        "gossnabd",
        "create-service-token",
        "--name",
        "blau",
        "--scope",
        "read",
    ])
    .is_ok());
    assert!(
        gossnab::server_cli::DaemonCli::try_parse_from(["gossnabd", "list-service-tokens",])
            .is_ok()
    );
    assert!(gossnab::server_cli::DaemonCli::try_parse_from([
        "gossnabd",
        "revoke-service-token",
        "--name",
        "blau",
    ])
    .is_ok());
}

//! Testes da notificação explícita de CI pronta (gossnab#111 —
//! contrato em docs/api-and-contracts.md §4.2.1).
//!
//! Aceite coberto: POST assinado válido com manifesto gera exatamente
//! um despacho com o SHA do payload; assinatura inválida ou segredo
//! ausente é recusado; SHA malformado, repo fora do catálogo e
//! manifesto vazio/malformado não geram despacho; notify duplicado
//! não duplica; a recuperação pelo manifesto publicado produz o
//! mesmo despacho único.

use axum::http::StatusCode;
use gossnab::db::Database;
use gossnab::github_webhook::{
    decide_ci_ready_dispatch, handle_ci_ready_webhook, hmac_sha256_hex,
    parse_ci_ready_notification, process_ci_ready_notification, recover_ci_ready_notification,
    CiReadyDecision, IgnoreReason,
};
use gossnab::models::{AppState, RepoEntry};
use std::sync::Arc;
use tempfile::tempdir;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const SECRET: &str = "segredo-de-teste";
const DIGEST: &str =
    "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn crate_manifest() -> serde_json::Value {
    serde_json::json!({
        "repo": "lumenpink/cccp",
        "sha": SHA,
        "artifacts": [
            {"type": "crate", "name": "cccp", "version": "3.2.2",
             "location": "https://gambi.2lp.in/api/packages/lumen/cargo/package/cccp/3.2.2",
             "digest": DIGEST}
        ]
    })
}

fn delivery_manifest() -> serde_json::Value {
    serde_json::json!({
        "repo": "lumenpink/cccp",
        "sha": SHA,
        "artifacts": [
            {"type": "apk", "name": "cccp", "version": "0.4.0",
             "location": "https://artifacts.2lp.in/cccp/cccp-0.4.0.apk",
             "digest": DIGEST},
            {"type": "binary", "name": "cccp", "version": "0.4.0",
             "location": "https://artifacts.2lp.in/cccp/cccp-0.4.0-linux.tar.gz",
             "digest": DIGEST}
        ]
    })
}

fn signed_body(payload: &serde_json::Value) -> (Vec<u8>, String) {
    let body = serde_json::to_vec(payload).expect("json");
    let sig = format!("sha256={}", hmac_sha256_hex(SECRET, &body));
    (body, sig)
}

// ---------- Parse / validação na borda ----------

#[test]
fn parse_valid_manifests() {
    let f = parse_ci_ready_notification(&crate_manifest()).expect("manifesto de crate válido");
    assert_eq!(f.repo_full_name, "lumenpink/cccp");
    assert_eq!(f.owner, "lumenpink");
    assert_eq!(f.repo, "cccp");
    assert_eq!(f.sha, SHA);
    assert_eq!(f.artifacts.len(), 1);
    assert!(f.has_crate());
    assert_eq!(f.delivery_version(), None);

    let f = parse_ci_ready_notification(&delivery_manifest()).expect("manifesto de entrega válido");
    assert!(!f.has_crate());
    assert_eq!(f.delivery_version(), Some("0.4.0"));
}

#[test]
fn parse_rejects_with_named_errors() {
    let mut bad = crate_manifest();
    bad["repo"] = serde_json::json!("sem-barra");
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_REPO_INVALID"
    );

    // Cada condição da validação de repo isolada.
    for repo in ["dono/", "/repo", "dono/repo/extra", "do no/repo", "dono/re po"] {
        let mut bad = crate_manifest();
        bad["repo"] = serde_json::json!(repo);
        assert_eq!(
            parse_ci_ready_notification(&bad).unwrap_err(),
            "ERR_CI_READY_REPO_INVALID",
            "repo {:?}",
            repo
        );
    }

    let mut bad = crate_manifest();
    bad["sha"] = serde_json::json!("0123456");
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_SHA_INVALID"
    );

    let mut bad = crate_manifest();
    bad["artifacts"] = serde_json::json!([]);
    assert_eq!(
        parse_ci_ready_notification(&bad).unwrap_err(),
        "ERR_CI_READY_MANIFEST_EMPTY"
    );

    // Tipo desconhecido.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["type"] = serde_json::json!("iso");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(
        err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"),
        "erro nomeado: {}",
        err
    );

    // Digest fora da forma sha256:<64 hex>.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!("abc123");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Digest com o comprimento certo mas sem ser hexadecimal.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!(format!("sha256:{}", "g".repeat(64)));
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Digest hexadecimal mas curto demais.
    let mut bad = crate_manifest();
    bad["artifacts"][0]["digest"] = serde_json::json!(format!("sha256:{}", "a".repeat(32)));
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Location que não é URL http(s).
    let mut bad = crate_manifest();
    bad["artifacts"][0]["location"] = serde_json::json!("arquivo-local.apk");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);

    // Versões de entrega divergentes na mesma notificação.
    let mut bad = delivery_manifest();
    bad["artifacts"][1]["version"] = serde_json::json!("0.5.0");
    let err = parse_ci_ready_notification(&bad).unwrap_err();
    assert!(err.starts_with("ERR_CI_READY_ARTIFACT_INVALID"), "{}", err);
}

// ---------- Decisão pura ----------

#[test]
fn decide_matrix_ci_ready() {
    let f = parse_ci_ready_notification(&crate_manifest()).unwrap();
    match decide_ci_ready_dispatch(&f, true, false) {
        CiReadyDecision::Dispatch { app, kind, kn_args } => {
            assert_eq!(app, "cccp");
            assert_eq!(kind, "publish-dev");
            assert_eq!(
                kn_args,
                vec![
                    "publish".to_string(),
                    "crate".to_string(),
                    "--repo".to_string(),
                    "lumenpink/cccp".to_string(),
                    "--sha".to_string(),
                    SHA.to_string(),
                ]
            );
        }
        other => panic!("esperava Dispatch, veio {:?}", other),
    }
    assert_eq!(
        decide_ci_ready_dispatch(&f, false, false),
        CiReadyDecision::Ignore(IgnoreReason::UnknownRepo)
    );
    assert_eq!(
        decide_ci_ready_dispatch(&f, true, true),
        CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched)
    );

    let f = parse_ci_ready_notification(&delivery_manifest()).unwrap();
    match decide_ci_ready_dispatch(&f, true, false) {
        CiReadyDecision::Dispatch { app, kind, kn_args } => {
            assert_eq!(app, "cccp");
            assert_eq!(kind, "cd");
            assert_eq!(
                kn_args,
                vec![
                    "delivery".to_string(),
                    "--app".to_string(),
                    "cccp".to_string(),
                    "--channel".to_string(),
                    "dev".to_string(),
                    "--version".to_string(),
                    "0.4.0".to_string(),
                ]
            );
        }
        other => panic!("esperava Dispatch, veio {:?}", other),
    }
}

// ---------- Ponta a ponta com estado ----------

fn state_with_catalog() -> (Arc<AppState>, Arc<Database>, tempfile::TempDir) {
    let dir = tempdir().expect("tempdir");
    let db = Arc::new(Database::open(&dir.path().join("t.db")).expect("db"));
    db.upsert_repos(&[RepoEntry {
        name: "cccp".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/cccp".to_string(),
        aliases: vec!["gambi:lumen/cccp".to_string()],
        description: String::new(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: String::new(),
        is_upstream: true,
        is_mirror: false,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: None,
        server_host: Some("gambi.2lp.in".to_string()),
    }])
    .expect("catálogo");
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    (state, db, dir)
}

fn dispatches_of_kind(db: &Database, kind: &str) -> Vec<gossnab::models::DispatchRecord> {
    db.list_dispatches(None, None, Some(kind), 50)
        .expect("lista dispatches")
}

#[tokio::test]
async fn notify_dispatches_exactly_once() {
    let (state, db, _dir) = state_with_catalog();
    let (body, sig) = signed_body(&crate_manifest());

    let (status, decision, err) =
        handle_ci_ready_webhook(&state, Some(SECRET), Some(&sig), &body);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(err.is_none());
    assert!(
        matches!(decision, Some(CiReadyDecision::Dispatch { .. })),
        "primeira notificação despacha: {:?}",
        decision
    );
    let records = dispatches_of_kind(&db, "publish-dev");
    assert_eq!(records.len(), 1, "exatamente um despacho");
    assert_eq!(records[0].app, "cccp");
    assert_eq!(records[0].version, SHA);

    // Notify duplicado: nenhum segundo despacho.
    let (_s, decision, _e) = handle_ci_ready_webhook(&state, Some(SECRET), Some(&sig), &body);
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched))
    );
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn notify_delivery_manifest_creates_one_cd_dispatch() {
    let (state, db, _dir) = state_with_catalog();
    let (body, sig) = signed_body(&delivery_manifest());

    let (status, decision, _err) =
        handle_ci_ready_webhook(&state, Some(SECRET), Some(&sig), &body);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(matches!(decision, Some(CiReadyDecision::Dispatch { .. })));
    let records = dispatches_of_kind(&db, "cd");
    assert_eq!(records.len(), 1, "exatamente um despacho de CD");
    assert_eq!(records[0].version, SHA, "a chave do registro é o SHA");
    let command = records[0].command.clone().unwrap_or_default();
    assert!(
        command.contains("delivery")
            && command.contains("--app cccp")
            && command.contains("--version 0.4.0"),
        "comando de entrega do contrato: {}",
        command
    );
    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
}

#[tokio::test]
async fn notify_refusals_dispatch_nothing() {
    let (state, db, _dir) = state_with_catalog();
    let (body, _sig) = signed_body(&crate_manifest());

    // Assinatura inválida → 401.
    let (status, _d, _e) =
        handle_ci_ready_webhook(&state, Some(SECRET), Some("sha256=zz"), &body);
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Sem segredo configurado → 503 (fail-closed).
    let (_b, sig) = signed_body(&crate_manifest());
    let (status, _d, _e) = handle_ci_ready_webhook(&state, None, Some(&sig), &body);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // Manifesto malformado → 400 com erro nomeado.
    let mut bad = crate_manifest();
    bad["artifacts"] = serde_json::json!([]);
    let (bbody, bsig) = signed_body(&bad);
    let (status, _d, err) = handle_ci_ready_webhook(&state, Some(SECRET), Some(&bsig), &bbody);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err.as_deref(), Some("ERR_CI_READY_MANIFEST_EMPTY"));

    // Repo fora do catálogo → 202 sem despacho.
    let mut unknown = crate_manifest();
    unknown["repo"] = serde_json::json!("lumenpink/fantasma");
    let (ubody, usig) = signed_body(&unknown);
    let (status, decision, _e) =
        handle_ci_ready_webhook(&state, Some(SECRET), Some(&usig), &ubody);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::UnknownRepo))
    );

    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
    assert!(dispatches_of_kind(&db, "cd").is_empty());
}

// ---------- Recuperação pelo manifesto publicado ----------

#[tokio::test]
async fn recovery_produces_the_same_single_dispatch() {
    let (state, db, _dir) = state_with_catalog();
    let manifest = serde_json::to_string(&crate_manifest()).expect("json");
    let fetch = move |_url: &str| Ok(manifest.clone());

    let decision = recover_ci_ready_notification(
        &state,
        "https://artifacts.2lp.in/cccp/latest.json",
        &fetch,
    )
    .expect("recuperação válida");
    assert!(matches!(decision, CiReadyDecision::Dispatch { .. }));
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);

    // Depois do notify, a recuperação não duplica — e vice-versa.
    let (body, sig) = signed_body(&crate_manifest());
    let (_s, decision, _e) = handle_ci_ready_webhook(&state, Some(SECRET), Some(&sig), &body);
    assert_eq!(
        decision,
        Some(CiReadyDecision::Ignore(IgnoreReason::AlreadyDispatched))
    );
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn recovery_failures_are_named_and_dispatch_nothing() {
    let (state, db, _dir) = state_with_catalog();

    let fetch_err = |_url: &str| Err("sem rede".to_string());
    let err = recover_ci_ready_notification(&state, "https://x/latest.json", &fetch_err)
        .expect_err("falha de busca é erro");
    assert!(
        err.starts_with("ERR_CI_READY_MANIFEST_FETCH"),
        "erro nomeado: {}",
        err
    );

    let fetch_bad = |_url: &str| Ok("{\"repo\": 42}".to_string());
    let err = recover_ci_ready_notification(&state, "https://x/latest.json", &fetch_bad)
        .expect_err("manifesto inválido é erro");
    assert!(
        err.starts_with("ERR_CI_READY_"),
        "a validação é a mesma do notify: {}",
        err
    );

    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());
    assert!(dispatches_of_kind(&db, "cd").is_empty());
}

#[tokio::test]
async fn process_entry_point_matches_handler_decision() {
    let (state, _db, _dir) = state_with_catalog();
    let facts = parse_ci_ready_notification(&crate_manifest()).unwrap();
    let decision = process_ci_ready_notification(&state, &facts);
    assert!(matches!(decision, CiReadyDecision::Dispatch { .. }));
}

// ---------- Handler HTTP da recuperação (superfície fina) ----------

use axum::extract::State;
use axum::Json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};

struct ManifestServer {
    url: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ManifestServer {
    fn start(body: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind manifest server");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_c = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_c.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                            .ok();
                        let mut buf = [0u8; 4096];
                        let _ = stream.read(&mut buf);
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{}/latest.json", port),
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for ManifestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[tokio::test]
async fn recover_handler_validates_and_dispatches() {
    let (state, db, _dir) = state_with_catalog();

    // Sem manifest_url → 400 com o erro nomeado, nenhum despacho.
    let (status, err) = gossnab::post_github_webhook_recover(
        State(state.clone()),
        Json(serde_json::json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err, "ERR_CI_READY_MANIFEST_URL_MISSING");
    assert!(dispatches_of_kind(&db, "publish-dev").is_empty());

    // Com a URL do manifesto publicado → 202 e o despacho único;
    // repetir o disparo não duplica.
    let server = ManifestServer::start(serde_json::to_string(&crate_manifest()).unwrap());
    let payload = serde_json::json!({ "manifest_url": server.url });
    let (status, _e) =
        gossnab::post_github_webhook_recover(State(state.clone()), Json(payload.clone())).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
    let (status, _e) =
        gossnab::post_github_webhook_recover(State(state.clone()), Json(payload)).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(dispatches_of_kind(&db, "publish-dev").len(), 1);
}

#[tokio::test]
async fn catalog_fallback_matches_by_name_or_by_full_name() {
    // Sem banco, o catálogo em memória decide: basta a chave ser o
    // nome do repo OU o nome completo (a mutação || → && neste
    // fallback escapou da primeira rodada da fase 7).
    let entry = RepoEntry {
        name: "cccp".to_string(),
        forge: "gambi".to_string(),
        slug: "lumen/cccp".to_string(),
        aliases: vec![],
        description: String::new(),
        topics: vec![],
        license: "GPL-3.0".to_string(),
        website: String::new(),
        is_upstream: true,
        is_mirror: false,
        open_tickets: None,
        ci_status: vec![],
        canonical_url: None,
        server_host: Some("gambi.2lp.in".to_string()),
    };
    let facts = parse_ci_ready_notification(&crate_manifest()).unwrap();
    for key in ["cccp", "lumenpink/cccp"] {
        let mut state = AppState::default();
        state
            .catalog_repos
            .write()
            .unwrap()
            .insert(key.to_string(), entry.clone());
        let decision = process_ci_ready_notification(&Arc::new(state), &facts);
        assert!(
            matches!(decision, CiReadyDecision::Dispatch { .. }),
            "chave {:?} no catálogo em memória despacha: {:?}",
            key,
            decision
        );
    }
}

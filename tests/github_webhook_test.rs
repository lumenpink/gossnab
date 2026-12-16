//! Testes do webhook do GitHub e do despacho do publish da dev
//! (gossnab#94 — spec-94; contrato com o kombinat#58).
//!
//! Aceite coberto: checks verdes geram exatamente um despacho com o
//! SHA aprovado; vermelhos, SHA divergente, repo desconhecido e
//! webhook duplicado não geram despacho (o duplicado, por
//! idempotência); assinatura inválida é recusada.

use axum::http::StatusCode;
use gossnab::db::Database;
use gossnab::github_webhook::{
    decide_publish_dispatch, handle_github_webhook, hmac_sha256_hex, kn_args_for_publish,
    parse_check_suite_event, process_github_event, verify_github_signature, CheckSuiteFacts,
    IgnoreReason, PublishDecision,
};
use gossnab::models::{AppState, RepoEntry};
use std::sync::Arc;
use tempfile::tempdir;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
const SECRET: &str = "segredo-de-teste";

fn green_payload() -> serde_json::Value {
    serde_json::json!({
        "action": "completed",
        "check_suite": {
            "head_sha": SHA,
            "conclusion": "success",
            "head_commit": { "id": SHA }
        },
        "repository": { "full_name": "lumenpink/cccp", "name": "cccp" }
    })
}

fn facts() -> CheckSuiteFacts {
    parse_check_suite_event(&green_payload()).expect("payload válido vira fatos")
}

// ---------- Assinatura ----------

#[test]
fn hmac_matches_github_documented_vector() {
    // Vetor público da documentação do GitHub para validação de webhook.
    let sig = hmac_sha256_hex("It's a Secret to Everybody", b"Hello, World!");
    assert_eq!(
        sig,
        "757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17"
    );
}

#[test]
fn signature_verification_accepts_and_rejects() {
    let body = b"{\"action\":\"completed\"}";
    let header = format!("sha256={}", hmac_sha256_hex(SECRET, body));
    assert!(verify_github_signature(SECRET, body, Some(&header)));
    // Corpo adulterado depois da assinatura.
    assert!(!verify_github_signature(
        SECRET,
        b"{\"action\":\"completed\",\"x\":1}",
        Some(&header)
    ));
    // Segredo errado.
    assert!(!verify_github_signature("outro", body, Some(&header)));
    // Header ausente ou malformado.
    assert!(!verify_github_signature(SECRET, body, None));
    assert!(!verify_github_signature(SECRET, body, Some("sha256=zz")));
    assert!(!verify_github_signature(SECRET, body, Some("md5=abc")));
}

// ---------- Parse ----------

#[test]
fn parse_extracts_facts_and_detects_divergence() {
    let f = facts();
    assert_eq!(f.repo_full_name, "lumenpink/cccp");
    assert_eq!(f.owner, "lumenpink");
    assert_eq!(f.repo, "cccp");
    assert_eq!(f.sha, SHA);
    assert_eq!(f.conclusion.as_deref(), Some("success"));
    assert_eq!(f.action.as_deref(), Some("completed"));
    assert!(!f.divergent_sha);

    let mut divergent = green_payload();
    divergent["check_suite"]["head_commit"]["id"] =
        serde_json::json!("ffffffffffffffffffffffffffffffffffffffff");
    let f = parse_check_suite_event(&divergent).expect("fatos");
    assert!(f.divergent_sha, "head_commit.id != head_sha é divergência");

    let other = serde_json::json!({ "action": "created", "issue": {} });
    assert!(parse_check_suite_event(&other).is_none());
}

// ---------- Decisão ----------

#[test]
fn decide_dispatch_matrix() {
    let f = facts();
    // Verde + catalogado + novo → Dispatch com os dados do contrato.
    match decide_publish_dispatch(&f, true, false) {
        PublishDecision::Dispatch {
            app,
            repo_full_name,
            sha,
        } => {
            assert_eq!(app, "cccp");
            assert_eq!(repo_full_name, "lumenpink/cccp");
            assert_eq!(sha, SHA);
        }
        other => panic!("esperava Dispatch, veio {:?}", other),
    }
    assert_eq!(
        decide_publish_dispatch(&f, true, true),
        PublishDecision::Ignore(IgnoreReason::AlreadyDispatched)
    );
    assert_eq!(
        decide_publish_dispatch(&f, false, false),
        PublishDecision::Ignore(IgnoreReason::UnknownRepo)
    );

    let mut red = facts();
    red.conclusion = Some("failure".to_string());
    assert_eq!(
        decide_publish_dispatch(&red, true, false),
        PublishDecision::Ignore(IgnoreReason::NotGreen)
    );

    let mut pending = facts();
    pending.action = Some("requested".to_string());
    assert_eq!(
        decide_publish_dispatch(&pending, true, false),
        PublishDecision::Ignore(IgnoreReason::NotCompleted)
    );

    let mut short = facts();
    short.sha = "0123456".to_string();
    assert_eq!(
        decide_publish_dispatch(&short, true, false),
        PublishDecision::Ignore(IgnoreReason::InvalidSha)
    );

    let mut div = facts();
    div.divergent_sha = true;
    assert_eq!(
        decide_publish_dispatch(&div, true, false),
        PublishDecision::Ignore(IgnoreReason::DivergentSha)
    );
}

#[test]
fn kn_args_follow_the_contract() {
    assert_eq!(
        kn_args_for_publish("lumenpink/cccp", SHA),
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

fn publish_dev_dispatches(db: &Database) -> Vec<gossnab::models::DispatchRecord> {
    db.list_dispatches(None, None, Some("publish-dev"), 50)
        .expect("lista dispatches")
}

#[tokio::test]
async fn green_event_dispatches_exactly_once() {
    let (state, db, _dir) = state_with_catalog();
    let f = facts();

    let d1 = process_github_event(&state, &f);
    assert!(
        matches!(d1, PublishDecision::Dispatch { .. }),
        "primeiro evento despacha: {:?}",
        d1
    );
    let records = publish_dev_dispatches(&db);
    assert_eq!(records.len(), 1, "exatamente um despacho");
    assert_eq!(records[0].app, "cccp");
    assert_eq!(records[0].version, SHA);
    assert_eq!(records[0].channel, "dev");
    let command = records[0].command.clone().unwrap_or_default();
    assert!(
        command.contains("publish crate")
            && command.contains("--repo lumenpink/cccp")
            && command.contains(&format!("--sha {}", SHA)),
        "comando do contrato registrado: {}",
        command
    );

    // Webhook duplicado: nenhum segundo despacho.
    let d2 = process_github_event(&state, &f);
    assert_eq!(d2, PublishDecision::Ignore(IgnoreReason::AlreadyDispatched));
    assert_eq!(publish_dev_dispatches(&db).len(), 1);
}

#[tokio::test]
async fn red_and_unknown_events_dispatch_nothing() {
    let (state, db, _dir) = state_with_catalog();

    let mut red = facts();
    red.conclusion = Some("failure".to_string());
    assert_eq!(
        process_github_event(&state, &red),
        PublishDecision::Ignore(IgnoreReason::NotGreen)
    );

    let mut unknown = facts();
    unknown.repo = "fantasma".to_string();
    unknown.repo_full_name = "lumenpink/fantasma".to_string();
    assert_eq!(
        process_github_event(&state, &unknown),
        PublishDecision::Ignore(IgnoreReason::UnknownRepo)
    );

    assert!(publish_dev_dispatches(&db).is_empty());
}

// ---------- Fase 7: mutantes e fronteiras ----------

#[test]
fn decide_rejects_missing_conclusion_and_parse_requires_full_name() {
    let mut no_conclusion = facts();
    no_conclusion.conclusion = None;
    assert_eq!(
        decide_publish_dispatch(&no_conclusion, true, false),
        PublishDecision::Ignore(IgnoreReason::NotGreen)
    );

    let sem_repo = serde_json::json!({
        "action": "completed",
        "check_suite": { "head_sha": SHA, "conclusion": "success" }
    });
    assert!(parse_check_suite_event(&sem_repo).is_none());
}

#[test]
fn reconcile_response_parses_into_the_same_facts() {
    let body = serde_json::json!({
        "total_count": 2,
        "check_suites": [
            { "head_sha": SHA, "status": "completed", "conclusion": "success",
              "head_commit": { "id": SHA } },
            { "head_sha": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              "status": "in_progress", "conclusion": null }
        ]
    });
    let suites = gossnab::github_webhook::parse_check_suites_response("lumenpink", "cccp", &body);
    assert_eq!(suites.len(), 2);
    assert_eq!(suites[0].action.as_deref(), Some("completed"));
    assert_eq!(suites[0].conclusion.as_deref(), Some("success"));
    assert_eq!(suites[0].repo_full_name, "lumenpink/cccp");
    // A suíte em andamento entra na decisão como não-concluída.
    assert_eq!(
        decide_publish_dispatch(&suites[1], true, false),
        PublishDecision::Ignore(IgnoreReason::NotCompleted)
    );
    // E a verde reconciliada decide igual à do webhook.
    assert!(matches!(
        decide_publish_dispatch(&suites[0], true, false),
        PublishDecision::Dispatch { .. }
    ));
}

#[tokio::test]
async fn idempotency_is_exact_per_repo_kind_and_sha() {
    let (state, db, _dir) = state_with_catalog();
    // Um dispatch de outro SHA e um dispatch de outro kind com o
    // mesmo SHA não contam como "já despachado".
    let base = gossnab::models::DispatchRecord {
        id: "disp-pre1".to_string(),
        app: "cccp".to_string(),
        version: "ffffffffffffffffffffffffffffffffffffffff".to_string(),
        channel: "dev".to_string(),
        kind: "publish-dev".to_string(),
        command: None,
        status: "success".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-12-15T00:00:00Z".to_string(),
        updated_at: "2026-12-15T00:00:00Z".to_string(),
    };
    db.insert_dispatch(&base).expect("insere outro sha");
    let mut other_kind = base.clone();
    other_kind.id = "disp-pre2".to_string();
    other_kind.version = SHA.to_string();
    other_kind.kind = "cd".to_string();
    db.insert_dispatch(&other_kind).expect("insere outro kind");

    let d = process_github_event(&state, &facts());
    assert!(
        matches!(d, PublishDecision::Dispatch { .. }),
        "nem outro SHA nem outro kind bloqueiam: {:?}",
        d
    );
    assert_eq!(publish_dev_dispatches(&db).len(), 2);
}

#[tokio::test]
async fn handler_blank_secret_is_also_fail_closed() {
    let (state, _db, _dir) = state_with_catalog();
    let body = serde_json::to_vec(&green_payload()).unwrap();
    let (status, _) = handle_github_webhook(&state, Some("   "), Some("check_suite"), None, &body);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

// ---------- Handler ----------

#[tokio::test]
async fn handler_fail_closed_and_signature_gate() {
    let (state, db, _dir) = state_with_catalog();
    let body = serde_json::to_vec(&green_payload()).unwrap();

    // Sem segredo configurado: 503, nada despachado.
    let (status, _) = handle_github_webhook(&state, None, Some("check_suite"), None, &body);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // Assinatura errada: 401.
    let (status, _) = handle_github_webhook(
        &state,
        Some(SECRET),
        Some("check_suite"),
        Some("sha256=0000"),
        &body,
    );
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(publish_dev_dispatches(&db).is_empty());

    // Assinatura válida sobre JSON inválido: 400.
    let bad_body = b"isto nao e json";
    let sig = format!("sha256={}", hmac_sha256_hex(SECRET, bad_body));
    let (status, _) = handle_github_webhook(
        &state,
        Some(SECRET),
        Some("check_suite"),
        Some(&sig),
        bad_body,
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Evento de outro tipo, assinatura válida: 202 sem decisão/despacho.
    let sig = format!("sha256={}", hmac_sha256_hex(SECRET, &body));
    let (status, decision) =
        handle_github_webhook(&state, Some(SECRET), Some("push"), Some(&sig), &body);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(decision.is_none());
    assert!(publish_dev_dispatches(&db).is_empty());

    // Caminho feliz pelo handler: 202 e um despacho.
    let (status, decision) =
        handle_github_webhook(&state, Some(SECRET), Some("check_suite"), Some(&sig), &body);
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(matches!(decision, Some(PublishDecision::Dispatch { .. })));
    assert_eq!(publish_dev_dispatches(&db).len(), 1);
}

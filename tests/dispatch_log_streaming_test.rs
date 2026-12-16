//! Ticket #87: log do kn com flush parcial, teto de tamanho e truncamento
//! sinalizado. O processo filho usado nos testes é `sh` via a função pública
//! de captura (`capture_process_output`), a mesma usada para o `kn`.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, DispatchRecord};
use std::sync::Arc;
use tempfile::NamedTempFile;
use tower::ServiceExt;

fn make_running_dispatch(db: &Database, id: &str) {
    let record = DispatchRecord {
        id: id.to_string(),
        app: "app-teste".to_string(),
        version: "0.1.0".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        status: "pending".to_string(),
        created_at: "2026-12-16T10:00:00Z".to_string(),
        updated_at: "2026-12-16T10:00:00Z".to_string(),
        ..Default::default()
    };
    db.insert_dispatch(&record).expect("insert dispatch");
    db.update_dispatch_status(id, "running", None)
        .expect("dispatch running");
}

fn sh_cmd(script: &str) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("sh");
    cmd.args(["-c", script]);
    cmd
}

#[test]
fn test_log_capture_trunca_com_marcador_e_total_descartado() {
    let mut cap = gossnab::DispatchLogCapture::new(32);
    cap.push_stdout("0123456789abcdefghijklmnopqrstuvwxyz0123456789");
    assert!(cap.dropped_bytes() > 0, "deve registrar bytes descartados");
    let rendered = cap.render();
    assert!(
        rendered.starts_with(&format!(
            "[log truncado: {} bytes descartados]",
            cap.dropped_bytes()
        )),
        "marcador explícito com o total descartado: {rendered}"
    );
    // Conteúdo (sem o marcador) respeita o teto e mantém o rabo do fluxo.
    let body = rendered.split('\n').nth(1).unwrap_or("");
    assert!(
        body.len() <= 32,
        "corpo acima do teto: {} bytes",
        body.len()
    );
    assert!(
        rendered.ends_with('9'),
        "mantém os últimos bytes: {rendered}"
    );
}

#[test]
fn test_log_capture_sem_corte_nao_tem_marcador() {
    let mut cap = gossnab::DispatchLogCapture::new(1024);
    cap.push_stdout("saida curta");
    cap.push_stderr("aviso");
    assert_eq!(cap.dropped_bytes(), 0);
    let rendered = cap.render();
    assert!(!rendered.contains("log truncado"));
    assert!(rendered.contains("saida curta"));
    assert!(rendered.contains("--- stderr ---"));
    assert!(rendered.contains("aviso"));
    assert_eq!(cap.stdout_text(), "saida curta");
    assert_eq!(cap.stderr_text(), "aviso");
}

#[test]
fn test_dispatch_log_max_bytes_config() {
    std::env::remove_var("GOSSNAB_DISPATCH_LOG_MAX_BYTES");
    assert_eq!(gossnab::dispatch_log_max_bytes(), 65536);
    std::env::set_var("GOSSNAB_DISPATCH_LOG_MAX_BYTES", "1024");
    assert_eq!(gossnab::dispatch_log_max_bytes(), 1024);
    std::env::set_var("GOSSNAB_DISPATCH_LOG_MAX_BYTES", "lixo");
    assert_eq!(gossnab::dispatch_log_max_bytes(), 65536);
    std::env::set_var("GOSSNAB_DISPATCH_LOG_MAX_BYTES", "0");
    assert_eq!(gossnab::dispatch_log_max_bytes(), 65536);
    std::env::remove_var("GOSSNAB_DISPATCH_LOG_MAX_BYTES");
}

#[test]
fn test_log_capture_exatamente_no_teto_nao_corta() {
    let mut cap = gossnab::DispatchLogCapture::new(10);
    cap.push_stdout("0123456789");
    assert_eq!(cap.dropped_bytes(), 0);
    assert_eq!(cap.render(), "0123456789");
}

#[test]
fn test_log_capture_descarte_acumula_entre_trechos() {
    let mut cap = gossnab::DispatchLogCapture::new(10);
    cap.push_stdout("0123456789ABCDE");
    let first = cap.dropped_bytes();
    assert_eq!(first, 5);
    cap.push_stdout("FGHIJKLMNOP");
    assert!(cap.dropped_bytes() > first, "descarte deve acumular");
    assert_eq!(cap.stdout_text().len(), 10);
    assert!(cap.stdout_text().ends_with('P'));
}

#[test]
fn test_log_capture_corte_respeita_fronteira_utf8() {
    // 'é' ocupa 2 bytes: o corte nunca parte um caractere.
    let mut cap = gossnab::DispatchLogCapture::new(5);
    cap.push_stdout("éééé");
    assert!(cap.dropped_bytes() > 0);
    let body = cap.render();
    assert!(
        body.chars().all(|c| c != '\u{fffd}'),
        "sem caractere partido"
    );
    assert!(cap.stdout_text().chars().all(|c| c == 'é'));
    assert!(cap.stdout_text().len() <= 5);
}

#[tokio::test]
async fn test_processo_falho_expõe_codigo_e_stderr() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    make_running_dispatch(&db, "disp-stream-3");
    let outcome = gossnab::capture_process_output(
        &Some(db.clone()),
        "disp-stream-3",
        sh_cmd("echo saida; echo erro-grave >&2; exit 3"),
        1024,
    )
    .await
    .expect("captura do processo");
    assert!(!outcome.success);
    assert_eq!(outcome.code, Some(3));
    assert!(outcome.stderr.contains("erro-grave"));
    assert!(outcome.log.contains("saida"));
    assert!(outcome.log.contains("--- stderr ---"));
    assert!(outcome.log.contains("erro-grave"));
}

#[tokio::test]
async fn test_log_parcial_visivel_na_api_antes_do_fim() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    make_running_dispatch(&db, "disp-stream-1");

    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    let db_task = Some(db.clone());
    let handle = tokio::spawn(async move {
        gossnab::capture_process_output(
            &db_task,
            "disp-stream-1",
            sh_cmd("echo primeira-parte; sleep 3; echo segunda-parte"),
            gossnab::dispatch_log_max_bytes(),
        )
        .await
        .expect("captura do processo")
    });

    // Antes de o processo terminar, a primeira parte já está na API e o
    // dispatch segue `running` (quem grava o resultado final é o chamador).
    let mut partial: Option<DispatchRecord> = None;
    for _ in 0..40 {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/dispatches/disp-stream-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let rec: DispatchRecord = serde_json::from_slice(&bytes).unwrap();
        if rec
            .log_output
            .as_deref()
            .is_some_and(|l| l.contains("primeira-parte"))
        {
            partial = Some(rec);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let partial = partial.expect("log parcial visível na API antes do fim do processo");
    assert_eq!(partial.status, "running");
    assert!(
        !partial
            .log_output
            .as_deref()
            .unwrap_or("")
            .contains("segunda-parte"),
        "segunda parte ainda não existia no flush parcial"
    );

    let outcome = handle.await.unwrap();
    assert!(outcome.success);
    assert!(outcome.log.contains("primeira-parte"));
    assert!(outcome.log.contains("segunda-parte"));
    assert_eq!(outcome.dropped_bytes, 0);
}

#[tokio::test]
async fn test_fluxo_acima_do_teto_trunca_sinaliza_e_redige_segredo() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    make_running_dispatch(&db, "disp-stream-2");

    // ~2 KiB de enchimento e, no rabo (que sobrevive ao corte), um segredo
    // sintético que precisa sair redigido pela sanitização por trecho.
    let script = "i=0; while [ $i -lt 60 ]; do echo 'linha de enchimento do kombinaat numero xxxxxxxxxxxxxxxxxxxx'; i=$((i+1)); done; echo 'TOKEN=segredo-sintetico-87'";
    let outcome =
        gossnab::capture_process_output(&Some(db.clone()), "disp-stream-2", sh_cmd(script), 256)
            .await
            .expect("captura do processo");

    assert!(outcome.success);
    assert!(
        outcome.dropped_bytes > 0,
        "saída acima do teto deve descartar bytes"
    );
    assert!(
        outcome.log.starts_with(&format!(
            "[log truncado: {} bytes descartados]",
            outcome.dropped_bytes
        )),
        "marcador com total descartado: {}",
        outcome.log
    );
    assert!(
        !outcome.log.contains("segredo-sintetico-87"),
        "segredo sintético vazou no log"
    );
    assert!(
        outcome.log.contains("[REDACTED]"),
        "segredo deve sair redigido: {}",
        outcome.log
    );
    let body_len = outcome.log.len() - outcome.log.split('\n').next().unwrap().len() - 1;
    assert!(
        body_len <= 256,
        "corpo do log acima do teto: {body_len} bytes"
    );

    // O registro persistido é o mesmo log sinalizado.
    let stored = db
        .get_dispatch_by_id("disp-stream-2")
        .unwrap()
        .expect("dispatch existe");
    assert_eq!(stored.log_output.as_deref(), Some(outcome.log.as_str()));
}

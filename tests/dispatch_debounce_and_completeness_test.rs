//! Ticket #103 — debounce de borda final no webhook de pacote e
//! convergência com prova de completude.
//!
//! Antes da correção, o dedup temporal de 15s do webhook `package`
//! despachava o `kn delivery` no primeiro evento e descartava os
//! seguintes do mesmo pacote (entrega parcial), e a convergência tratava
//! o dispatch `success` resultante como entrega completa, eternizando o
//! parcial (caso real: tatupeba dev.88/9b6c869, 2 de 6 artefatos).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tower::ServiceExt;

use gossnab::db::Database;
use gossnab::forges::ForgePackageItem;
use gossnab::models::{AppState, DispatchRecord};
use gossnab::package_debounce::PackageDebouncer;

// ---------------------------------------------------------------------------
// (a) Debouncer puro: rajada vira um único despacho após o silêncio
// ---------------------------------------------------------------------------

#[test]
fn test_debounce_burst_collapses_into_single_dispatch_after_silence() {
    let window = Duration::from_secs(15);
    let mut debouncer = PackageDebouncer::new(window);
    let t0 = Instant::now();

    // Rajada de 6 uploads do mesmo pacote (um webhook por arquivo),
    // como a CI do tatupeba faz em laço rápido.
    assert!(debouncer.note_event("tatupeba", "0.1.0-dev.88", "generic", "nightly", t0));
    for i in 1..6 {
        let t = t0 + Duration::from_secs(i);
        assert!(
            !debouncer.note_event("tatupeba", "0.1.0-dev.88", "generic", "nightly", t),
            "evento {} da rajada deve renovar a janela, não abrir outra",
            i + 1
        );
    }
    assert_eq!(debouncer.pending_count(), 1);

    // Antes de fechar a janela de silêncio (último evento em t0+5s),
    // nada vence: nem em t0+15s (janela contada do primeiro evento).
    assert!(debouncer.take_due(t0 + Duration::from_secs(15)).is_empty());
    assert!(debouncer.take_due(t0 + Duration::from_secs(19)).is_empty());

    // Fechado o silêncio (t0+5s + 15s), sai exatamente UM despacho
    // pendente, com os 6 eventos agrupados.
    let due = debouncer.take_due(t0 + Duration::from_secs(20));
    assert_eq!(due.len(), 1, "a rajada deve virar um único despacho");
    assert_eq!(due[0].app, "tatupeba");
    assert_eq!(due[0].version, "0.1.0-dev.88");
    assert_eq!(due[0].pkg_type, "generic");
    assert_eq!(due[0].channel, "nightly");
    assert_eq!(due[0].events, 6);

    // E não sai de novo: cada pacote é despachado uma única vez.
    assert!(debouncer.take_due(t0 + Duration::from_secs(60)).is_empty());
    assert_eq!(debouncer.pending_count(), 0);
}

#[test]
fn test_debounce_distinct_packages_and_new_window_after_flush() {
    let window = Duration::from_secs(10);
    let mut debouncer = PackageDebouncer::new(window);
    let t0 = Instant::now();

    debouncer.note_event("banca", "1.0.0", "generic", "stable", t0);
    debouncer.note_event("lauda", "2.0.0", "cargo", "stable", t0);
    // Mesmo app+versão, tipo diferente: chave distinta (app:versão:tipo).
    debouncer.note_event("banca", "1.0.0", "container", "stable", t0);
    assert_eq!(debouncer.pending_count(), 3);

    let due = debouncer.take_due(t0 + Duration::from_secs(10));
    assert_eq!(due.len(), 3);

    // Evento novo depois do flush abre uma janela nova para o pacote.
    let t1 = t0 + Duration::from_secs(30);
    assert!(debouncer.note_event("banca", "1.0.0", "generic", "stable", t1));
    assert!(debouncer.take_due(t1 + Duration::from_secs(9)).is_empty());
    let due = debouncer.take_due(t1 + Duration::from_secs(10));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].events, 1);
}

// ---------------------------------------------------------------------------
// (a) Webhook HTTP: nada despacha no handler; o flush despacha uma vez
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_webhook_package_burst_dispatches_once_only_after_flush() {
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_gossnab_103.db");
    let db = Database::open(&db_path).unwrap();
    let state = Arc::new(AppState {
        db: Some(Arc::new(db)),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(Arc::clone(&state));

    let payload = r#"{
        "action": "created",
        "repository": { "name": "tatupeba" },
        "package": {
            "name": "tatupeba",
            "version": "0.1.0-dev.88",
            "type": "generic"
        }
    }"#;

    // Rajada de 3 webhooks do mesmo pacote (um por arquivo enviado).
    for _ in 0..3 {
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/webhooks/forgejo")
            .header("content-type", "application/json")
            .header("x-forgejo-event", "package")
            .body(Body::from(payload))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::ACCEPTED);
    }

    // Nenhum dispatch nasce no handler e nada entra em pending-cd:
    // o pacote está só aguardando a janela de silêncio fechar.
    let db = state.db.as_ref().unwrap();
    let dispatches = db.list_dispatches(None, None, None, 100).unwrap();
    assert!(
        dispatches.is_empty(),
        "webhook não deve despachar de imediato: {:?}",
        dispatches
    );
    let req_pending = Request::builder()
        .method("GET")
        .uri("/api/v1/artifacts/pending-cd")
        .body(Body::empty())
        .unwrap();
    let res_pending = app.clone().oneshot(req_pending).await.unwrap();
    let body = res_pending.into_body().collect().await.unwrap().to_bytes();
    assert!(
        !String::from_utf8_lossy(&body).contains("tatupeba"),
        "pending-cd deve seguir vazio antes do flush"
    );

    // Flush antes da janela: nada vence, nada despacha.
    let flushed = gossnab::flush_due_package_dispatches_at(&state, Instant::now());
    assert_eq!(flushed, 0);
    assert!(db
        .list_dispatches(None, None, None, 100)
        .unwrap()
        .is_empty());

    // Flush depois da janela de silêncio: exatamente UM dispatch cd,
    // com o artefato de staging registrado uma única vez.
    let flushed = gossnab::flush_due_package_dispatches_at(
        &state,
        Instant::now() + Duration::from_secs(3600),
    );
    assert_eq!(flushed, 1);
    let dispatches = db.list_dispatches(None, None, None, 100).unwrap();
    assert_eq!(
        dispatches.len(),
        1,
        "a rajada deve gerar um único dispatch: {:?}",
        dispatches
    );
    assert_eq!(dispatches[0].app, "tatupeba");
    assert_eq!(dispatches[0].version, "0.1.0-dev.88");
    assert_eq!(dispatches[0].kind, "cd");

    let staging = state.staging_artifacts.read().unwrap();
    assert_eq!(
        staging
            .iter()
            .filter(|a| a.app == "tatupeba" && a.version == "0.1.0-dev.88")
            .count(),
        1,
        "o artefato de staging deve ser registrado uma única vez"
    );
}

#[tokio::test]
async fn test_flush_wrapper_uses_real_clock_and_reports_count() {
    // Fase 7 (mutação): o wrapper sem argumento de instante tem que
    // devolver a contagem real do flush, não uma constante.
    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("test_gossnab_103_wrapper.db");
    let db = Database::open(&db_path).unwrap();
    let state = Arc::new(AppState {
        db: Some(Arc::new(db)),
        ..Default::default()
    });

    // Sem nada pendente, o flush do relógio real devolve 0.
    assert_eq!(gossnab::flush_due_package_dispatches(&state), 0);

    // Com janela zero, o pacote vence de imediato no relógio real.
    {
        let mut debouncer = state.package_debounce.write().unwrap();
        *debouncer = PackageDebouncer::new(Duration::ZERO);
        debouncer.note_event("banca", "1.0.0", "generic", "stable", Instant::now());
    }
    assert_eq!(gossnab::flush_due_package_dispatches(&state), 1);
    let db = state.db.as_ref().unwrap();
    assert_eq!(db.list_dispatches(None, None, None, 10).unwrap().len(), 1);
    // E uma segunda chamada não despacha de novo.
    assert_eq!(gossnab::flush_due_package_dispatches(&state), 0);
}

// ---------------------------------------------------------------------------
// (b) Completude: arquivos entregáveis e prova contra o catálogo
// ---------------------------------------------------------------------------

#[test]
fn test_deliverable_files_follow_kombinat_rule() {
    // Lista real do pacote tatupeba dev.88/9b6c869 na forja: 6 arquivos
    // entregáveis + site.tar.gz, que o Kombinat não entrega à Banca.
    let files: Vec<String> = [
        "tatupeba-0.1.0-dev.88-linux-amd64",
        "tatupeba-0.1.0-dev.88-linux-amd64.tar.gz",
        "tatupeba-0.1.0-dev.88-linux-arm64",
        "tatupeba-0.1.0-dev.88-linux-arm64.tar.gz",
        "tatupeba-0.1.0-dev.88-windows-amd64",
        "tatupeba-0.1.0-dev.88-windows-amd64.zip",
        "site.tar.gz",
        "book.tar.gz",
        "dist.tar.gz",
        "tatupeba.apk",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    let deliverable = gossnab::convergence::deliverable_package_files(&files);
    assert_eq!(deliverable.len(), 6);
    assert!(deliverable
        .iter()
        .all(|f| !f.ends_with(".apk") && !f.ends_with("site.tar.gz")));
}

#[test]
fn test_banca_platform_mapping_mirrors_kombinat() {
    use gossnab::convergence::banca_platform_for_file;
    assert_eq!(
        banca_platform_for_file("app-1.0-linux-amd64"),
        "linux-amd64"
    );
    assert_eq!(
        banca_platform_for_file("app-1.0-linux-amd64.tar.gz"),
        "linux-amd64"
    );
    assert_eq!(
        banca_platform_for_file("app-1.0-linux-arm64"),
        "linux-arm64"
    );
    assert_eq!(
        banca_platform_for_file("app-1.0-linux-aarch64.tar.gz"),
        "linux-arm64"
    );
    assert_eq!(
        banca_platform_for_file("app-1.0-windows-amd64"),
        "windows-amd64"
    );
    assert_eq!(
        banca_platform_for_file("app-1.0-windows-amd64.zip"),
        "windows-amd64"
    );
    assert_eq!(banca_platform_for_file("app-1.0.exe"), "windows-amd64");
}

#[test]
fn test_delivery_completeness_is_platform_coverage() {
    // O catálogo da Banca guarda UMA entrada por (app, versão,
    // plataforma) — upsert do Kombinat: ao entregar o binário puro e
    // o pacote da mesma plataforma, a segunda entrada substitui a
    // primeira. A completude, portanto, é cobertura de plataformas:
    // toda plataforma dos arquivos entregáveis precisa ter entrada.
    let expected: Vec<String> = [
        "tatupeba-0.1.0-dev.88-linux-amd64",
        "tatupeba-0.1.0-dev.88-linux-amd64.tar.gz",
        "tatupeba-0.1.0-dev.88-linux-arm64",
        "tatupeba-0.1.0-dev.88-linux-arm64.tar.gz",
        "tatupeba-0.1.0-dev.88-windows-amd64",
        "tatupeba-0.1.0-dev.88-windows-amd64.zip",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    // Caso real do bug original: só a plataforma linux-amd64 chegou
    // ao catálogo (1 de 3) — entrega parcial, não completa.
    let partial: HashSet<String> = ["linux-amd64"].iter().map(|s| s.to_string()).collect();
    assert!(!gossnab::convergence::is_delivery_complete(
        &expected, &partial
    ));

    // Entrega completa real: o catálogo tem exatamente 3 entradas
    // (os pacotes, um por plataforma) — os binários puros dividem a
    // plataforma com os pacotes e não geram entradas próprias.
    let full: HashSet<String> = ["linux-amd64", "linux-arm64", "windows-amd64"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(gossnab::convergence::is_delivery_complete(&expected, &full));

    // Plataforma faltando no meio também é parcial.
    let missing_one: HashSet<String> = ["linux-amd64", "windows-amd64"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(!gossnab::convergence::is_delivery_complete(
        &expected,
        &missing_one
    ));

    // Sem lista esperada não há prova de completude.
    assert!(!gossnab::convergence::is_delivery_complete(&[], &full));
}

#[test]
fn test_delivered_platforms_for_filters_app_version_and_falls_back() {
    // Fase 7 (mutação): os mutantes do filtro app+versão e do fallback
    // de plataforma em reconcile_forge_packages sobreviviam porque a
    // lógica vivia inline na função com rede; extraída, é testável.
    use gossnab::forges::BancaCatalogEntry;

    let entry = |app: &str, version: &str, file_name: &str, platform: &str| BancaCatalogEntry {
        app: app.to_string(),
        version: version.to_string(),
        file_name: file_name.to_string(),
        platform: platform.to_string(),
    };
    let entries = vec![
        entry(
            "tatupeba",
            "0.1.0-dev.88",
            "t-linux-amd64.tar.gz",
            "linux-amd64",
        ),
        entry(
            "tatupeba",
            "0.1.0-dev.88",
            "t-linux-arm64.tar.gz",
            "linux-arm64",
        ),
        // Sem plataforma declarada: deriva do nome do arquivo.
        entry("tatupeba", "0.1.0-dev.88", "t-windows-amd64.zip", ""),
        // Outro app e outra versão não entram no conjunto.
        entry(
            "banca",
            "0.1.0-dev.88",
            "b-linux-amd64.tar.gz",
            "linux-amd64",
        ),
        entry(
            "tatupeba",
            "0.1.0-dev.87",
            "t-windows-amd64.zip",
            "windows-amd64",
        ),
    ];

    let platforms =
        gossnab::convergence::delivered_platforms_for(&entries, "tatupeba", "0.1.0-dev.88");
    let expected: HashSet<String> = ["linux-amd64", "linux-arm64", "windows-amd64"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(platforms, expected);

    // App sem entradas: conjunto vazio (nada provado).
    assert!(
        gossnab::convergence::delivered_platforms_for(&entries, "lauda", "0.1.0-dev.88").is_empty()
    );
}

// ---------------------------------------------------------------------------
// (b) Elegibilidade: success parcial volta a ser elegível; completo, não
// ---------------------------------------------------------------------------

fn pkg(id: u64, name: &str, version: &str, pkg_type: &str) -> ForgePackageItem {
    ForgePackageItem {
        id,
        name: name.to_string(),
        version: version.to_string(),
        pkg_type: pkg_type.to_string(),
        html_url: "https://gambi.2lp.in/...".to_string(),
        created_at: "2026-12-14T16:09:48-03:00".to_string(),
    }
}

fn dispatch(id: &str, app: &str, version: &str, status: &str) -> DispatchRecord {
    DispatchRecord {
        id: id.to_string(),
        app: app.to_string(),
        version: version.to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: status.to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-12-14T16:10:00Z".to_string(),
        updated_at: "2026-12-14T16:11:00Z".to_string(),
    }
}

#[test]
fn test_filter_with_completeness_redispatches_partial_success() {
    let packages = vec![pkg(1, "tatupeba", "0.1.0-dev.88", "generic")];
    let dispatches = vec![dispatch("d1", "tatupeba", "0.1.0-dev.88", "success")];
    let key = ("tatupeba".to_string(), "0.1.0-dev.88".to_string());

    // Catálogo incompleto: o success não conta como entrega completa
    // e o pacote volta a ser elegível ao re-despacho.
    let mut completeness = HashMap::new();
    completeness.insert(key.clone(), false);
    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile_with_completeness(
        &packages,
        &dispatches,
        &completeness,
    );
    assert_eq!(eligible.len(), 1, "sucesso parcial deve ser re-despachado");
    assert_eq!(eligible[0].name, "tatupeba");

    // Catálogo completo: entrega provada, pacote fora da reconciliação.
    let mut completeness = HashMap::new();
    completeness.insert(key.clone(), true);
    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile_with_completeness(
        &packages,
        &dispatches,
        &completeness,
    );
    assert!(eligible.is_empty(), "entrega completa não re-despacha");

    // Sem verificação (chave ausente): comportamento atual preservado,
    // o success conta e o pacote fica fora.
    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile_with_completeness(
        &packages,
        &dispatches,
        &HashMap::new(),
    );
    assert!(
        eligible.is_empty(),
        "sem verificação de completude, vale o comportamento atual"
    );
}

#[test]
fn test_filter_with_completeness_keeps_failure_cap() {
    let packages = vec![pkg(1, "tatupeba", "0.1.0-dev.88", "generic")];
    let mut dispatches = vec![dispatch("d1", "tatupeba", "0.1.0-dev.88", "success")];
    for i in 0..3 {
        dispatches.push(dispatch(
            &format!("f{}", i),
            "tatupeba",
            "0.1.0-dev.88",
            "failed",
        ));
    }
    let mut completeness = HashMap::new();
    completeness.insert(("tatupeba".to_string(), "0.1.0-dev.88".to_string()), false);

    // Mesmo incompleto, o teto de 3 falhas continua valendo: pacote
    // quebrado não entra em loop infinito de re-despacho por falha.
    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile_with_completeness(
        &packages,
        &dispatches,
        &completeness,
    );
    assert!(
        eligible.is_empty(),
        "teto de 3 falhas deve valer também com completude"
    );
}

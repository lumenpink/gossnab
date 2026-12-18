use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use gossnab::db::Database;
use gossnab::models::{AppState, DispatchRecord};
use http_body_util::BodyExt;
use std::sync::Arc;
use tempfile::NamedTempFile;
use tower::ServiceExt;

#[test]
fn test_sanitize_log_output_redacts_tokens() {
    let raw = "Authorization: Bearer my-secret-jwt-123\nHeader: token deadbeef9876\nGAMBI_2LP_IN_TOKEN=supersecret\nCLOUDFLARE_API_TOKEN=cf_tok_999\nOK: deploy concluido";
    let clean = gossnab::sanitize_log_output(raw);
    assert!(!clean.contains("my-secret-jwt-123"));
    assert!(!clean.contains("deadbeef9876"));
    assert!(!clean.contains("supersecret"));
    assert!(!clean.contains("cf_tok_999"));
    assert!(clean.contains("OK: deploy concluido"));
}

#[tokio::test]
async fn test_cd_dashboard_html_and_dispatches_api() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());

    let cd_rec = DispatchRecord {
        id: "disp-cd-1".to_string(),
        app: "lauda".to_string(),
        version: "1.5.0".to_string(),
        channel: "stable".to_string(),
        kind: "cd".to_string(),
        command: Some("kn delivery --app lauda --version 1.5.0".to_string()),
        status: "success".to_string(),
        error_message: None,
        log_output: Some("★ [KOMBINAT] Deploy concluido em obizero".to_string()),
        duration_ms: Some(1420),
        created_at: "2026-11-21T07:00:00Z".to_string(),
        updated_at: "2026-11-21T07:00:01Z".to_string(),
    };
    let bump_rec = DispatchRecord {
        id: "disp-bump-1".to_string(),
        app: "urupema".to_string(),
        version: "0.2.0".to_string(),
        channel: "stable".to_string(),
        kind: "bump".to_string(),
        command: Some("kn cascade --source urupema --version 0.2.0".to_string()),
        status: "success".to_string(),
        error_message: None,
        log_output: Some("★ Bump propagado para lauda".to_string()),
        duration_ms: Some(830),
        created_at: "2026-11-21T07:05:00Z".to_string(),
        updated_at: "2026-11-21T07:05:01Z".to_string(),
    };
    db.insert_dispatch(&cd_rec).unwrap();
    db.insert_dispatch(&bump_rec).unwrap();

    let state = Arc::new(AppState {
        db: Some(db),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    // 1. GET / deve servir painel HTML embutido
    let res = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&html_bytes);
    assert!(html.contains("Gossnab") && html.contains("Kombinat"));
    assert!(html.contains("Catálogo") && html.contains("/api/v1/catalog"));

    // 2. GET /api/v1/dispatches?kind=bump deve filtrar apenas bumps
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/dispatches?kind=bump")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let list: Vec<DispatchRecord> = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "disp-bump-1");
    assert_eq!(list[0].kind, "bump");

    // 3. GET /api/v1/dispatches/disp-cd-1 deve retornar log completo
    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/dispatches/disp-cd-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let detail: DispatchRecord = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        detail.log_output.as_deref(),
        Some("★ [KOMBINAT] Deploy concluido em obizero")
    );
    assert_eq!(detail.duration_ms, Some(1420));
}

#[test]
fn test_detect_repo_license_variants() {
    let dir = tempfile::tempdir().unwrap();

    // Proprietary LICENSE (Portuguese copyright)
    let prop_dir = dir.path().join("almoneda");
    std::fs::create_dir_all(&prop_dir).unwrap();
    std::fs::write(
        prop_dir.join("LICENSE"),
        "Copyright (c) 2026 Lumen. Todos os direitos reservados.\nCódigo fechado e proprietário.",
    )
    .unwrap();
    assert_eq!(
        gossnab::catalog::detect_repo_license(&prop_dir),
        "Proprietary"
    );

    // Apache-2.0 LICENSE
    let apache_dir = dir.path().join("apache-app");
    std::fs::create_dir_all(&apache_dir).unwrap();
    std::fs::write(
        apache_dir.join("LICENSE"),
        "Apache License\nVersion 2.0, January 2004",
    )
    .unwrap();
    assert_eq!(
        gossnab::catalog::detect_repo_license(&apache_dir),
        "Apache-2.0"
    );

    // Cargo.toml license takes precedence
    let cargo_dir = dir.path().join("rust-app");
    std::fs::create_dir_all(&cargo_dir).unwrap();
    std::fs::write(
        cargo_dir.join("Cargo.toml"),
        "[package]\nname = \"x\"\nlicense = \"Apache-2.0 OR MIT\"\n",
    )
    .unwrap();
    assert_eq!(
        gossnab::catalog::detect_repo_license(&cargo_dir),
        "Apache-2.0 OR MIT"
    );
}

#[tokio::test]
async fn test_forgejo_webhook_ignores_container_sha256_digests() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    let payload = serde_json::json!({
        "action": "created",
        "package": {
            "name": "lacraia",
            "version": "sha256:ad80480086752aaf8ad8069a39310545723b5521e71b9f05aec17e06bc10f2f3"
        }
    });
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    let list = db.list_dispatches(None, None, None, 10).unwrap();
    assert!(
        list.is_empty(),
        "Digest sha256:* de container nao deve gerar dispatch de CD"
    );
}

#[tokio::test]
async fn test_forgejo_webhook_ignores_static_libraries() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state);

    let payload = serde_json::json!({
        "action": "published",
        "repository": { "name": "joaju" },
        "package": {
            "name": "joaju-static",
            "version": "0.2.0-dev.249+20261123.e632233",
            "package_type": "generic"
        }
    });

    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    let list = db.list_dispatches(None, None, None, 10).unwrap();
    assert!(
        list.is_empty(),
        "Pacotes *-static (C-ABI internos) nao devem gerar dispatch de CD"
    );
}

#[tokio::test]
async fn test_forgejo_webhook_routes_tagged_bumps_and_ignores_dev_bumps() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state.clone());

    // 1. Cargo -dev DEVE disparar bump quando publicado (restrição de tag é só para GOST/perfis)
    let dev_cargo = serde_json::json!({
        "action": "published",
        "package": {
            "name": "urupema",
            "version": "0.1.3-dev.10",
            "package_type": "cargo"
        }
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(dev_cargo.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    // 2. Release -dev/prerelease de perfil GOST deve ser IGNORADA
    let dev_gost = serde_json::json!({
        "action": "published",
        "repository": { "name": "gost-profile-kollontai" },
        "release": { "tag_name": "v2.2.0-dev.1", "prerelease": true }
    });
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(dev_gost.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    // 3. Release estável de perfil GOST -> deve enfileirar bump com `kn cascade --kind gost`
    let gost_rel = serde_json::json!({
        "action": "published",
        "repository": { "name": "gost-profile-kollontai" },
        "release": { "tag_name": "v2.2.0", "prerelease": false }
    });
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(gost_rel.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    // Ticket #103: o bump do pacote cargo nasce no debounce (borda
    // final), não no handler; o bump da release segue imediato.
    // Fecha a janela de silêncio para materializar o bump do cargo.
    gossnab::flush_due_package_dispatches_at(
        &state,
        std::time::Instant::now() + std::time::Duration::from_secs(3600),
    );

    let bumps = db.list_dispatches(None, None, Some("bump"), 10).unwrap();
    assert_eq!(bumps.len(), 2);
    assert!(bumps.iter().any(|b| b.app == "urupema"
        && b.command.as_deref()
            == Some("kn cascade --kind cargo --package urupema --version 0.1.3-dev.10")));
    assert!(bumps.iter().any(|b| b.app == "gost-profile-kollontai"
        && b.command.as_deref()
            == Some("kn cascade --kind gost --package gost-profile-kollontai --version v2.2.0")));
}

#[tokio::test]
async fn test_forgejo_webhook_accepts_cargo_package_created() {
    let tmp = NamedTempFile::new().unwrap();
    let db = Arc::new(Database::open(tmp.path()).unwrap());
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    let app = gossnab::app_router_with_state(state.clone());

    let payload = serde_json::json!({
        "action": "created",
        "package": {
            "name": "joaju-table",
            "version": "0.2.0-dev.66",
            "package_type": "cargo"
        }
    });
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/forgejo")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    // Ticket #103: o handler só registra o evento no debounce; o
    // dispatch nasce quando a janela de silêncio fecha (flush).
    assert!(
        db.list_dispatches(None, None, None, 10).unwrap().is_empty(),
        "Webhook de pacote não deve despachar de imediato (debounce)"
    );
    gossnab::flush_due_package_dispatches_at(
        &state,
        std::time::Instant::now() + std::time::Duration::from_secs(3600),
    );
    let list = db.list_dispatches(None, None, None, 10).unwrap();
    assert_eq!(
        list.len(),
        1,
        "Pacote Cargo com acao 'created' deve gerar dispatch de cascade bump no banco após o debounce"
    );
    assert_eq!(list[0].app, "joaju-table");
    assert_eq!(list[0].kind, "bump");
}

#[test]
fn test_normalize_ci_status_labels() {
    assert_eq!(gossnab::normalize_ci_status("success", None), "ok");
    assert_eq!(gossnab::normalize_ci_status("running", None), "running");
    assert_eq!(gossnab::normalize_ci_status("in_progress", None), "running");
    assert_eq!(gossnab::normalize_ci_status("waiting", None), "na fila");
    assert_eq!(gossnab::normalize_ci_status("queued", None), "na fila");
    assert_eq!(gossnab::normalize_ci_status("failure", None), "falha");
    assert_eq!(gossnab::normalize_ci_status("cancelled", None), "falha");
    assert_eq!(
        gossnab::normalize_ci_status("completed", Some("success")),
        "ok"
    );
    assert_eq!(
        gossnab::normalize_ci_status("completed", Some("failure")),
        "falha"
    );
}

#[tokio::test]
async fn test_ci_runs_endpoint_returns_json_and_dashboard_uses_it() {
    let app = gossnab::app_router();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/ci/runs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json.get("runs").is_some());
    assert!(json.get("running").is_some());
    assert!(json.get("queued").is_some());
    assert!(json.get("ok").is_some());
    assert!(json.get("failed").is_some());

    let res_html = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_html.status(), StatusCode::OK);
    let html_bytes = res_html.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&html_bytes);
    assert!(html.contains("/api/v1/ci/runs"));
    assert!(html.contains("na fila"));
}

#[test]
fn test_collect_ci_runs_parallel_aggregates_and_sorts() {
    let repos = vec![
        gossnab::forges::RepoForgeInfo {
            provider: gossnab::forges::ForgeType::Forgejo,
            host: "gambi.2lp.in".to_string(),
            owner: "lumen".to_string(),
            repo: "kombinat".to_string(),
        },
        gossnab::forges::RepoForgeInfo {
            provider: gossnab::forges::ForgeType::Forgejo,
            host: "gambi.2lp.in".to_string(),
            owner: "lumen".to_string(),
            repo: "lauda".to_string(),
        },
        gossnab::forges::RepoForgeInfo {
            provider: gossnab::forges::ForgeType::Forgejo,
            host: "gambi.2lp.in".to_string(),
            owner: "lumen".to_string(),
            repo: "banca".to_string(),
        },
    ];

    let resp = gossnab::collect_ci_runs_parallel(&repos, |info| {
        if info.repo == "kombinat" {
            return Ok(vec![
                gossnab::forges::ForgeActionRun {
                    id: 2534,
                    title: "old failed run".to_string(),
                    status: "failure".to_string(),
                    event: "push".to_string(),
                    head_branch: "main".to_string(),
                    head_sha: "111111111111".to_string(),
                    html_url: "https://gambi.2lp.in/lumen/kombinat/actions/runs/2534".to_string(),
                    created_at: None,
                    updated_at: None,
                },
                gossnab::forges::ForgeActionRun {
                    id: 2535,
                    title: "run kombinat".to_string(),
                    status: "waiting".to_string(),
                    event: "push".to_string(),
                    head_branch: "main".to_string(),
                    head_sha: "abcdef123456".to_string(),
                    html_url: "https://gambi.2lp.in/lumen/kombinat/actions/runs/2535".to_string(),
                    created_at: None,
                    updated_at: None,
                },
            ]);
        }
        let (id, status) = match info.repo.as_str() {
            "lauda" => (2537, "running"),
            _ => (2536, "success"),
        };
        Ok(vec![gossnab::forges::ForgeActionRun {
            id,
            title: format!("run {}", info.repo),
            status: status.to_string(),
            event: "push".to_string(),
            head_branch: "main".to_string(),
            head_sha: "abcdef123456".to_string(),
            html_url: format!(
                "https://gambi.2lp.in/lumen/{}/actions/runs/{}",
                info.repo, id
            ),
            created_at: None,
            updated_at: None,
        }])
    });

    assert_eq!(resp.total, 3);
    assert_eq!(resp.running, 1);
    assert_eq!(resp.queued, 1);
    assert_eq!(resp.ok, 1);
    assert_eq!(resp.failed, 0);
    assert_eq!(resp.runs[0].repo, "lauda");
    assert_eq!(resp.runs[1].repo, "kombinat");
    assert_eq!(resp.runs[2].repo, "banca");
}

#[tokio::test]
async fn test_ci_runs_cache_is_not_repolled_within_ttl() {
    let state = Arc::new(gossnab::models::AppState::default());
    {
        let mut cache = state.ci_runs_cache.write().unwrap();
        *cache = Some((
            std::time::Instant::now() - std::time::Duration::from_secs(20),
            gossnab::models::CiRunsResponse {
                total: 1,
                running: 0,
                queued: 0,
                ok: 1,
                failed: 0,
                runs: vec![gossnab::models::CiRunEntry {
                    id: 1,
                    repo: "lauda".to_string(),
                    status: "ok".to_string(),
                    title: "ci".to_string(),
                    commit: "abc1234".to_string(),
                    html_url: "https://gambi.2lp.in/lumen/lauda/actions/runs/1".to_string(),
                    updated_at: "2026-12-07T00:00:00Z".to_string(),
                    fetched_at: String::new(),
                }],
                divergences_corrected: 0,
            },
        ));
    }

    let app = gossnab::app_router_with_state(Arc::clone(&state));
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/ci/runs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(60)).await;

    let res2 = app
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/v1/ci/runs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body2 = res2.into_body().collect().await.unwrap().to_bytes();
    let resp2: gossnab::models::CiRunsResponse = serde_json::from_slice(&body2).unwrap();
    assert_eq!(
        resp2.total, 1,
        "cache de 20s não deveria disparar repolling completo antes do TTL longo"
    );
}

#[test]
fn test_select_repos_for_ci_refresh_targets_only_active_and_dirty() {
    let state = Arc::new(gossnab::models::AppState::default());

    assert!(gossnab::select_repos_for_ci_refresh(&state).is_empty());

    {
        let mut cache = state.ci_runs_cache.write().unwrap();
        *cache = Some((
            std::time::Instant::now(),
            gossnab::models::CiRunsResponse {
                total: 2,
                running: 1,
                queued: 0,
                ok: 1,
                failed: 0,
                runs: vec![
                    gossnab::models::CiRunEntry {
                        id: 10,
                        repo: "gralha".to_string(),
                        status: "running".to_string(),
                        title: "build".to_string(),
                        commit: "111".to_string(),
                        html_url: "https://gambi.2lp.in/lumen/gralha/actions/runs/10".to_string(),
                        updated_at: "2026-12-07T00:00:00Z".to_string(),
                        fetched_at: String::new(),
                    },
                    gossnab::models::CiRunEntry {
                        id: 9,
                        repo: "lauda".to_string(),
                        status: "ok".to_string(),
                        title: "test".to_string(),
                        commit: "222".to_string(),
                        html_url: "https://gambi.2lp.in/lumen/lauda/actions/runs/9".to_string(),
                        updated_at: "2026-12-07T00:00:00Z".to_string(),
                        fetched_at: String::new(),
                    },
                ],
                divergences_corrected: 0,
            },
        ));
        state
            .ci_runs_dirty_repos
            .write()
            .unwrap()
            .insert("tulipa-infra".to_string());
    }

    let selected: std::collections::HashSet<String> = gossnab::select_repos_for_ci_refresh(&state)
        .into_iter()
        .map(|r| r.repo)
        .collect();
    assert!(selected.contains("gralha"));
    assert!(selected.contains("tulipa-infra"));
    assert!(!selected.contains("lauda"));
    assert!(state.ci_runs_dirty_repos.read().unwrap().is_empty());
}

use gossnab::forges::ForgePackageItem;
use gossnab::models::DispatchRecord;

#[test]
fn test_filter_unprocessed_packages_for_reconciliation() {
    let packages = vec![
        ForgePackageItem {
            id: 1,
            name: "banca".to_string(),
            version: "0.1.0-dev.520".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-23T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 2,
            name: "banca".to_string(),
            version: "0.1.0-dev.524".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-23T12:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 3,
            name: "kaniko-cache".to_string(),
            version: "abc1234".to_string(),
            pkg_type: "container".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-23T12:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 4,
            name: "joaju-markdown".to_string(),
            version: "0.1.0-dev.51".to_string(),
            pkg_type: "cargo".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-23T15:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 5,
            name: "resenha".to_string(),
            version: "latest".to_string(),
            pkg_type: "container".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-24T23:00:00Z".to_string(),
        },
    ];

    // Simula que a versão 0.1.0-dev.520 do banca já foi despachada com sucesso
    let existing_dispatches = vec![DispatchRecord {
        id: "disp-1".to_string(),
        app: "banca".to_string(),
        version: "0.1.0-dev.520".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: "success".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-11-23T00:05:00Z".to_string(),
        updated_at: "2026-11-23T00:06:00Z".to_string(),
    }];

    let pending = gossnab::convergence::filter_eligible_packages_to_reconcile(
        &packages,
        &existing_dispatches,
    );

    // Deve conter banca (0.1.0-dev.524) e joaju-markdown (0.1.0-dev.51)
    // Deve descartar kaniko-cache (interno) e banca 0.1.0-dev.520 (já concluído)
    assert_eq!(
        pending.len(),
        2,
        "deve retornar exatamente 2 pacotes elegíveis"
    );
    assert!(pending
        .iter()
        .any(|p| p.name == "banca" && p.version == "0.1.0-dev.524"));
    assert!(pending
        .iter()
        .any(|p| p.name == "joaju-markdown" && p.version == "0.1.0-dev.51"));
}

#[test]
fn test_select_obsolete_nightly_packages_to_purge() {
    let packages = vec![
        ForgePackageItem {
            id: 10,
            name: "mocambo".to_string(),
            version: "0.3.0-dev.90".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-22T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 11,
            name: "mocambo".to_string(),
            version: "0.3.0-dev.92".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-23T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 12,
            name: "mocambo".to_string(),
            version: "0.3.0-dev.94".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-24T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 13,
            name: "mocambo".to_string(),
            version: "0.3.0".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-21T00:00:00Z".to_string(),
        },
    ];

    let existing_dispatches = vec![DispatchRecord {
        id: "disp-ok".to_string(),
        app: "mocambo".to_string(),
        version: "0.3.0-dev.94".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: "success".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-11-24T01:00:00Z".to_string(),
        updated_at: "2026-11-24T01:05:00Z".to_string(),
    }];

    // Mantém as 2 mais recentes (dev.94 e dev.92) e a estável (0.3.0); seleciona apenas dev.90
    let to_purge = gossnab::convergence::select_obsolete_nightly_packages_to_purge(
        &packages,
        &existing_dispatches,
        2,
    );
    assert_eq!(to_purge.len(), 1);
    assert_eq!(to_purge[0].version, "0.3.0-dev.90");
}

#[test]
fn test_filter_eligible_skips_obsolete_nightlies_and_repeated_failures() {
    let packages = vec![
        ForgePackageItem {
            id: 10,
            name: "lauda".to_string(),
            version: "0.6.0-dev.211".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-25T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 11,
            name: "lauda".to_string(),
            version: "0.6.0-dev.215".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-25T01:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 12,
            name: "lauda".to_string(),
            version: "0.6.0-dev.229".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-26T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 13,
            name: "mocambo".to_string(),
            version: "0.3.0-dev.94".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-11-26T00:00:00Z".to_string(),
        },
    ];

    let mk_fail = |id: &str, app: &str, ver: &str| DispatchRecord {
        id: id.to_string(),
        app: app.to_string(),
        version: ver.to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: "failed".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-11-27T00:00:00Z".to_string(),
        updated_at: "2026-11-27T00:01:00Z".to_string(),
    };

    let existing_dispatches = vec![
        mk_fail("f1", "lauda", "0.6.0-dev.229"),
        mk_fail("f2", "lauda", "0.6.0-dev.229"),
        mk_fail("f3", "lauda", "0.6.0-dev.229"),
        mk_fail("f4", "mocambo", "0.3.0-dev.94"),
    ];

    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile(
        &packages,
        &existing_dispatches,
    );

    assert_eq!(eligible.len(), 1);
    assert_eq!(eligible[0].name, "mocambo");
    assert_eq!(eligible[0].version, "0.3.0-dev.94");
}

#[test]
fn test_reconcile_same_app_new_version_after_three_failures_on_previous_version() {
    let packages = vec![
        ForgePackageItem {
            id: 100,
            name: "lacraia".to_string(),
            version: "0.2.0-dev.390".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-12-23T16:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 101,
            name: "lacraia".to_string(),
            version: "0.2.0-dev.430".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-12-24T13:00:00Z".to_string(),
        },
    ];

    let mk_fail = |id: &str| DispatchRecord {
        id: id.to_string(),
        app: "lacraia".to_string(),
        version: "0.2.0-dev.390".to_string(),
        channel: "nightly".to_string(),
        kind: "cd".to_string(),
        command: None,
        status: "failed".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: "2026-12-23T17:00:00Z".to_string(),
        updated_at: "2026-12-23T17:01:00Z".to_string(),
    };

    let existing_dispatches = vec![mk_fail("f1"), mk_fail("f2"), mk_fail("f3")];

    let eligible = gossnab::convergence::filter_eligible_packages_to_reconcile(
        &packages,
        &existing_dispatches,
    );

    assert_eq!(eligible.len(), 1);
    assert_eq!(eligible[0].name, "lacraia");
    assert_eq!(eligible[0].version, "0.2.0-dev.430");
}

#[test]
fn test_detect_phantom_versions_flags_only_after_build_window() {
    use gossnab::convergence::{detect_phantom_versions, RepoHeadVersion};

    let now = 1_766_580_000;
    let window = 3600;
    let heads = vec![
        // Versão nova na main ainda dentro da janela de build (10 min atrás) -> não alarma
        RepoHeadVersion {
            repo: "lacraia".to_string(),
            version: "0.2.0-dev.430".to_string(),
            commit_unix: now - 600,
        },
        // Versão fantasma há 2 horas sem pacote correspondente -> alarma
        RepoHeadVersion {
            repo: "lauda".to_string(),
            version: "0.6.0-dev.399".to_string(),
            commit_unix: now - 7200,
        },
        // Versão antiga com pacote publicado -> não alarma
        RepoHeadVersion {
            repo: "mocambo".to_string(),
            version: "0.3.0-dev.94".to_string(),
            commit_unix: now - 7200,
        },
    ];
    let packages = vec![
        ForgePackageItem {
            id: 1,
            name: "lauda".to_string(),
            version: "0.6.0-dev.380".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-12-23T00:00:00Z".to_string(),
        },
        ForgePackageItem {
            id: 2,
            name: "mocambo".to_string(),
            version: "0.3.0-dev.94".to_string(),
            pkg_type: "generic".to_string(),
            html_url: "https://gambi.2lp.in/...".to_string(),
            created_at: "2026-12-23T00:00:00Z".to_string(),
        },
    ];

    let findings = detect_phantom_versions(&heads, &packages, now, window);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].app, "lauda");
    assert_eq!(findings[0].version, "0.6.0-dev.399");
    assert_eq!(findings[0].age_secs, 7200);
}

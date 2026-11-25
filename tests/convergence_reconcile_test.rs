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

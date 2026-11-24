use crate::forges::{ForgeClient, ForgePackageItem};
use crate::models::{AppState, DispatchRecord};
use std::sync::Arc;

/// Relatório consolidado da execução de convergência eventual
#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct ConvergenceReport {
    pub packages_scanned: usize,
    pub dispatches_enqueued: usize,
    pub errors: Vec<String>,
}

/// Filtra pacotes que ainda não possuem execução com sucesso no histórico de dispatches
pub fn filter_eligible_packages_to_reconcile<'a>(
    packages: &'a [ForgePackageItem],
    existing_dispatches: &[DispatchRecord],
) -> Vec<&'a ForgePackageItem> {
    packages
        .iter()
        .filter(|pkg| {
            // Ignora artefatos internos de CI, camadas intermediárias ou libs estáticas
            if pkg.name == "kaniko-cache"
                || pkg.name.starts_with("gost-ci-")
                || pkg.name.starts_with("mirror-")
                || pkg.name.ends_with("-static")
                || pkg.version.starts_with("sha256:")
                || (pkg.version.len() == 64 && pkg.version.chars().all(|c| c.is_ascii_hexdigit()))
            {
                return false;
            }

            // Verifica se já existe um dispatch bem-sucedido para esse pacote e versão
            let already_successful = existing_dispatches
                .iter()
                .any(|d| d.app == pkg.name && d.version == pkg.version && d.status == "success");

            !already_successful
        })
        .collect()
}

/// Executa a rotina de reconciliação eventual consultando pacotes da forja
pub fn reconcile_forge_packages(
    state: &Arc<AppState>,
    host: &str,
    owner: &str,
) -> Result<ConvergenceReport, String> {
    let client = ForgeClient::new();
    let packages = client.fetch_packages(host, owner, 100)?;

    let existing_dispatches = if let Some(ref db) = state.db {
        db.list_dispatches(None, None, None, 500)
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let eligible = filter_eligible_packages_to_reconcile(&packages, &existing_dispatches);
    let mut dispatches_enqueued = 0;
    let errors = Vec::new();

    for pkg in eligible {
        let channel = if pkg.version.contains("dev") || pkg.version.contains("nightly") {
            "nightly"
        } else {
            "stable"
        };

        if pkg.pkg_type.eq_ignore_ascii_case("cargo") {
            crate::enqueue_and_spawn_kn(
                state,
                &pkg.name,
                &pkg.version,
                channel,
                "bump",
                vec![
                    "cascade".to_string(),
                    "--kind".to_string(),
                    "cargo".to_string(),
                    "--package".to_string(),
                    pkg.name.clone(),
                    "--version".to_string(),
                    pkg.version.clone(),
                ],
            );
            dispatches_enqueued += 1;
        } else if pkg.pkg_type.eq_ignore_ascii_case("generic") {
            let workspace_task = crate::config::resolve_workspace_root()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let kn_args = crate::catalog::build_kn_dispatch_args(
                &workspace_task,
                &pkg.name,
                &pkg.version,
                channel,
            );
            crate::enqueue_and_spawn_kn(state, &pkg.name, &pkg.version, channel, "cd", kn_args);
            dispatches_enqueued += 1;
        }
    }

    Ok(ConvergenceReport {
        packages_scanned: packages.len(),
        dispatches_enqueued,
        errors,
    })
}

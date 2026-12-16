use crate::forges::{ForgeClient, ForgePackageItem};
use crate::models::{AppState, DispatchRecord};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Relatório consolidado da execução de convergência eventual
#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct ConvergenceReport {
    pub packages_scanned: usize,
    pub dispatches_enqueued: usize,
    pub errors: Vec<String>,
}

/// Retorna `true` para artefatos internos de CI, imagens de container ou versões não entregáveis (`latest`, digests `sha256:`).
pub fn is_ignored_package_artifact(name: &str, pkg_type: &str, version: &str) -> bool {
    pkg_type.eq_ignore_ascii_case("container")
        || version.eq_ignore_ascii_case("latest")
        || version.starts_with("sha256:")
        || (version.len() == 64 && version.chars().all(|c| c.is_ascii_hexdigit()))
        || name == "kaniko-cache"
        || name.starts_with("gost-ci-")
        || name.starts_with("mirror-")
        || name.ends_with("-static")
}

/// Filtra pacotes que ainda não possuem execução com sucesso no histórico de dispatches,
/// ignorando nightlies superadas por builds mais novos e versões com >= 3 falhas.
pub fn filter_eligible_packages_to_reconcile<'a>(
    packages: &'a [ForgePackageItem],
    existing_dispatches: &[DispatchRecord],
) -> Vec<&'a ForgePackageItem> {
    let mut latest_nightly_id: BTreeMap<&str, u64> = BTreeMap::new();
    for pkg in packages {
        if is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version) {
            continue;
        }
        let is_nightly = pkg.version.contains("dev") || pkg.version.contains("nightly");
        if is_nightly {
            let entry = latest_nightly_id.entry(pkg.name.as_str()).or_insert(0);
            if pkg.id > *entry {
                *entry = pkg.id;
            }
        }
    }

    let mut fail_counts: std::collections::HashMap<(&str, &str), usize> =
        std::collections::HashMap::new();
    for d in existing_dispatches {
        if d.status == "failed" {
            *fail_counts
                .entry((d.app.as_str(), d.version.as_str()))
                .or_insert(0) += 1;
        }
    }

    packages
        .iter()
        .filter(|pkg| {
            // Ignora artefatos internos de CI, imagens container, tag latest ou libs estáticas
            if is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version) {
                return false;
            }

            // Verifica se já existe um dispatch bem-sucedido para esse pacote e versão
            let already_successful = existing_dispatches
                .iter()
                .any(|d| d.app == pkg.name && d.version == pkg.version && d.status == "success");
            if already_successful {
                return false;
            }

            // Evita loop infinito em pacotes quebrados/incompletos
            if fail_counts
                .get(&(pkg.name.as_str(), pkg.version.as_str()))
                .copied()
                .unwrap_or(0)
                >= 3
            {
                return false;
            }

            // Ignora nightlies obsoletas quando há outra nightly mais recente do mesmo app
            let is_nightly = pkg.version.contains("dev") || pkg.version.contains("nightly");
            !(is_nightly
                && latest_nightly_id
                    .get(pkg.name.as_str())
                    .is_some_and(|&max_id| pkg.id < max_id))
        })
        .collect()
}

/// Seleciona versões `nightly` obsoletas de pacotes `generic` para purga na forja.
/// Mantém intactas versões estáveis, pacotes `cargo` e as `keep_latest` versões `nightly` mais recentes de cada app,
/// e só seleciona para purga quando o app já possui ao menos 1 dispatch com `status == "success"`.
pub fn select_obsolete_nightly_packages_to_purge<'a>(
    packages: &'a [ForgePackageItem],
    existing_dispatches: &[DispatchRecord],
    keep_latest: usize,
) -> Vec<&'a ForgePackageItem> {
    let apps_with_success: HashSet<&str> = existing_dispatches
        .iter()
        .filter(|d| d.status == "success")
        .map(|d| d.app.as_str())
        .collect();

    let successful_versions: HashSet<(&str, &str)> = existing_dispatches
        .iter()
        .filter(|d| d.status == "success")
        .map(|d| (d.app.as_str(), d.version.as_str()))
        .collect();

    let mut by_app: BTreeMap<&str, Vec<&'a ForgePackageItem>> = BTreeMap::new();
    for pkg in packages {
        if is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version) {
            continue;
        }
        if !pkg.pkg_type.eq_ignore_ascii_case("generic") {
            continue;
        }
        let is_nightly = pkg.version.contains("dev") || pkg.version.contains("nightly");
        if !is_nightly || !apps_with_success.contains(pkg.name.as_str()) {
            continue;
        }
        by_app.entry(pkg.name.as_str()).or_default().push(pkg);
    }

    let mut to_purge = Vec::new();
    for (app_name, mut items) in by_app {
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        for pkg in items.into_iter().skip(keep_latest) {
            if !successful_versions.contains(&(app_name, pkg.version.as_str())) {
                to_purge.push(pkg);
            }
        }
    }

    to_purge
}

/// Executa a rotina de reconciliação eventual consultando pacotes da forja
pub fn reconcile_forge_packages(
    state: &Arc<AppState>,
    host: &str,
    owner: &str,
) -> Result<ConvergenceReport, String> {
    let client = ForgeClient::new();
    // Ticket #85: erro do ciclo de reconciliação é evento notificável.
    let packages = match client.fetch_packages(host, owner, 100) {
        Ok(packages) => packages,
        Err(e) => {
            let now = chrono::Utc::now().timestamp();
            let event = crate::notifications::NotificationEvent::reconcile_cycle_error(&e, now);
            for (kind, result) in state.notifier.notify(&event, now) {
                if let Err(err) = result {
                    eprintln!(
                        "★ [NOTIFICAÇÕES] falha ao notificar via {:?}: {}",
                        kind, err
                    );
                }
            }
            return Err(e);
        }
    };

    let existing_dispatches = if let Some(ref db) = state.db {
        db.list_dispatches(None, None, None, 500)
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    // Ticket #85: pacote que atingiu o teto de 3 falhas (a mesma
    // regra de `filter_eligible_packages_to_reconcile`) gera um único
    // evento de falha repetida por (app, versão) — dedup no notificador.
    {
        let mut fail_counts: std::collections::HashMap<(&str, &str), usize> =
            std::collections::HashMap::new();
        for d in &existing_dispatches {
            if d.status == "failed" {
                *fail_counts
                    .entry((d.app.as_str(), d.version.as_str()))
                    .or_insert(0) += 1;
            }
        }
        let mut notified: HashSet<(&str, &str)> = HashSet::new();
        for pkg in &packages {
            if is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version) {
                continue;
            }
            let failures = fail_counts
                .get(&(pkg.name.as_str(), pkg.version.as_str()))
                .copied()
                .unwrap_or(0);
            if failures < 3 || !notified.insert((pkg.name.as_str(), pkg.version.as_str())) {
                continue;
            }
            let already_successful = existing_dispatches
                .iter()
                .any(|d| d.app == pkg.name && d.version == pkg.version && d.status == "success");
            if already_successful {
                continue;
            }
            let now = chrono::Utc::now().timestamp();
            let event = crate::notifications::NotificationEvent::repeated_failure(
                &pkg.name,
                &pkg.version,
                failures,
                now,
            );
            for (kind, result) in state.notifier.notify(&event, now) {
                if let Err(err) = result {
                    eprintln!(
                        "★ [NOTIFICAÇÕES] falha ao notificar via {:?}: {}",
                        kind, err
                    );
                }
            }
        }
    }

    let eligible = filter_eligible_packages_to_reconcile(&packages, &existing_dispatches);
    let mut dispatches_enqueued = 0;
    let mut errors = Vec::new();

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

    let obsolete = select_obsolete_nightly_packages_to_purge(&packages, &existing_dispatches, 2);
    for pkg in obsolete {
        if let Err(err) = client.delete_package(host, owner, &pkg.pkg_type, &pkg.name, &pkg.version)
        {
            errors.push(err);
        } else {
            eprintln!(
                "★ [CONVERGÊNCIA/GC] Pacote nightly obsoleto removido da forja: {} @ {}",
                pkg.name, pkg.version
            );
        }
    }

    Ok(ConvergenceReport {
        packages_scanned: packages.len(),
        dispatches_enqueued,
        errors,
    })
}

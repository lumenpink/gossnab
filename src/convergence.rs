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

/// Arquivos de um pacote que o Kombinat de fato entrega à Banca
/// (Ticket #103): a mesma regra de `deliver_binaries_from_gambi` —
/// fora `*.apk`, `site.tar.gz`, `book.tar.gz` e `dist.tar.gz`. É esta
/// lista que a prova de completude exige no catálogo da Banca.
pub fn deliverable_package_files(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| {
            !f.ends_with(".apk")
                && f.as_str() != "site.tar.gz"
                && f.as_str() != "book.tar.gz"
                && f.as_str() != "dist.tar.gz"
        })
        .cloned()
        .collect()
}

/// Plataforma da Banca para um arquivo, espelhando a regra do
/// Kombinat em `deliver_binaries_from_gambi` (Ticket #103): nome com
/// `arm64`/`aarch64` é `linux-arm64`; `windows`, `.exe` ou `.zip` é
/// `windows-amd64`; o resto é `linux-amd64`.
pub fn banca_platform_for_file(file_name: &str) -> &'static str {
    if file_name.contains("arm64") || file_name.contains("aarch64") {
        "linux-arm64"
    } else if file_name.contains("windows")
        || file_name.ends_with(".exe")
        || file_name.ends_with(".zip")
    {
        "windows-amd64"
    } else {
        "linux-amd64"
    }
}

/// Plataformas entregues de um pacote segundo o catálogo da Banca
/// (Ticket #103): o conjunto das plataformas das entradas daquele
/// app+versão — a declarada na entrada; quando a entrada não declara,
/// deriva do nome do arquivo pela mesma regra do Kombinat.
pub fn delivered_platforms_for(
    entries: &[crate::forges::BancaCatalogEntry],
    app: &str,
    version: &str,
) -> HashSet<String> {
    entries
        .iter()
        .filter(|e| e.app == app && e.version == version)
        .map(|e| {
            if e.platform.is_empty() {
                banca_platform_for_file(&e.file_name).to_string()
            } else {
                e.platform.clone()
            }
        })
        .collect()
}

/// Prova de completude de uma entrega (Ticket #103): o catálogo da
/// Banca guarda **uma entrada por (app, versão, plataforma)** — o
/// upsert do Kombinat substitui a entrada quando o pacote e o binário
/// puro da mesma plataforma são entregues. A completude, portanto, é
/// cobertura de plataformas: `true` só se a lista esperada é não-vazia
/// e **toda** plataforma dos arquivos esperados consta entre as
/// plataformas entregues. Lista esperada vazia é `false` — sem prova,
/// não há completude.
pub fn is_delivery_complete(
    expected_files: &[String],
    delivered_platforms: &HashSet<String>,
) -> bool {
    !expected_files.is_empty()
        && expected_files
            .iter()
            .all(|f| delivered_platforms.contains(banca_platform_for_file(f)))
}

/// Filtra pacotes que ainda não possuem execução com sucesso no histórico de dispatches,
/// ignorando nightlies superadas por builds mais novos e versões com >= 3 falhas.
pub fn filter_eligible_packages_to_reconcile<'a>(
    packages: &'a [ForgePackageItem],
    existing_dispatches: &[DispatchRecord],
) -> Vec<&'a ForgePackageItem> {
    filter_eligible_packages_to_reconcile_with_completeness(
        packages,
        existing_dispatches,
        &std::collections::HashMap::new(),
    )
}

/// Como [`filter_eligible_packages_to_reconcile`], mas com a prova de
/// completude do Ticket #103: um dispatch `success` só conta como
/// entrega completa para o pacote `(app, versão)` cuja entrada em
/// `completeness` é `Some(true)`. Entrada `Some(false)` (catálogo da
/// Banca sem todos os arquivos do pacote) devolve o pacote à
/// elegibilidade; chave ausente (pacote não verificado) preserva o
/// comportamento anterior, em que o sucesso basta.
pub fn filter_eligible_packages_to_reconcile_with_completeness<'a>(
    packages: &'a [ForgePackageItem],
    existing_dispatches: &[DispatchRecord],
    completeness: &std::collections::HashMap<(String, String), bool>,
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

            // Verifica se já existe um dispatch bem-sucedido para esse pacote e versão.
            // Ticket #103: sucesso provado incompleto no catálogo da
            // Banca não conta como entrega completa.
            let already_successful = existing_dispatches.iter().any(|d| {
                d.app == pkg.name
                    && d.version == pkg.version
                    && d.status == "success"
                    && completeness
                        .get(&(pkg.name.clone(), pkg.version.clone()))
                        .copied()
                        .unwrap_or(true)
            });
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
            crate::notifications::notify_and_log(&state.notifier, &event, now);
            return Err(e);
        }
    };

    let existing_dispatches = if let Some(ref db) = state.db {
        db.list_dispatches(None, None, None, 500)
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    // Ticket #103: prova de completude. Para cada pacote `generic` que
    // já tenha dispatch `success`, confere se o catálogo da Banca
    // cobre todas as plataformas dos arquivos entregáveis do pacote
    // (lista da forja; o catálogo guarda uma entrada por plataforma).
    // Sem a
    // prova, sucesso parcial eternizava a entrega incompleta. Erro de
    // rede numa verificação deixa o pacote fora do mapa (sem
    // re-despacho por chute) e é registrado nos erros do relatório; o
    // catálogo é buscado no máximo uma vez por ciclo.
    let catalog_url = std::env::var("GOSSNAB_BANCA_CATALOG_URL")
        .unwrap_or_else(|_| "https://bucket.2lp.in/downloads/catalog.json".to_string());
    let mut completeness: std::collections::HashMap<(String, String), bool> =
        std::collections::HashMap::new();
    let mut completeness_errors: Vec<String> = Vec::new();
    {
        let mut catalog_result: Option<Result<Vec<crate::forges::BancaCatalogEntry>, String>> =
            None;
        for pkg in &packages {
            if is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version)
                || !pkg.pkg_type.eq_ignore_ascii_case("generic")
            {
                continue;
            }
            let has_success = existing_dispatches
                .iter()
                .any(|d| d.app == pkg.name && d.version == pkg.version && d.status == "success");
            if !has_success {
                continue;
            }
            let key = (pkg.name.clone(), pkg.version.clone());
            if completeness.contains_key(&key) {
                continue;
            }
            if catalog_result.is_none() {
                catalog_result = Some(client.fetch_banca_catalog(&catalog_url));
            }
            let entries = match catalog_result.as_ref().unwrap() {
                Ok(entries) => entries,
                Err(e) => {
                    if !completeness_errors.contains(e) {
                        completeness_errors.push(e.clone());
                    }
                    continue;
                }
            };
            match client.fetch_package_files(host, owner, &pkg.pkg_type, &pkg.name, &pkg.version) {
                Ok(files) => {
                    let expected = deliverable_package_files(&files);
                    // O catálogo guarda uma entrada por plataforma:
                    // a prova é a cobertura das plataformas esperadas.
                    let delivered_platforms =
                        delivered_platforms_for(entries, &pkg.name, &pkg.version);
                    let complete = is_delivery_complete(&expected, &delivered_platforms);
                    if !complete {
                        eprintln!(
                            "★ [CONVERGÊNCIA] entrega parcial detectada: {} @ {} — dispatch success não conta como completo (plataformas no catálogo: {:?}), pacote elegível a re-despacho",
                            pkg.name,
                            pkg.version,
                            delivered_platforms
                        );
                    }
                    completeness.insert(key, complete);
                }
                Err(e) => completeness_errors.push(e),
            }
        }
    }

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
            // Ticket #103: sucesso provado incompleto não abafa o
            // aviso de falha repetida.
            let already_successful = existing_dispatches
                .iter()
                .any(|d| d.app == pkg.name && d.version == pkg.version && d.status == "success")
                && completeness
                    .get(&(pkg.name.clone(), pkg.version.clone()))
                    .copied()
                    .unwrap_or(true);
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
            crate::notifications::notify_and_log(&state.notifier, &event, now);
        }
    }

    let eligible = filter_eligible_packages_to_reconcile_with_completeness(
        &packages,
        &existing_dispatches,
        &completeness,
    );
    let mut dispatches_enqueued = 0;
    let mut errors = Vec::new();
    errors.extend(completeness_errors);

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

    // Ticket #135: guarda contra versão fantasma (VERSION na main sem
    // pacote publicado após a janela de build). Falha alto em log,
    // notificação de prioridade alta e lista de erros do ciclo.
    let build_window_secs: i64 = std::env::var("GOSSNAB_PHANTOM_VERSION_WINDOW_SECS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(DEFAULT_PHANTOM_BUILD_WINDOW_SECS);
    let app_repos = collect_app_repos_for_phantom_check(state, owner, &packages);
    let mut repo_heads = Vec::new();
    for repo in app_repos {
        match client.fetch_repo_main_version(host, owner, &repo) {
            Ok(Some((version, commit_unix))) => {
                repo_heads.push(RepoHeadVersion {
                    repo,
                    version,
                    commit_unix,
                });
            }
            Ok(None) => {}
            Err(err) => errors.push(err),
        }
    }
    let now_unix = chrono::Utc::now().timestamp();
    for finding in detect_phantom_versions(&repo_heads, &packages, now_unix, build_window_secs) {
        let msg = format!(
            "VERSÃO FANTASMA: {} @ {} está na main há {} min sem pacote publicado na forja",
            finding.app,
            finding.version,
            finding.age_secs / 60
        );
        eprintln!("❌ [CONVERGÊNCIA/GUARDA] {}", msg);
        let event = crate::notifications::NotificationEvent::phantom_version(
            &finding.app,
            &finding.version,
            finding.age_secs,
            now_unix,
        );
        crate::notifications::notify_and_log(&state.notifier, &event, now_unix);
        errors.push(msg);
    }

    Ok(ConvergenceReport {
        packages_scanned: packages.len(),
        dispatches_enqueued,
        errors,
    })
}

pub const DEFAULT_PHANTOM_BUILD_WINDOW_SECS: i64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoHeadVersion {
    pub repo: String,
    pub version: String,
    pub commit_unix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhantomVersionFinding {
    pub app: String,
    pub version: String,
    pub age_secs: i64,
}

/// Compara `VERSION` da `main` dos repos de app contra os pacotes
/// publicados na forja. Versão na `main` sem pacote correspondente
/// após `build_window_secs` é reportada como versão fantasma.
pub fn detect_phantom_versions(
    heads: &[RepoHeadVersion],
    packages: &[ForgePackageItem],
    now_unix: i64,
    build_window_secs: i64,
) -> Vec<PhantomVersionFinding> {
    let mut findings = Vec::new();
    for head in heads {
        let ver = head.version.trim();
        if ver.is_empty() {
            continue;
        }
        let age_secs = now_unix.saturating_sub(head.commit_unix);
        if age_secs < build_window_secs {
            continue;
        }
        let published = packages
            .iter()
            .any(|p| p.name == head.repo && p.version == ver);
        if !published {
            findings.push(PhantomVersionFinding {
                app: head.repo.clone(),
                version: ver.to_string(),
                age_secs,
            });
        }
    }
    findings
}

fn collect_app_repos_for_phantom_check(
    state: &Arc<AppState>,
    owner: &str,
    packages: &[ForgePackageItem],
) -> Vec<String> {
    let mut names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let prefix = format!("{}/", owner);
    if let Some(ref db) = state.db {
        if let Ok(repos) = db.get_all_repos() {
            for r in repos {
                if !r.is_upstream && (r.slug.starts_with(&prefix) || !r.slug.contains('/')) {
                    names.insert(r.name);
                }
            }
        }
    }
    if names.is_empty() {
        let catalog = state.catalog_repos.read().unwrap();
        for r in catalog.values() {
            if !r.is_upstream && (r.slug.starts_with(&prefix) || !r.slug.contains('/')) {
                names.insert(r.name.clone());
            }
        }
    }
    for pkg in packages {
        if pkg.pkg_type.eq_ignore_ascii_case("generic")
            && !is_ignored_package_artifact(&pkg.name, &pkg.pkg_type, &pkg.version)
        {
            names.insert(pkg.name.clone());
        }
    }
    names.into_iter().collect()
}

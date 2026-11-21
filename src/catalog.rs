//! Gossnab Ecosystem Catalog & Multi-Repository Batch Operations
//! Manages `catalog.json`, workspace repository discovery, and fleet-wide batch execution.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogEntry {
    pub slug: String,
    pub name: String,
    pub path: Option<String>,
    pub remote_url: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub has_delivery: bool,
    #[serde(default)]
    pub delivery_targets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogFile {
    pub version: u32,
    pub updated_at: String,
    pub repositories: Vec<CatalogEntry>,
}

impl Default for CatalogFile {
    fn default() -> Self {
        Self {
            version: 1,
            updated_at: chrono::Utc::now().to_rfc3339(),
            repositories: Vec::new(),
        }
    }
}

pub fn default_catalog_path() -> PathBuf {
    if let Ok(c) = std::env::var("GOSSNAB_CATALOG_PATH") {
        return PathBuf::from(c);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config/gossnab/catalog.json");
    }
    PathBuf::from("catalog.json")
}

pub fn load_catalog(path: Option<&Path>) -> Result<CatalogFile, String> {
    let p = path
        .map(|x| x.to_path_buf())
        .unwrap_or_else(default_catalog_path);
    if !p.exists() {
        return Ok(CatalogFile::default());
    }
    let data = fs::read_to_string(&p)
        .map_err(|e| format!("Falha ao ler catálogo em '{}': {}", p.display(), e))?;
    serde_json::from_str(&data).map_err(|e| format!("Falha ao decodificar JSON do catálogo: {}", e))
}

pub fn save_catalog(catalog: &CatalogFile, path: Option<&Path>) -> Result<(), String> {
    let p = path
        .map(|x| x.to_path_buf())
        .unwrap_or_else(default_catalog_path);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(catalog)
        .map_err(|e| format!("Falha ao serializar catálogo: {}", e))?;
    fs::write(&p, json).map_err(|e| format!("Falha ao salvar catálogo em '{}': {}", p.display(), e))
}

pub fn scan_workspace(dir: &Path) -> Result<Vec<CatalogEntry>, String> {
    if !dir.is_dir() {
        return Err(format!("Diretório não encontrado: '{}'", dir.display()));
    }

    let mut entries = Vec::new();
    let read_dir = fs::read_dir(dir).map_err(|e| e.to_string())?;

    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let git_dir = path.join(".git");
        if !git_dir.exists() {
            continue;
        }

        let slug = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();

        if slug.is_empty() {
            continue;
        }

        let remote_url = Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(&path)
            .output()
            .ok()
            .and_then(|out| {
                if out.status.success() {
                    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
                } else {
                    None
                }
            });

        let mut desc = None;
        if let Ok(cargo_str) = fs::read_to_string(path.join("Cargo.toml")) {
            for line in cargo_str.lines() {
                if let Some(rest) = line.trim().strip_prefix("description = ") {
                    desc = Some(rest.trim_matches('"').to_string());
                    break;
                }
            }
        }

        let delivery_path_gost = path.join(".gost/delivery.toml");
        let delivery_path_root = path.join("delivery.toml");
        let (has_delivery, delivery_targets) = if delivery_path_gost.exists() {
            let targets = extract_delivery_targets(&delivery_path_gost);
            (true, targets)
        } else if delivery_path_root.exists() {
            let targets = extract_delivery_targets(&delivery_path_root);
            (true, targets)
        } else {
            (false, Vec::new())
        };

        entries.push(CatalogEntry {
            slug: slug.clone(),
            name: slug,
            path: Some(path.to_string_lossy().to_string()),
            remote_url,
            aliases: Vec::new(),
            description: desc,
            has_delivery,
            delivery_targets,
        });
    }

    entries.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(entries)
}

fn extract_delivery_targets(path: &Path) -> Vec<String> {
    let mut targets = Vec::new();
    if let Ok(content) = fs::read_to_string(path) {
        let known = ["binaries", "artifacts", "mobile", "sites", "services"];
        for line in content.lines() {
            let trimmed = line.trim();
            for k in &known {
                if trimmed == format!("[{}]", k) && !targets.contains(&k.to_string()) {
                    targets.push(k.to_string());
                }
            }
        }
    }
    targets
}

/// Resolve os argumentos de despacho para o Kombinat (`kn`).
/// Se o repositório contiver `.gost/delivery.toml`, delega via `kn delivery`.
/// Caso contrário, realiza fallback para o tradicional `kn dispatch`.
pub fn build_kn_dispatch_args(
    workspace_dir: &Path,
    app: &str,
    version: &str,
    channel: &str,
) -> Vec<String> {
    let repo_dir = workspace_dir.join(app);
    let has_delivery =
        repo_dir.join(".gost/delivery.toml").exists() || repo_dir.join("delivery.toml").exists();

    if has_delivery {
        vec![
            "delivery".to_string(),
            repo_dir.to_string_lossy().to_string(),
            "--channel".to_string(),
            channel.to_string(),
            "--version".to_string(),
            version.to_string(),
        ]
    } else {
        vec![
            "dispatch".to_string(),
            app.to_string(),
            version.to_string(),
            "--channel".to_string(),
            channel.to_string(),
        ]
    }
}

pub fn filter_local_repos(
    remote_repos: &[crate::models::RepoEntry],
    workspace_dir: &Path,
) -> Vec<crate::models::RepoEntry> {
    if !workspace_dir.is_dir() {
        return Vec::new();
    }

    let mut local_urns = std::collections::HashSet::new();
    if let Ok(entries) = fs::read_dir(workspace_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join(".git").exists() {
                if let Ok(out) = Command::new("git")
                    .args(["remote", "get-url", "origin"])
                    .current_dir(&path)
                    .output()
                {
                    if out.status.success() {
                        let remote = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if let Ok(urn) = crate::forges::parse_repo_urn(&remote) {
                            local_urns.insert(urn.canonical());
                        }
                    }
                }
            }
        }
    }

    remote_repos
        .iter()
        .filter(|r| {
            if let Some(ref c) = r.canonical_url {
                if let Ok(urn) = crate::forges::parse_repo_urn(c) {
                    if local_urns.contains(&urn.canonical()) {
                        return true;
                    }
                }
            }
            let canonical_slug = format!("{}:{}", r.forge, r.slug);
            local_urns.contains(&canonical_slug)
        })
        .cloned()
        .collect()
}

pub fn cmd_catalog_list(server_override: Option<&str>, local_only: bool) -> Result<(), String> {
    let server_url = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let endpoint = format!("{}/api/v1/catalog", server_url.trim_end_matches('/'));

    let resp = ureq::get(&endpoint)
        .call()
        .map_err(|e| format!("Falha ao consultar catálogo em '{}': {}", endpoint, e))?;

    let cat: crate::models::CatalogResponse = resp
        .into_body()
        .read_json()
        .map_err(|e| format!("Falha ao decodificar catálogo: {}", e))?;

    let repos = if local_only {
        let ws = crate::config::resolve_workspace_root().map_err(|e| {
            format!(
                "Não foi possível resolver workspace para filtro local: {}",
                e
            )
        })?;
        filter_local_repos(&cat.repos, &ws)
    } else {
        cat.repos
    };

    println!(
        "★ [GOSSNAB] Catálogo de Repositórios do Ecossistema (Total: {}{})",
        repos.len(),
        if local_only { " [Local]" } else { "" }
    );
    if repos.is_empty() {
        if local_only {
            println!("  Nenhum repositório do catálogo está clonado localmente no workspace.");
        } else {
            println!("  Nenhum repositório cadastrado na SSOT central.");
        }
        return Ok(());
    }

    println!(
        "{:<25} {:<12} {:<40} {:<10}",
        "SLUG", "FORGE", "CANONICAL URL", "LICENÇA"
    );
    println!("{}", "-".repeat(90));
    for r in &repos {
        let canonical = r.canonical_url.as_deref().unwrap_or("-");
        println!(
            "{:<25} {:<12} {:<40} {:<10}",
            r.slug, r.forge, canonical, r.license
        );
    }
    Ok(())
}

/// Detecta a licença real de um repositório a partir dos manifestos e do arquivo LICENSE.
pub fn detect_repo_license(repo_dir: &Path) -> String {
    // 1. Cargo.toml (license = "...")
    if let Ok(cargo) = fs::read_to_string(repo_dir.join("Cargo.toml")) {
        for line in cargo.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("license") {
                if let Some(val) = rest.trim_start().strip_prefix('=') {
                    let cleaned = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !cleaned.is_empty() && !cleaned.contains('{') {
                        return cleaned.to_string();
                    }
                }
            }
        }
    }

    // 2. package.json / composer.json ("license": "...")
    for manifest in ["package.json", "composer.json"] {
        if let Ok(raw) = fs::read_to_string(repo_dir.join(manifest)) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(lic) = val.get("license").and_then(|v| v.as_str()) {
                    let cleaned = lic.trim();
                    if !cleaned.is_empty() {
                        return cleaned.to_string();
                    }
                }
            }
        }
    }

    // 3. Arquivo LICENSE / LICENSE.md / LICENSE.txt
    for fname in ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"] {
        if let Ok(raw) = fs::read_to_string(repo_dir.join(fname)) {
            let up = raw.to_ascii_uppercase();
            if up.contains("APACHE LICENSE") {
                return "Apache-2.0".to_string();
            }
            if up.contains("GNU AFFERO GENERAL PUBLIC LICENSE") {
                return "AGPL-3.0".to_string();
            }
            if up.contains("GNU LESSER GENERAL PUBLIC LICENSE") {
                return "LGPL-3.0".to_string();
            }
            if up.contains("GNU GENERAL PUBLIC LICENSE") {
                if up.contains("VERSION 2") && !up.contains("VERSION 3") {
                    return "GPL-2.0".to_string();
                }
                return "GPL-3.0".to_string();
            }
            if up.contains("MIT LICENSE")
                || up.contains("PERMISSION IS HEREBY GRANTED, FREE OF CHARGE")
            {
                return "MIT".to_string();
            }
            if up.contains("MOZILLA PUBLIC LICENSE") {
                return "MPL-2.0".to_string();
            }
            if up.contains("BSD 3-CLAUSE") || up.contains("NEITHER THE NAME OF THE") {
                return "BSD-3-Clause".to_string();
            }
            if up.contains("BSD 2-CLAUSE") {
                return "BSD-2-Clause".to_string();
            }
            if up.contains("TODOS OS DIREITOS RESERVADOS")
                || up.contains("ALL RIGHTS RESERVED")
                || up.contains("PROPRIET")
                || up.contains("CÓDIGO FECHADO")
                || up.contains("CODIGO FECHADO")
            {
                return "Proprietary".to_string();
            }
        }
    }

    "Unknown".to_string()
}

pub fn cmd_catalog_scan(
    scan_dir: Option<&Path>,
    server_override: Option<&str>,
) -> Result<(), String> {
    let resolved_dir = match scan_dir {
        Some(d) => d.to_path_buf(),
        None => crate::config::resolve_workspace_root()
            .map_err(|e| format!("Não foi possível resolver diretório do workspace: {}", e))?,
    };

    let server_url = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let endpoint = format!("{}/api/v1/catalog/ingest", server_url.trim_end_matches('/'));

    let found = scan_workspace(&resolved_dir)?;
    println!(
        "★ [GOSSNAB] Varredura em '{}': {} repositório(s) identificado(s).",
        resolved_dir.display(),
        found.len()
    );
    for entry in &found {
        if entry.has_delivery {
            println!(
                "    • {} [delivery.toml: {}]",
                entry.slug,
                entry.delivery_targets.join(", ")
            );
        }
    }

    let mut repos_to_ingest = Vec::new();
    for entry in found {
        if let Some(ref remote) = entry.remote_url {
            if let Ok(urn) = crate::forges::parse_repo_urn(remote) {
                let detected_license = entry
                    .path
                    .as_deref()
                    .map(|p| detect_repo_license(Path::new(p)))
                    .unwrap_or_else(|| "Unknown".to_string());
                repos_to_ingest.push(crate::models::RepoEntry {
                    name: urn.repo.clone(),
                    forge: urn.forge.clone(),
                    slug: format!("{}/{}", urn.owner, urn.repo),
                    aliases: vec![urn.canonical()],
                    description: entry.description.unwrap_or_default(),
                    topics: vec![],
                    license: detected_license,
                    website: "".to_string(),
                    is_upstream: urn.forge == "gambi",
                    is_mirror: urn.forge != "gambi",
                    open_tickets: None,
                    ci_status: vec![],
                    canonical_url: Some(remote.clone()),
                    server_host: None,
                });
            }
        }
    }

    if repos_to_ingest.is_empty() {
        println!("  Nenhum repositório com remote válido identificado para envio.");
        return Ok(());
    }

    let resp = ureq::post(&endpoint)
        .send_json(&repos_to_ingest)
        .map_err(|e| format!("Falha ao enviar catálogo para '{}': {}", endpoint, e))?;

    if resp.status() == 200 {
        println!(
            "✓ {} repositório(s) sincronizados com sucesso na SSOT remota ({})!",
            repos_to_ingest.len(),
            server_url
        );
        Ok(())
    } else {
        Err(format!("Servidor retornou status HTTP {}", resp.status()))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BatchPushSummary {
    pub discovered_repos: usize,
    pub success_count: usize,
    pub skipped_clean_no_ahead: usize,
    pub skipped_dirty: usize,
    pub err_count: usize,
}

pub fn cmd_batch_push() -> Result<(), String> {
    let ws = crate::config::resolve_workspace_root()
        .map_err(|e| format!("Falha ao resolver workspace: {}", e))?;
    let summary = cmd_batch_push_in_workspace(&ws)?;
    println!(
        "\n★ Resumo Batch Push: {} enviados, {} pulados (dirty), {} sem commits pendentes, {} falhas.",
        summary.success_count,
        summary.skipped_dirty,
        summary.skipped_clean_no_ahead,
        summary.err_count
    );
    if summary.err_count > 0 {
        Err(format!(
            "{} repositório(s) falharam no envio via CCCP",
            summary.err_count
        ))
    } else {
        Ok(())
    }
}

pub fn cmd_batch_push_in_workspace(workspace_dir: &Path) -> Result<BatchPushSummary, String> {
    if !workspace_dir.is_dir() {
        return Err(format!(
            "Diretório de workspace não encontrado: '{}'",
            workspace_dir.display()
        ));
    }

    println!(
        "★ [GOSSNAB BATCH PUSH] Varrendo workspace '{}' para envio via CCCP...",
        workspace_dir.display()
    );

    let mut summary = BatchPushSummary::default();
    let read_dir = fs::read_dir(workspace_dir).map_err(|e| e.to_string())?;

    for entry in read_dir.flatten() {
        let repo_path = entry.path();
        if !repo_path.is_dir() || !repo_path.join(".git").exists() {
            continue;
        }

        summary.discovered_repos += 1;
        let repo_name = repo_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");

        // 1. Verifica status de modificações (dirty check)
        let status = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(&repo_path)
            .output();

        if let Ok(ref out) = status {
            if !out.stdout.is_empty() {
                println!(
                    "  • [{}] Pulado: alterações locais não commitadas (dirty).",
                    repo_name
                );
                summary.skipped_dirty += 1;
                continue;
            }
        }

        // 2. Verifica se há commits pendentes de envio
        let status_ahead = Command::new("git")
            .args(["status", "-sb"])
            .current_dir(&repo_path)
            .output();

        let is_ahead = match status_ahead {
            Ok(ref out) => String::from_utf8_lossy(&out.stdout).contains("[ahead "),
            Err(_) => false,
        };

        if !is_ahead {
            summary.skipped_clean_no_ahead += 1;
            continue;
        }

        // 3. Executa envio exclusivamente via cccp push
        println!("  • Enviando [{}] via 'cccp push'...", repo_name);
        let push_res = Command::new("cccp")
            .args(["push"])
            .current_dir(&repo_path)
            .output();

        match push_res {
            Ok(res) if res.status.success() => {
                println!("    ✓ [{}] Enviado com sucesso via CCCP.", repo_name);
                summary.success_count += 1;
            }
            Ok(res) => {
                let err_msg = String::from_utf8_lossy(&res.stderr);
                let out_msg = String::from_utf8_lossy(&res.stdout);
                eprintln!(
                    "    ✗ [{}] Falha no envio via CCCP: {}",
                    repo_name,
                    if !err_msg.trim().is_empty() {
                        err_msg.trim()
                    } else {
                        out_msg.trim()
                    }
                );
                summary.err_count += 1;
            }
            Err(e) => {
                eprintln!(
                    "    ✗ [{}] Erro ao invocar comando 'cccp push': {}",
                    repo_name, e
                );
                summary.err_count += 1;
            }
        }
    }

    Ok(summary)
}

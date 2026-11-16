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

        entries.push(CatalogEntry {
            slug: slug.clone(),
            name: slug,
            path: Some(path.to_string_lossy().to_string()),
            remote_url,
            aliases: Vec::new(),
            description: desc,
        });
    }

    entries.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(entries)
}

pub fn cmd_catalog_list(server_override: Option<&str>) -> Result<(), String> {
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

    println!(
        "★ [GOSSNAB] Catálogo de Repositórios do Ecossistema (Total: {})",
        cat.repos.len()
    );
    if cat.repos.is_empty() {
        println!("  Nenhum repositório cadastrado na SSOT central.");
        return Ok(());
    }

    println!(
        "{:<25} {:<12} {:<40} {:<10}",
        "SLUG", "FORGE", "CANONICAL URL", "LICENÇA"
    );
    println!("{}", "-".repeat(90));
    for r in &cat.repos {
        let canonical = r.canonical_url.as_deref().unwrap_or("-");
        println!(
            "{:<25} {:<12} {:<40} {:<10}",
            r.slug, r.forge, canonical, r.license
        );
    }
    Ok(())
}

pub fn cmd_catalog_scan(scan_dir: &Path, server_override: Option<&str>) -> Result<(), String> {
    let server_url = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let endpoint = format!("{}/api/v1/catalog/ingest", server_url.trim_end_matches('/'));

    let found = scan_workspace(scan_dir)?;
    println!(
        "★ [GOSSNAB] Varredura em '{}': {} repositório(s) identificado(s).",
        scan_dir.display(),
        found.len()
    );

    let mut repos_to_ingest = Vec::new();
    for entry in found {
        if let Some(ref remote) = entry.remote_url {
            if let Ok(urn) = crate::forges::parse_repo_urn(remote) {
                repos_to_ingest.push(crate::models::RepoEntry {
                    name: urn.repo.clone(),
                    forge: urn.forge.clone(),
                    slug: format!("{}/{}", urn.owner, urn.repo),
                    aliases: vec![urn.canonical()],
                    description: entry.description.unwrap_or_default(),
                    topics: vec![],
                    license: "GPL-3.0".to_string(),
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

pub fn cmd_batch_push(catalog_path: Option<&Path>) -> Result<(), String> {
    let cat = load_catalog(catalog_path)?;
    println!("★ [GOSSNAB BATCH PUSH] Disparando envio para repositórios com commits locais...");

    let mut success_count = 0;
    let mut skip_count = 0;
    let mut err_count = 0;

    for r in &cat.repositories {
        let p_str = match r.path.as_deref() {
            Some(p) => p,
            None => continue,
        };
        let p = Path::new(p_str);
        if !p.is_dir() {
            continue;
        }

        // Verifica status do git
        let status = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(p)
            .output();

        if let Ok(out) = status {
            if !out.stdout.is_empty() {
                // Alterações não commitadas, pula para segurança
                skip_count += 1;
                continue;
            }
        }

        // Verifica se há commits para dar push
        let status_ahead = Command::new("git")
            .args(["status", "-sb"])
            .current_dir(p)
            .output();

        let is_ahead = match status_ahead {
            Ok(ref out) => String::from_utf8_lossy(&out.stdout).contains("[ahead "),
            Err(_) => false,
        };

        if !is_ahead {
            skip_count += 1;
            continue;
        }

        println!("  • Enviando [{}]...", r.slug);
        let push_res = Command::new("git").args(["push"]).current_dir(p).output();

        match push_res {
            Ok(res) if res.status.success() => {
                println!("    ✓ [{}] Enviado com sucesso.", r.slug);
                success_count += 1;
            }
            Ok(res) => {
                eprintln!(
                    "    ✗ [{}] Falha no envio: {}",
                    r.slug,
                    String::from_utf8_lossy(&res.stderr).trim()
                );
                err_count += 1;
            }
            Err(e) => {
                eprintln!("    ✗ [{}] Erro ao invocar git push: {}", r.slug, e);
                err_count += 1;
            }
        }
    }

    println!(
        "\n★ Resumo Batch Push: {} enviados, {} pulados/sem alterações, {} falhas.",
        success_count, skip_count, err_count
    );
    if err_count > 0 {
        Err(format!("{} repositório(s) falharam no envio", err_count))
    } else {
        Ok(())
    }
}

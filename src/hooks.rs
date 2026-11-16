//! Gossnab Webhook Provisioning and Management
//! Registers webhooks in remote git forges and synchronizes with gossnabd SSOT.

use crate::forges::{detect_forge_from_dir, parse_remote_url, ForgeClient, RepoForgeInfo};
use std::path::Path;

pub fn resolve_repo_forge_info(
    root: &Path,
    repo_arg: Option<&str>,
) -> Result<RepoForgeInfo, String> {
    if let Some(target) = repo_arg {
        // 1. Tenta verificar se é um subdiretório local no workspace
        if let Ok(ws) = crate::config::resolve_workspace_root() {
            let candidate = ws.join(target);
            if candidate.is_dir() && candidate.join(".git").exists() {
                if let Ok(info) = detect_forge_from_dir(&candidate) {
                    return Ok(info);
                }
            }
        }

        // 2. Tenta parsear como URN forge:owner/repo
        if let Ok(urn) = crate::forges::parse_repo_urn(target) {
            let forge_type = match urn.forge.as_str() {
                "gambi" | "forgejo" => crate::forges::ForgeType::Forgejo,
                "codeberg" => crate::forges::ForgeType::Codeberg,
                "tildegit" => crate::forges::ForgeType::Tildegit,
                "github" => crate::forges::ForgeType::GitHub,
                "gitlab" => crate::forges::ForgeType::GitLab,
                _ => crate::forges::ForgeType::Forgejo,
            };
            return Ok(RepoForgeInfo::new(
                forge_type,
                forge_type.default_host().to_string(),
                urn.owner,
                urn.repo,
            ));
        }

        // 3. Tenta parsear como remote URL direta
        if let Some(info) = parse_remote_url(target) {
            return Ok(info);
        }

        // 4. Se for "owner/repo"
        if let Some((owner, repo)) = target.split_once('/') {
            let forge_type = crate::forges::ForgeType::Forgejo;
            return Ok(RepoForgeInfo::new(
                forge_type,
                forge_type.default_host().to_string(),
                owner.to_string(),
                repo.to_string(),
            ));
        }

        return Err(format!(
            "Não foi possível resolver o repositório '{}'. Use o formato 'owner/repo', uma URN 'forge:owner/repo' ou execute na pasta do repositório.",
            target
        ));
    }

    // Nenhuma indicação fornecida: detecta no diretório corrente / root
    detect_forge_from_dir(root)
}

pub fn cmd_hook_register(
    root: &Path,
    repo_arg: Option<&str>,
    target_url_override: Option<&str>,
    server_override: Option<&str>,
) -> Result<(), String> {
    let repo_info = resolve_repo_forge_info(root, repo_arg)?;
    let server_url = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;

    let webhook_target = match target_url_override {
        Some(url) => url.to_string(),
        None => {
            let suffix = match repo_info.provider.software() {
                crate::forges::ForgeSoftware::Forgejo => "forgejo",
                crate::forges::ForgeSoftware::GitHub => "github",
                crate::forges::ForgeSoftware::GitLab => "gitlab",
            };
            format!(
                "{}/api/v1/webhooks/{}",
                server_url.trim_end_matches('/'),
                suffix
            )
        }
    };

    println!(
        "★ [GOSSNAB] Registrando webhook para '{}' ({}/{})...",
        repo_info.forge_name(),
        repo_info.owner,
        repo_info.repo
    );
    println!("  Alvo do Webhook: {}", webhook_target);

    let client = ForgeClient::new();
    let forge_result = client.register_repo_webhook(&repo_info, &webhook_target)?;
    println!("  ✓ Forja remota: {}", forge_result);

    // Registra na SSOT central do gossnabd
    let ssot_endpoint = format!(
        "{}/api/v1/repos/{}/{}/hooks",
        server_url.trim_end_matches('/'),
        repo_info.owner,
        repo_info.repo
    );

    let hook_reg = crate::models::RepoHookRegistration {
        events: vec![
            "push".to_string(),
            "pull_request".to_string(),
            "issues".to_string(),
            "issue_comment".to_string(),
            "release".to_string(),
            "package".to_string(),
        ],
        target_url: Some(webhook_target),
    };

    let resp = ureq::post(&ssot_endpoint)
        .send_json(&hook_reg)
        .map_err(|e| {
            format!(
                "Falha ao notificar SSOT Gossnab em '{}': {}",
                ssot_endpoint, e
            )
        })?;

    if resp.status() == 201 || resp.status() == 200 {
        println!(
            "  ✓ SSOT Gossnab ({}) sincronizada com sucesso!",
            server_url
        );
    } else {
        println!(
            "  ⚠ Aviso: SSOT Gossnab respondeu com HTTP {}",
            resp.status()
        );
    }

    Ok(())
}

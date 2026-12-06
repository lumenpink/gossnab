//! Multi-forge issue synchronization and CLI management for `.antigravity/tickets.md`.

use crate::forges::{detect_forge_from_dir, ForgeClient, ForgeIssue};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_MAX_BYTES: usize = 10240; // 10 KB safety ceiling

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncResult {
    pub count: usize,
    pub bytes_written: usize,
    pub max_bytes: usize,
    pub stopped_early: bool,
    pub output_path: PathBuf,
}

pub fn format_ticket_markdown(issue: &ForgeIssue) -> String {
    let labels_str = if issue.labels.is_empty() {
        "none".to_string()
    } else {
        issue.labels.join(", ")
    };

    let desc = if issue.body.trim().is_empty() {
        "_No description provided._"
    } else {
        issue.body.trim()
    };

    let comments_section = if issue.comments.is_empty() {
        String::new()
    } else {
        let mut s = format!("\n\n### Comments ({})\n", issue.comments.len());
        for c in &issue.comments {
            s.push_str(&format!(
                "- **@{}** ({}):\n  {}\n",
                c.author,
                c.created_at,
                c.body.trim().replace('\n', "\n  ")
            ));
        }
        s
    };

    format!(
        "## [#{}] {}\n- **Status**: `{}`\n- **Labels**: {}\n- **Link**: {}\n\n### Description\n{}{}\n\n---\n",
        issue.number, issue.title, issue.state, labels_str, issue.html_url, desc, comments_section
    )
}

pub fn sync_tickets_to_file(
    issues: &[ForgeIssue],
    output_path: &Path,
    max_bytes: usize,
) -> Result<SyncResult, String> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory '{}': {}", parent.display(), e))?;
    }

    let header = "# Active Tickets (SSOT - Gossnab)\n\n> Sincronizado automaticamente pelo Gossnab.\n\n---\n\n".to_string();

    let mut content = header;
    let mut count = 0;
    let mut stopped_early = false;

    for issue in issues {
        let entry = format_ticket_markdown(issue);
        if content.len() + entry.len() > max_bytes && count > 0 {
            stopped_early = true;
            content.push_str(&format!(
                "> **Aviso:** Limite de segurança de {} bytes atingido. {} ticket(s) omitidos.\n",
                max_bytes,
                issues.len() - count
            ));
            break;
        }
        content.push_str(&entry);
        count += 1;
    }

    fs::write(output_path, &content).map_err(|e| {
        format!(
            "Failed to write tickets file '{}': {}",
            output_path.display(),
            e
        )
    })?;

    Ok(SyncResult {
        count,
        bytes_written: content.len(),
        max_bytes,
        stopped_early,
        output_path: output_path.to_path_buf(),
    })
}

pub fn cmd_ticket_list(root: &Path, state: &str, limit: usize) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    let issues = client.fetch_issues(&forge, state, limit)?;

    println!(
        "★ [GOSSNAB] Tickets em {} ({}/{}):",
        forge.forge_name(),
        forge.owner,
        forge.repo
    );
    if issues.is_empty() {
        println!("  Nenhum ticket encontrado com estado '{}'.", state);
        return Ok(());
    }

    for issue in &issues {
        let labels = if issue.labels.is_empty() {
            String::new()
        } else {
            format!(" [{}]", issue.labels.join(", "))
        };
        println!(
            "  #{} [{}] {}{}",
            issue.number, issue.state, issue.title, labels
        );
    }
    Ok(())
}

pub fn cmd_ticket_create(
    root: &Path,
    title: &str,
    body: &str,
    labels: &[String],
) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    let issue = client.create_issue(&forge, title, body, labels)?;

    println!(
        "✓ Ticket #{} criado com sucesso em {}: {}",
        issue.number,
        forge.forge_name(),
        issue.html_url
    );
    Ok(())
}

pub fn cmd_ticket_close(
    root: &Path,
    issue_number: u64,
    comment: Option<&str>,
) -> Result<(), String> {
    cmd_ticket_close_batch(root, &[issue_number], comment)
}

pub fn cmd_ticket_close_batch(
    root: &Path,
    issue_numbers: &[u64],
    comment: Option<&str>,
) -> Result<(), String> {
    if issue_numbers.is_empty() {
        return Err("Informe ao menos um número de ticket para fechar.".to_string());
    }

    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    let mut errors = Vec::new();

    for &issue_number in issue_numbers {
        if let Some(c) = comment {
            if let Err(e) = client.create_comment(&forge, issue_number, c) {
                eprintln!(
                    "  ! Aviso: falha ao comentar no ticket #{}: {}",
                    issue_number, e
                );
            }
        }

        match client.close_issue(&forge, issue_number) {
            Ok(()) => println!(
                "✓ Ticket #{} fechado com sucesso na forja {}.",
                issue_number,
                forge.forge_name()
            ),
            Err(e) => {
                eprintln!("✗ Falha ao fechar ticket #{}: {}", issue_number, e);
                errors.push(format!("#{}: {}", issue_number, e));
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Falha ao fechar {} ticket(s): {}",
            errors.len(),
            errors.join("; ")
        ))
    }
}

pub fn cmd_forge_detect(root: &Path) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let token_configured =
        crate::forges::resolve_token_for_host(&forge.host, forge.provider).is_some();

    println!("★ [GOSSNAB FORGE] Forja Remota Detectada:");
    println!(
        "  • Provedor : {} ({:?})",
        forge.forge_name(),
        forge.provider
    );
    println!("  • Host     : {}", forge.host);
    println!("  • Slug     : {}/{}", forge.owner, forge.repo);
    println!("  • URL      : {}", forge.repo_url());
    println!("  • API Base : {}", forge.api_base_url());
    println!(
        "  • Token    : {}",
        if token_configured {
            "configurado"
        } else {
            "ausente"
        }
    );
    Ok(())
}

pub fn cmd_forge_issues(root: &Path, state: &str, limit: usize) -> Result<(), String> {
    cmd_ticket_list(root, state, limit)
}

pub fn cmd_forge_prs(root: &Path, state: &str, limit: usize) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    let prs = client.fetch_pull_requests(&forge, state, limit)?;

    println!(
        "★ [GOSSNAB FORGE] Pull Requests em {} ({}/{}):",
        forge.forge_name(),
        forge.owner,
        forge.repo
    );
    if prs.is_empty() {
        println!("  Nenhum PR encontrado com estado '{}'.", state);
        return Ok(());
    }

    for pr in &prs {
        println!("  #{} [{}] {}", pr.number, pr.state, pr.title);
    }
    Ok(())
}

pub fn cmd_ticket_comment(root: &Path, issue_number: u64, body: &str) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    client.create_comment(&forge, issue_number, body)?;
    println!(
        "✓ Comentário adicionado ao ticket #{} em {}.",
        issue_number,
        forge.forge_name()
    );
    Ok(())
}

pub fn cmd_ticket_sync(root: &Path, output: Option<&Path>, limit: usize) -> Result<(), String> {
    let forge = detect_forge_from_dir(root)?;
    let client = ForgeClient::new();
    let issues = client.fetch_issues(&forge, "open", limit)?;

    let target = output
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| root.join(".antigravity/tickets.md"));

    let res = sync_tickets_to_file(&issues, &target, DEFAULT_MAX_BYTES)?;
    println!(
        "✓ Sincronizados {} tickets para '{}' ({} bytes).",
        res.count,
        res.output_path.display(),
        res.bytes_written
    );
    Ok(())
}

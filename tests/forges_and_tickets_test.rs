use clap::Parser;
use gossnab::cli::{Cli, Commands, TicketAction};
use gossnab::forges::{
    host_to_token_env_var, parse_issues_json, parse_remote_url, parse_single_issue_json,
    ForgeIssue, ForgeType,
};
use gossnab::tickets::{format_ticket_markdown, sync_tickets_to_file};
use tempfile::tempdir;

#[test]
fn test_parse_remote_url_variants() {
    // Forgejo Gambi
    let info =
        parse_remote_url("git@gambi.2lp.in:lumen/gossnab.git").expect("should parse gambi ssh");
    assert_eq!(info.provider, ForgeType::Forgejo);
    assert_eq!(info.host, "gambi.2lp.in");
    assert_eq!(info.owner, "lumen");
    assert_eq!(info.repo, "gossnab");

    // GitHub
    let info =
        parse_remote_url("https://github.com/user/project.git").expect("should parse github https");
    assert_eq!(info.provider, ForgeType::GitHub);
    assert_eq!(info.host, "github.com");
    assert_eq!(info.owner, "user");
    assert_eq!(info.repo, "project");

    // Codeberg
    let info =
        parse_remote_url("https://codeberg.org/org/repo").expect("should parse codeberg https");
    assert_eq!(info.provider, ForgeType::Codeberg);
    assert_eq!(info.host, "codeberg.org");
    assert_eq!(info.owner, "org");
    assert_eq!(info.repo, "repo");
}

#[test]
fn test_host_to_token_env_var() {
    assert_eq!(host_to_token_env_var("gambi.2lp.in"), "GAMBI_2LP_IN_TOKEN");
    assert_eq!(host_to_token_env_var("github.com"), "GITHUB_COM_TOKEN");
    assert_eq!(host_to_token_env_var("codeberg.org"), "CODEBERG_ORG_TOKEN");
}

#[test]
fn test_issue_parsing_and_formatting() {
    let json = serde_json::json!({
        "number": 42,
        "title": "Ajuste na esteira",
        "state": "open",
        "html_url": "https://gambi.2lp.in/lumen/gossnab/issues/42",
        "body": "Descricao do ticket de teste.",
        "labels": [{"name": "bug"}, {"name": "ci"}],
        "created_at": "2026-11-11T20:00:00Z",
        "updated_at": "2026-11-11T20:05:00Z"
    });

    let issue = parse_single_issue_json(&json).expect("should parse single issue");
    assert_eq!(issue.number, 42);
    assert_eq!(issue.title, "Ajuste na esteira");
    assert_eq!(issue.labels, vec!["bug", "ci"]);

    let md = format_ticket_markdown(&issue);
    assert!(md.contains("[#42] Ajuste na esteira"));
    assert!(md.contains("Descricao do ticket de teste."));
    assert!(md.contains("bug, ci"));

    let issues_array = serde_json::json!([json]);
    let list = parse_issues_json(&issues_array, ForgeType::Forgejo).expect("should parse list");
    assert_eq!(list.len(), 1);
}

#[test]
fn test_sync_tickets_to_file() {
    let dir = tempdir().expect("tempdir");
    let out = dir.path().join(".antigravity/tickets.md");

    let issue = ForgeIssue {
        number: 1,
        title: "Primeiro ticket".to_string(),
        state: "open".to_string(),
        html_url: "https://gambi.2lp.in/lumen/repo/issues/1".to_string(),
        body: "Texto detalhado".to_string(),
        labels: vec!["enhancement".to_string()],
        created_at: "2026-11-11T00:00:00Z".to_string(),
        updated_at: "2026-11-11T00:00:00Z".to_string(),
        closed_at: None,
        comments: Vec::new(),
    };

    let res = sync_tickets_to_file(&[issue], &out, 10240).expect("sync should succeed");
    assert_eq!(res.count, 1);
    assert!(!res.stopped_early);

    let content = std::fs::read_to_string(&out).expect("read file");
    assert!(content.contains("# Active Tickets (SSOT - Gossnab)"));
    assert!(content.contains("Primeiro ticket"));
}

#[test]
fn test_cli_parsing_ticket_commands() {
    let cli = Cli::try_parse_from([
        "gossnab", "ticket", "list", "--state", "closed", "--limit", "50",
    ])
    .expect("should parse ticket list");
    match cli.command {
        Some(Commands::Ticket(t)) => match t.action {
            Some(TicketAction::List { state, limit }) => {
                assert_eq!(state, "closed");
                assert_eq!(limit, 50);
            }
            _ => panic!("Expected TicketAction::List"),
        },
        _ => panic!("Expected Commands::Ticket"),
    }

    let cli = Cli::try_parse_from([
        "gossnab",
        "ticket",
        "create",
        "-t",
        "Novo Bug",
        "-b",
        "Corpo",
        "-l",
        "bug,urgente",
    ])
    .expect("should parse ticket create");
    match cli.command {
        Some(Commands::Ticket(t)) => match t.action {
            Some(TicketAction::Create {
                title,
                body,
                labels,
            }) => {
                assert_eq!(title, "Novo Bug");
                assert_eq!(body, "Corpo");
                assert_eq!(labels, vec!["bug", "urgente"]);
            }
            _ => panic!("Expected TicketAction::Create"),
        },
        _ => panic!("Expected Commands::Ticket"),
    }
}

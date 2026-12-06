use clap::Parser;
use gossnab::cli::{Cli, Commands, ForgeAction, TicketAction};
use gossnab::forges::{
    build_create_issue_payload, parse_issues_json, parse_pull_requests_json, ForgeType,
};

#[test]
fn test_parse_issues_json_keeps_forgejo_issues_with_null_pull_request() {
    let payload = serde_json::json!([
        {
            "number": 65,
            "title": "feat(scaffold): integrar gossnab new ao protocolo Dia Zero remoto",
            "state": "open",
            "html_url": "https://gambi.2lp.in/lumen/gossnab/issues/65",
            "body": "Detalhe",
            "labels": [],
            "pull_request": null
        },
        {
            "number": 99,
            "title": "pr: exemplo",
            "state": "open",
            "html_url": "https://gambi.2lp.in/lumen/gossnab/pulls/99",
            "body": "",
            "labels": [],
            "pull_request": { "merged": false }
        }
    ]);

    let issues = parse_issues_json(&payload, ForgeType::Forgejo).unwrap();
    assert_eq!(
        issues.len(),
        1,
        "Forgejo issue with pull_request: null must NOT be skipped"
    );
    assert_eq!(issues[0].number, 65);
}

#[test]
fn test_parse_pull_requests_json_extracts_prs() {
    let payload = serde_json::json!([
        {
            "number": 12,
            "title": "fix(ci): ajustar fluxo",
            "state": "open",
            "html_url": "https://gambi.2lp.in/lumen/gossnab/pulls/12",
            "body": "PR body"
        }
    ]);

    let prs = parse_pull_requests_json(&payload, ForgeType::Forgejo).unwrap();
    assert_eq!(prs.len(), 1);
    assert_eq!(prs[0].number, 12);
    assert_eq!(prs[0].title, "fix(ci): ajustar fluxo");
}

#[test]
fn test_build_create_issue_payload_omits_empty_or_string_labels_on_forgejo() {
    let empty_payload = build_create_issue_payload(ForgeType::Forgejo, "feat: teste", "corpo", &[]);
    assert!(
        empty_payload.get("labels").is_none(),
        "Forgejo payload must omit empty labels array"
    );

    let text_labels_payload = build_create_issue_payload(
        ForgeType::Forgejo,
        "feat: teste",
        "corpo",
        &["feat".to_string(), "gost".to_string()],
    );
    assert!(
        text_labels_payload.get("labels").is_none(),
        "Forgejo payload must omit non-numeric label names to avoid HTTP 422"
    );

    let numeric_labels_payload = build_create_issue_payload(
        ForgeType::Forgejo,
        "feat: teste",
        "corpo",
        &["4".to_string(), "7".to_string()],
    );
    assert_eq!(
        numeric_labels_payload["labels"],
        serde_json::json!([4, 7]),
        "Forgejo payload should convert numeric label IDs into integer JSON array"
    );
}

#[test]
fn test_cli_parses_forge_subcommands_and_batch_ticket_close() {
    let detect_cli = Cli::try_parse_from(["gossnab", "forge", "detect"]).unwrap();
    match detect_cli.command {
        Some(Commands::Forge(args)) => assert!(matches!(args.action, Some(ForgeAction::Detect))),
        other => panic!("Expected Forge detect, got {:?}", other),
    }

    let issues_cli =
        Cli::try_parse_from(["gossnab", "forge", "issues", "-s", "all", "-l", "10"]).unwrap();
    match issues_cli.command {
        Some(Commands::Forge(args)) => match args.action {
            Some(ForgeAction::Issues { state, limit }) => {
                assert_eq!(state, "all");
                assert_eq!(limit, 10);
            }
            other => panic!("Expected ForgeAction::Issues, got {:?}", other),
        },
        other => panic!("Expected Forge issues, got {:?}", other),
    }

    let prs_cli = Cli::try_parse_from(["gossnab", "forge", "prs", "-s", "closed"]).unwrap();
    match prs_cli.command {
        Some(Commands::Forge(args)) => match args.action {
            Some(ForgeAction::Prs { state, .. }) => assert_eq!(state, "closed"),
            other => panic!("Expected ForgeAction::Prs, got {:?}", other),
        },
        other => panic!("Expected Forge prs, got {:?}", other),
    }

    let close_cli = Cli::try_parse_from([
        "gossnab",
        "ticket",
        "close",
        "10",
        "11",
        "12",
        "-c",
        "batch done",
    ])
    .unwrap();
    match close_cli.command {
        Some(Commands::Ticket(args)) => match args.action {
            Some(TicketAction::Close { numbers, comment }) => {
                assert_eq!(numbers, vec![10, 11, 12]);
                assert_eq!(comment.as_deref(), Some("batch done"));
            }
            other => panic!("Expected TicketAction::Close, got {:?}", other),
        },
        other => panic!("Expected Ticket close, got {:?}", other),
    }
}

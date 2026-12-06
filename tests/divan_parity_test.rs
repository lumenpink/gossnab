use clap::Parser;
use gossnab::ai::{AiClient, AiProvider};
use gossnab::cli::{Cli, Commands};
use gossnab::editor::{
    extract_prompt_from_buffer, parse_recovery_action, parse_ticket_buffer, DivanRecoveryAction,
    Editor,
};

#[test]
fn test_cli_parses_divan_extended_flags_and_positionals() {
    let direct_cli = Cli::try_parse_from([
        "gossnab",
        "divan",
        "-r",
        "lumen/cccp",
        "--direct",
        "corrigir bug",
    ])
    .unwrap();
    match direct_cli.command {
        Some(Commands::Divan(args)) => {
            assert!(args.direct);
            let (repo, prompt) = args.resolve_repo_and_prompt();
            assert_eq!(repo.as_deref(), Some("lumen/cccp"));
            assert_eq!(prompt.as_deref(), Some("corrigir bug"));
        }
        other => panic!("Expected Divan, got {:?}", other),
    }

    let comment_cli =
        Cli::try_parse_from(["gossnab", "divan", "cccp", "--comment", "12", "-g"]).unwrap();
    match comment_cli.command {
        Some(Commands::Divan(args)) => {
            assert_eq!(args.comment, Some(12));
            assert!(args.gemini);
            let (repo, prompt) = args.resolve_repo_and_prompt();
            assert_eq!(repo.as_deref(), Some("cccp"));
            assert_eq!(prompt, None);
        }
        other => panic!("Expected Divan, got {:?}", other),
    }

    let local_cli =
        Cli::try_parse_from(["gossnab", "divan", "-l", "--dry-run", "melhorar docs"]).unwrap();
    match local_cli.command {
        Some(Commands::Divan(args)) => {
            assert!(args.local);
            assert!(args.dry_run);
            let (repo, prompt) = args.resolve_repo_and_prompt();
            assert_eq!(repo, None);
            assert_eq!(prompt.as_deref(), Some("melhorar docs"));
        }
        other => panic!("Expected Divan, got {:?}", other),
    }

    let ollama_cli = Cli::try_parse_from([
        "gossnab",
        "divan",
        "-o",
        "-m",
        "qwen2.5-coder:7b",
        "refatorar",
    ])
    .unwrap();
    match ollama_cli.command {
        Some(Commands::Divan(args)) => {
            assert!(args.ollama);
            assert_eq!(args.model.as_deref(), Some("qwen2.5-coder:7b"));
            let (repo, prompt) = args.resolve_repo_and_prompt();
            assert_eq!(repo.as_deref(), Some("refatorar"));
            assert_eq!(prompt, None);
        }
        other => panic!("Expected Divan, got {:?}", other),
    }
}

#[test]
fn test_ai_provider_local_and_client_defaults() {
    let provider: AiProvider = "local".parse().expect("parse local provider");
    assert_eq!(provider, AiProvider::Local);
    let client = AiClient::new(provider);
    assert_eq!(client.provider, AiProvider::Local);
    assert!(!client.host.is_empty());
    assert!(!client.model.is_empty());
}

#[test]
fn test_editor_recovery_and_buffer_parsing() {
    assert_eq!(parse_recovery_action('r'), DivanRecoveryAction::Retry);
    assert_eq!(parse_recovery_action('R'), DivanRecoveryAction::Retry);
    assert_eq!(parse_recovery_action('e'), DivanRecoveryAction::Edit);
    assert_eq!(parse_recovery_action('q'), DivanRecoveryAction::Abort);

    let (title, body) = parse_ticket_buffer("# Titulo\nCorpo linha 1\nCorpo linha 2\n").unwrap();
    assert_eq!(title, "Titulo");
    assert_eq!(body, "Corpo linha 1\nCorpo linha 2");

    let cleaned = extract_prompt_from_buffer("# Comentario ignorado\n// Outro\nImplementar CLI\n");
    assert_eq!(cleaned, "Implementar CLI");

    let mut editor = Editor::new("Teste", "ab");
    editor.move_to_end();
    editor.insert_char('c');
    editor.insert_newline();
    editor.insert_char('d');
    assert_eq!(editor.to_content(), "abc\nd");
    editor.delete_char_backward();
    assert_eq!(editor.to_content(), "abc\n");
}

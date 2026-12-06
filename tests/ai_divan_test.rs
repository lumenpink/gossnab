use clap::Parser;
use gossnab::ai::{clean_json_markdown, parse_tickets_json, AiProvider};
use gossnab::cli::{Cli, Commands};

#[test]
fn test_clean_json_markdown() {
    let raw = "```json\n[{\"title\": \"ticket 1\"}]\n```";
    assert_eq!(clean_json_markdown(raw), "[{\"title\": \"ticket 1\"}]");

    let raw_plain = "```\n[{\"title\": \"ticket 2\"}]\n```";
    assert_eq!(
        clean_json_markdown(raw_plain),
        "[{\"title\": \"ticket 2\"}]"
    );
}

#[test]
fn test_parse_tickets_json_variants() {
    let raw = r#"[
        {
            "title": "criar tabela de usuarios",
            "type": "feat",
            "scope": "db",
            "description": "Adicionar migration de usuarios",
            "labels": ["database", "backend"],
            "acceptance_criteria": ["Tabela criada", "Rollback testado"]
        }
    ]"#;

    let tickets = parse_tickets_json(raw).expect("should parse valid tickets json");
    assert_eq!(tickets.len(), 1);
    assert_eq!(tickets[0].title, "criar tabela de usuarios");
    assert_eq!(tickets[0].commit_type, "feat");
    assert_eq!(tickets[0].scope.as_deref(), Some("db"));
    assert_eq!(tickets[0].labels, vec!["database", "backend"]);
    assert_eq!(tickets[0].acceptance_criteria.len(), 2);
}

#[test]
fn test_ai_provider_parsing() {
    let gemini: AiProvider = "gemini".parse().expect("parse gemini");
    assert_eq!(gemini, AiProvider::Gemini);

    let ollama: AiProvider = "ollama".parse().expect("parse ollama");
    assert_eq!(ollama, AiProvider::Ollama);

    assert!("invalido".parse::<AiProvider>().is_err());
}

#[test]
fn test_cli_parsing_divan_command() {
    let cli = Cli::try_parse_from([
        "gossnab",
        "divan",
        "adicionar",
        "autenticacao",
        "jwt",
        "-p",
        "ollama",
        "-m",
        "qwen",
        "--create",
    ])
    .expect("should parse divan command");

    match cli.command {
        Some(Commands::Divan(d)) => {
            assert_eq!(d.target.as_deref(), Some("adicionar"));
            assert_eq!(d.prompt, vec!["autenticacao", "jwt"]);
            assert_eq!(d.provider.as_deref(), Some("ollama"));
            assert_eq!(d.model.as_deref(), Some("qwen"));
            assert!(d.create);
        }
        _ => panic!("Expected Commands::Divan"),
    }

    // Alias triage
    let cli_alias = Cli::try_parse_from(["gossnab", "triage", "corrigir vazamento"])
        .expect("should parse triage alias");
    match cli_alias.command {
        Some(Commands::Divan(d)) => {
            assert_eq!(
                d.resolve_repo_and_prompt(),
                (None, Some("corrigir vazamento".to_string()))
            );
            assert_eq!(d.provider, None);
            assert!(!d.create);
        }
        _ => panic!("Expected Commands::Divan from alias triage"),
    }
}

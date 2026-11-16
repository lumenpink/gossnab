use clap::Parser;
use gossnab::cli::{Cli, Commands, HookAction};

#[test]
fn test_cli_parsing_hook_register() {
    let parsed_default =
        Cli::try_parse_from(["gn", "hook", "register"]).expect("parse hook register");
    match parsed_default.command {
        Some(Commands::Hook(args)) => match args.action {
            HookAction::Register { repo, target_url } => {
                assert_eq!(repo, None);
                assert_eq!(target_url, None);
            }
        },
        _ => panic!("Esperado subcomando Hook"),
    }

    let parsed_with_repo = Cli::try_parse_from([
        "gn",
        "hook",
        "register",
        "lumen/gossnab",
        "--target-url",
        "https://example.com/webhook",
    ])
    .expect("parse hook register with repo and target-url");

    match parsed_with_repo.command {
        Some(Commands::Hook(args)) => match args.action {
            HookAction::Register { repo, target_url } => {
                assert_eq!(repo.as_deref(), Some("lumen/gossnab"));
                assert_eq!(target_url.as_deref(), Some("https://example.com/webhook"));
            }
        },
        _ => panic!("Esperado subcomando Hook com argumentos"),
    }
}

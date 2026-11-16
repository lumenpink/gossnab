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

#[test]
fn test_mutation_resolve_repo_forge_info_variants() {
    let dummy_root = std::path::Path::new("/tmp");

    // 1. URN forge:owner/repo
    let urn_res = gossnab::hooks::resolve_repo_forge_info(dummy_root, Some("gambi:lumen/mayak"));
    assert!(urn_res.is_ok());
    let info = urn_res.unwrap();
    assert_eq!(info.owner, "lumen");
    assert_eq!(info.repo, "mayak");
    assert_eq!(info.host, "gambi.2lp.in");

    // 2. Slug owner/repo
    let slug_res = gossnab::hooks::resolve_repo_forge_info(dummy_root, Some("lumen/resenha"));
    assert!(slug_res.is_ok());
    let info = slug_res.unwrap();
    assert_eq!(info.owner, "lumen");
    assert_eq!(info.repo, "resenha");

    // 3. Remote URL completa
    let url_res = gossnab::hooks::resolve_repo_forge_info(
        dummy_root,
        Some("git@github.com:octocat/Hello-World.git"),
    );
    assert!(url_res.is_ok());
    let info = url_res.unwrap();
    assert_eq!(info.owner, "octocat");
    assert_eq!(info.repo, "Hello-World");
    assert_eq!(info.host, "github.com");

    // 4. Inválido sem barra nem URN
    let invalid_res =
        gossnab::hooks::resolve_repo_forge_info(dummy_root, Some("invalido_sem_formato"));
    assert!(invalid_res.is_err());
}

#[test]
fn test_mutation_webhook_client_missing_token_fail_fast() {
    let client = gossnab::forges::ForgeClient::new();
    let info = gossnab::forges::RepoForgeInfo::new(
        gossnab::forges::ForgeType::GitLab,
        "gitlab-sem-token.example.org".to_string(),
        "owner".to_string(),
        "repo".to_string(),
    );

    let res = client.register_repo_webhook(&info, "https://example.com/target");
    assert!(
        res.is_err(),
        "Deve falhar rápido quando a forja não possui token"
    );
    let err = res.err().unwrap();
    assert!(
        err.contains("Token de autenticação não configurado"),
        "Mensagem de erro deve alertar sobre ausência de token: {}",
        err
    );
}

use clap::Parser;
use gossnab::catalog::{load_catalog, save_catalog, scan_workspace, CatalogEntry, CatalogFile};
use gossnab::cli::{BatchAction, CatalogAction, Cli, Commands};
use tempfile::tempdir;

#[test]
fn test_catalog_serialization_and_discovery() {
    let dir = tempdir().expect("tempdir");
    let cat_path = dir.path().join("catalog.json");

    let mut cat = CatalogFile::default();
    cat.repositories.push(CatalogEntry {
        slug: "app-test".to_string(),
        name: "App Test".to_string(),
        path: Some("/tmp/app-test".to_string()),
        remote_url: Some("https://gambi.2lp.in/lumen/app-test.git".to_string()),
        aliases: vec!["test".to_string()],
        description: Some("Teste de catálogo".to_string()),
        has_delivery: false,
        delivery_targets: Vec::new(),
    });

    save_catalog(&cat, Some(&cat_path)).expect("save catalog");
    let loaded = load_catalog(Some(&cat_path)).expect("load catalog");
    assert_eq!(loaded.repositories.len(), 1);
    assert_eq!(loaded.repositories[0].slug, "app-test");
}

#[test]
fn test_scan_workspace_mock() {
    let dir = tempdir().expect("tempdir");
    let repo_dir = dir.path().join("repo-alpha");
    std::fs::create_dir_all(repo_dir.join(".git")).expect("create .git");
    std::fs::write(
        repo_dir.join("Cargo.toml"),
        "[package]\nname = \"repo-alpha\"\ndescription = \"Descricao Alpha\"\n",
    )
    .expect("write cargo.toml");

    let entries = scan_workspace(dir.path()).expect("scan workspace");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].slug, "repo-alpha");
    assert_eq!(entries[0].description.as_deref(), Some("Descricao Alpha"));
}

#[test]
fn test_cli_parsing_catalog_and_batches() {
    let cli = Cli::try_parse_from(["gossnab", "catalog", "list"]).expect("parse catalog list");
    match cli.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::List(list_args)) => {
                assert!(!list_args.local);
            }
            _ => panic!("Expected CatalogAction::List"),
        },
        _ => panic!("Expected Commands::Catalog"),
    }

    let cli_scan = Cli::try_parse_from(["gossnab", "catalog", "scan", "/home/lumen/src"])
        .expect("parse catalog scan");
    match cli_scan.command {
        Some(Commands::Catalog(c)) => match c.action {
            Some(CatalogAction::Scan { path }) => {
                assert_eq!(
                    path.as_deref().and_then(|p| p.to_str()),
                    Some("/home/lumen/src")
                );
            }
            _ => panic!("Expected CatalogAction::Scan"),
        },
        _ => panic!("Expected Commands::Catalog"),
    }

    let cli_batch = Cli::try_parse_from(["gossnab", "batch", "push"]).expect("parse batch push");
    match cli_batch.command {
        Some(Commands::Batch(b)) => match b.action {
            BatchAction::Push => {}
        },
        _ => panic!("Expected Commands::Batch"),
    }
}

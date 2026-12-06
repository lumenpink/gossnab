use clap::Parser;
use gossnab::cli::{CatalogAction, Cli, Commands};
use gossnab::models::RepoEntry;
use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_parsing_catalog_scan_default_and_list_local() {
    let parsed_scan_default =
        Cli::try_parse_from(["gn", "catalog", "scan"]).expect("parse scan default");
    match parsed_scan_default.command {
        Some(Commands::Catalog(args)) => match args.action {
            Some(CatalogAction::Scan { path }) => {
                assert_eq!(
                    path, None,
                    "path deve ser None por padrão para assumir workspace.root"
                );
            }
            _ => panic!("Esperado subcomando Scan"),
        },
        _ => panic!("Esperado subcomando Catalog"),
    }

    let parsed_list_local =
        Cli::try_parse_from(["gn", "catalog", "list", "--local"]).expect("parse list --local");
    match parsed_list_local.command {
        Some(Commands::Catalog(args)) => match args.action {
            Some(CatalogAction::List(list_args)) => {
                assert!(list_args.local, "flag --local deve ser true");
            }
            _ => panic!("Esperado subcomando List com local=true"),
        },
        _ => panic!("Esperado subcomando Catalog"),
    }
}

#[test]
fn test_filter_local_repos_against_workspace() {
    let temp_ws = tempdir().unwrap();
    let ws_path = temp_ws.path();

    // Cria apenas a pasta repo1 com .git e origin
    let repo1 = ws_path.join("repo1");
    fs::create_dir_all(&repo1).unwrap();
    let _ = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(&repo1)
        .output();
    let _ = Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            "git@gambi.2lp.in:lumen/repo1.git",
        ])
        .current_dir(&repo1)
        .output();

    let all_remote = vec![
        RepoEntry {
            name: "repo1".to_string(),
            forge: "gambi".to_string(),
            slug: "lumen/repo1".to_string(),
            canonical_url: Some("git@gambi.2lp.in:lumen/repo1.git".to_string()),
            ..Default::default()
        },
        RepoEntry {
            name: "repo2".to_string(),
            forge: "gambi".to_string(),
            slug: "lumen/repo2".to_string(),
            canonical_url: Some("git@gambi.2lp.in:lumen/repo2.git".to_string()),
            ..Default::default()
        },
    ];

    let filtered = gossnab::catalog::filter_local_repos(&all_remote, ws_path);
    assert_eq!(
        filtered.len(),
        1,
        "Apenas repo1 deve ser retornado pois está clonado"
    );
    assert_eq!(filtered[0].name, "repo1");
}

#[test]
fn test_mutation_filter_local_edge_cases() {
    let temp_ws = tempdir().unwrap();
    let ws_path = temp_ws.path();

    // 1. Pasta sem .git (não deve quebrar nem ser considerada)
    let non_git = ws_path.join("non_git_dir");
    fs::create_dir_all(&non_git).unwrap();
    fs::write(non_git.join("notes.txt"), "hello").unwrap();

    // 2. Pasta com .git mas sem remote origin
    let no_origin = ws_path.join("no_origin");
    fs::create_dir_all(&no_origin).unwrap();
    let _ = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(&no_origin)
        .output();

    // 3. Pasta com origin HTTPS, mas catálogo possui canonical_url em formato SSH
    let repo_https = ws_path.join("repo_diff_proto");
    fs::create_dir_all(&repo_https).unwrap();
    let _ = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(&repo_https)
        .output();
    let _ = Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            "https://gambi.2lp.in/lumen/diffproto.git",
        ])
        .current_dir(&repo_https)
        .output();

    let all_remote = vec![
        RepoEntry {
            name: "diffproto".to_string(),
            forge: "gambi".to_string(),
            slug: "lumen/diffproto".to_string(),
            canonical_url: Some("git@gambi.2lp.in:lumen/diffproto.git".to_string()),
            ..Default::default()
        },
        RepoEntry {
            name: "other".to_string(),
            forge: "gambi".to_string(),
            slug: "lumen/other".to_string(),
            canonical_url: Some("git@gambi.2lp.in:lumen/other.git".to_string()),
            ..Default::default()
        },
    ];

    let filtered = gossnab::catalog::filter_local_repos(&all_remote, ws_path);
    assert_eq!(
        filtered.len(),
        1,
        "Deve casar a URN mesmo com protocolos diferentes (HTTPS local vs SSH remoto)"
    );
    assert_eq!(filtered[0].name, "diffproto");
}

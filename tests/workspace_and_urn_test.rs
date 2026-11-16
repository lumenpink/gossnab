use gossnab::config::resolve_workspace_root_with_path;
use gossnab::forges::{parse_repo_urn, RepoUrn};
use std::fs;
use tempfile::tempdir;

#[test]
fn test_urn_parsing_and_no_collision() {
    let gambi = parse_repo_urn("git@gambi.2lp.in:lumen/lalala.git").expect("gambi ssh");
    let codeberg = parse_repo_urn("https://codeberg.org/lumen/lalala.git").expect("codeberg https");
    let github_joao = parse_repo_urn("git@github.com:joao/lalala.git").expect("github joao");

    assert_eq!(
        gambi,
        RepoUrn {
            forge: "gambi".to_string(),
            owner: "lumen".to_string(),
            repo: "lalala".to_string(),
        }
    );
    assert_eq!(gambi.canonical(), "gambi:lumen/lalala");

    assert_eq!(
        codeberg,
        RepoUrn {
            forge: "codeberg".to_string(),
            owner: "lumen".to_string(),
            repo: "lalala".to_string(),
        }
    );
    assert_eq!(codeberg.canonical(), "codeberg:lumen/lalala");

    assert_eq!(
        github_joao,
        RepoUrn {
            forge: "github".to_string(),
            owner: "joao".to_string(),
            repo: "lalala".to_string(),
        }
    );
    assert_eq!(github_joao.canonical(), "github:joao/lalala");

    // Prova de não-colisão entre forjas e donos com mesmo nome de repo
    assert_ne!(gambi.canonical(), codeberg.canonical());
    assert_ne!(gambi.canonical(), github_joao.canonical());
}

#[test]
fn test_workspace_root_convention_and_auto_persist() {
    let temp_dir = tempdir().unwrap();
    let config_path = temp_dir.path().join("config.toml");

    // Cria config apenas com [server]
    fs::write(
        &config_path,
        "[server]\nurl = \"https://gossnab.lohn.in\"\n",
    )
    .unwrap();

    let resolved = resolve_workspace_root_with_path(&config_path).unwrap();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let expected = std::path::PathBuf::from(home).join("src");
    assert_eq!(resolved, expected);

    // Verifica se gravou no config.toml determinismo explícito
    let content = fs::read_to_string(&config_path).unwrap();
    assert!(content.contains("[workspace]"));
    assert!(content.contains("~/src") || content.contains(&expected.to_string_lossy().to_string()));

    // Custom path explicitamente definido
    fs::write(
        &config_path,
        "[server]\nurl = \"https://gossnab.lohn.in\"\n\n[workspace]\nroot = \"/custom/dev/root\"\n",
    )
    .unwrap();
    let resolved_custom = resolve_workspace_root_with_path(&config_path).unwrap();
    assert_eq!(
        resolved_custom,
        std::path::PathBuf::from("/custom/dev/root")
    );
}

#[test]
fn test_mutation_invalid_urls_and_edge_cases() {
    assert!(parse_repo_urn("").is_err());
    assert!(parse_repo_urn("   \t  ").is_err());
    assert!(parse_repo_urn("not-a-valid-url").is_err());
    assert!(parse_repo_urn("https://gambi.2lp.in/only-owner").is_err());
}

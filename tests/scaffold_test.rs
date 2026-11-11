use clap::Parser;
use gossnab::cli::{Cli, Commands};
use gossnab::scaffold::{scaffold_repository, ScaffoldOptions};
use tempfile::tempdir;

#[test]
fn test_scaffold_repository_structure() {
    let dir = tempdir().expect("tempdir");
    let target = dir.path().join("meu-app");

    let opts = ScaffoldOptions {
        name: "meu-app".to_string(),
        lang: "rust".to_string(),
        license: "GPL-3.0".to_string(),
        target_dir: Some(target.clone()),
        profile_url: Some("https://gambi.2lp.in/lumen/gost-profile-lilya".to_string()),
    };

    let path = scaffold_repository(&opts).expect("scaffold must succeed");
    assert_eq!(path, target);

    // Valida arquivos criados
    assert!(
        target.join(".git").exists(),
        "git init deve ter sido executado"
    );
    assert!(
        target.join(".rules/profile.toml").exists(),
        ".rules/profile.toml deve existir"
    );
    assert!(target.join("VERSION").exists(), "VERSION deve existir");
    assert!(target.join("LICENSE").exists(), "LICENSE deve existir");
    assert!(
        target.join(".gitignore").exists(),
        ".gitignore deve existir"
    );
    assert!(
        target.join(".editorconfig").exists(),
        ".editorconfig deve existir"
    );
    assert!(target.join("README.md").exists(), "README.md deve existir");
    assert!(
        target.join("Cargo.toml").exists(),
        "Cargo.toml deve existir"
    );
    assert!(
        target.join("src/lib.rs").exists(),
        "src/lib.rs deve existir"
    );

    let prof = std::fs::read_to_string(target.join(".rules/profile.toml")).unwrap();
    assert!(prof.contains("lilya"));
    assert!(prof.contains("https://gambi.2lp.in/lumen/gost-profile-lilya"));
}

#[test]
fn test_cli_parsing_new_and_init() {
    let cli = Cli::try_parse_from([
        "gossnab",
        "new",
        "projeto-x",
        "-l",
        "python",
        "--license",
        "MIT",
    ])
    .expect("parse new");
    match cli.command {
        Some(Commands::New(n)) => {
            assert_eq!(n.name, "projeto-x");
            assert_eq!(n.lang, "python");
            assert_eq!(n.license, "MIT");
        }
        _ => panic!("Expected Commands::New"),
    }

    // Alias init
    let cli_init = Cli::try_parse_from(["gossnab", "init", "projeto-y"]).expect("parse init");
    match cli_init.command {
        Some(Commands::New(n)) => {
            assert_eq!(n.name, "projeto-y");
            assert_eq!(n.lang, "rust");
            assert_eq!(n.license, "GPL-3.0");
        }
        _ => panic!("Expected Commands::New from alias init"),
    }
}

use std::fs;
use std::path::Path;

#[test]
fn test_gossnabd_binary_file_exists() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let server_bin = repo_root.join("src/bin/gossnabd.rs");
    assert!(
        server_bin.is_file(),
        "CRÍTICO: src/bin/gossnabd.rs deve existir para o daemon do servidor HTTP"
    );
}

#[test]
fn test_cargo_toml_declares_gossnabd() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml = fs::read_to_string(repo_root.join("Cargo.toml")).expect("ler Cargo.toml");
    assert!(
        cargo_toml.contains("name = \"gossnabd\""),
        "CRÍTICO: Cargo.toml deve declarar o binário [[bin]] name = \"gossnabd\""
    );
}

#[test]
fn test_client_cli_does_not_contain_serve_command() {
    // Valida que a CLI do cliente foi purgada do comando serve
    use clap::CommandFactory;
    let cmd = gossnab::cli::Cli::command();
    let subcommands: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .collect();

    assert!(
        !subcommands.contains(&"serve".to_string()),
        "CRÍTICO: Subcomando 'serve' deve ser removido da CLI de cliente (gossnab/gn)"
    );
}

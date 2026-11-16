use clap::Parser;
use gossnab::cli::{Cli, Commands};
use gossnab::config::{resolve_server_url_with_paths, ConfigError};
use std::fs;
use tempfile::tempdir;

#[test]
fn test_fail_fast_when_no_server_is_configured() {
    let temp_dir = tempdir().unwrap();
    let local_cfg = temp_dir.path().join(".gossnab.toml");
    let global_cfg = temp_dir.path().join("config.toml");

    // Sem flag, sem env var, sem arquivos existentes
    let result = resolve_server_url_with_paths(None, None, &local_cfg, &global_cfg);

    assert!(
        result.is_err(),
        "Deve falhar imediatamente (fail-fast) se nenhum servidor estiver configurado"
    );

    let err = result.unwrap_err();
    match err {
        ConfigError::ServerNotConfigured(msg) => {
            assert!(
                msg.contains("Servidor Gossnab não configurado") || msg.contains("GOSSNAB_URL"),
                "Mensagem de erro deve orientar sobre configuração do servidor"
            );
            assert!(
                !msg.contains("lohn.in"),
                "Mensagem de erro não deve conter URLs privadas da infraestrutura"
            );
        }
        _ => panic!("Esperado ConfigError::ServerNotConfigured"),
    }
}

#[test]
fn test_config_resolution_hierarchy() {
    let temp_dir = tempdir().unwrap();
    let local_cfg = temp_dir.path().join(".gossnab.toml");
    let global_cfg = temp_dir.path().join("config.toml");

    // 1. Resolução via arquivo global config.toml
    fs::write(
        &global_cfg,
        "[server]\nurl = \"https://global.example.com\"\n",
    )
    .unwrap();
    let res_global = resolve_server_url_with_paths(None, None, &local_cfg, &global_cfg).unwrap();
    assert_eq!(res_global, "https://global.example.com");

    // 2. Resolução via arquivo local .gossnab.toml (sobrescreve global)
    fs::write(
        &local_cfg,
        "[server]\nurl = \"https://local.example.com\"\n",
    )
    .unwrap();
    let res_local = resolve_server_url_with_paths(None, None, &local_cfg, &global_cfg).unwrap();
    assert_eq!(res_local, "https://local.example.com");

    // 3. Resolução via env var (sobrescreve arquivos)
    let res_env = resolve_server_url_with_paths(
        None,
        Some("https://env.example.com"),
        &local_cfg,
        &global_cfg,
    )
    .unwrap();
    assert_eq!(res_env, "https://env.example.com");

    // 4. Resolução via flag explícita (máxima prioridade)
    let res_flag = resolve_server_url_with_paths(
        Some("https://flag.example.com"),
        Some("https://env.example.com"),
        &local_cfg,
        &global_cfg,
    )
    .unwrap();
    assert_eq!(res_flag, "https://flag.example.com");
}

#[test]
fn test_mutation_whitespace_and_trim_sanitization() {
    let temp_dir = tempdir().unwrap();
    let local_cfg = temp_dir.path().join(".gossnab.toml");
    let global_cfg = temp_dir.path().join("config.toml");

    // Whitespace puro na flag não mascara configuração válida em env
    let res_fallback = resolve_server_url_with_paths(
        Some("   \t  \n "),
        Some("  https://sanitized.example.com  "),
        &local_cfg,
        &global_cfg,
    )
    .unwrap();
    assert_eq!(res_fallback, "https://sanitized.example.com");

    // Whitespace puro em todas as fontes resulta em fail-fast determinístico
    fs::write(&local_cfg, "[server]\nurl = \"   \"\n").unwrap();
    let res_empty = resolve_server_url_with_paths(Some("  "), Some("   "), &local_cfg, &global_cfg);
    assert!(res_empty.is_err());
}

#[test]
fn test_cli_parsing_config_command() {
    let parsed = Cli::try_parse_from(["gn", "config"]);
    assert!(
        parsed.is_ok(),
        "gn config deve ser parseado sem panico de colisão de argumentos"
    );
    match parsed.unwrap().command {
        Some(Commands::Config(_)) => {}
        _ => panic!("Esperado subcomando Config"),
    }

    let parsed_with_server =
        Cli::try_parse_from(["gn", "--server", "https://override.example.com", "config"]);
    assert!(parsed_with_server.is_ok());
    let cli = parsed_with_server.unwrap();
    assert_eq!(cli.server.as_deref(), Some("https://override.example.com"));
}

use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    ServerNotConfigured(String),
    Io(String),
    Parse(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::ServerNotConfigured(msg) => write!(f, "{}", msg),
            ConfigError::Io(e) => write!(f, "Erro de I/O de configuração: {}", e),
            ConfigError::Parse(e) => write!(f, "Erro de parsing de configuração: {}", e),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GossnabConfig {
    pub server: Option<ServerConfig>,
    pub workspace: Option<WorkspaceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkspaceConfig {
    pub root: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ServerConfig {
    pub url: Option<String>,
    pub timeout_secs: Option<u64>,
}

pub fn default_global_config_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("gossnab/config.toml");
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config/gossnab/config.toml");
        }
    }
    PathBuf::from(".config/gossnab/config.toml")
}

pub fn default_local_config_path() -> PathBuf {
    PathBuf::from(".gossnab.toml")
}

pub fn resolve_server_url_with_paths(
    flag_override: Option<&str>,
    env_override: Option<&str>,
    local_path: &Path,
    global_path: &Path,
) -> Result<String, ConfigError> {
    // 1. Flag de linha de comando
    if let Some(flag) = flag_override {
        let trimmed = flag.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    // 2. Variável de ambiente (passada explicitamente ou lida de GOSSNAB_URL / GOSSNAB_SERVER)
    let env_val = match env_override {
        Some(val) => Some(val.to_string()),
        None => env::var("GOSSNAB_URL")
            .ok()
            .or_else(|| env::var("GOSSNAB_SERVER").ok()),
    };

    if let Some(val) = env_val {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    // 3. Arquivo local (.gossnab.toml)
    if local_path.exists() {
        if let Ok(content) = fs::read_to_string(local_path) {
            if let Ok(cfg) = toml::from_str::<GossnabConfig>(&content) {
                if let Some(server) = cfg.server {
                    if let Some(url) = server.url {
                        let trimmed = url.trim();
                        if !trimmed.is_empty() {
                            return Ok(trimmed.to_string());
                        }
                    }
                }
            }
        }
    }

    // 4. Arquivo global (~/.config/gossnab/config.toml)
    if global_path.exists() {
        if let Ok(content) = fs::read_to_string(global_path) {
            if let Ok(cfg) = toml::from_str::<GossnabConfig>(&content) {
                if let Some(server) = cfg.server {
                    if let Some(url) = server.url {
                        let trimmed = url.trim();
                        if !trimmed.is_empty() {
                            return Ok(trimmed.to_string());
                        }
                    }
                }
            }
        }
    }

    // 5. Fail-Fast Estrito: Nenhuma URL configurada
    Err(ConfigError::ServerNotConfigured(
        "Servidor Gossnab não configurado. Defina a variável de ambiente GOSSNAB_URL ou configure ~/.config/gossnab/config.toml com [server] url = \"https://...\"".to_string()
    ))
}

pub fn resolve_server_url(flag_override: Option<&str>) -> Result<String, ConfigError> {
    let local = default_local_config_path();
    let global = default_global_config_path();
    resolve_server_url_with_paths(flag_override, None, &local, &global)
}

pub fn resolve_workspace_root() -> Result<PathBuf, ConfigError> {
    let global_path = default_global_config_path();
    resolve_workspace_root_with_path(&global_path)
}

pub fn resolve_workspace_root_with_path(config_path: &Path) -> Result<PathBuf, ConfigError> {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let default_root_expanded = PathBuf::from(&home).join("src");

    let mut cfg = if config_path.exists() {
        let content =
            fs::read_to_string(config_path).map_err(|e| ConfigError::Io(e.to_string()))?;
        toml::from_str::<GossnabConfig>(&content).unwrap_or_default()
    } else {
        GossnabConfig::default()
    };

    let existing_root = cfg
        .workspace
        .as_ref()
        .and_then(|w| w.root.as_ref())
        .cloned();

    match existing_root {
        Some(r) if !r.trim().is_empty() => {
            let trimmed = r.trim();
            let expanded = if trimmed == "~/src" || trimmed.starts_with("~/") {
                PathBuf::from(&home).join(&trimmed[2..])
            } else {
                PathBuf::from(trimmed)
            };
            Ok(expanded)
        }
        _ => {
            // Assume padrão e persiste no arquivo
            if cfg.workspace.is_none() {
                cfg.workspace = Some(WorkspaceConfig {
                    root: Some("~/src".to_string()),
                });
            } else if let Some(ref mut w) = cfg.workspace {
                w.root = Some("~/src".to_string());
            }

            if let Some(parent) = config_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(toml_str) = toml::to_string_pretty(&cfg) {
                let _ = fs::write(config_path, toml_str);
            }

            Ok(default_root_expanded)
        }
    }
}

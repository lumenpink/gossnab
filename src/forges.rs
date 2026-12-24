//! Git Forge API client and remote URL detector (Codeberg, Forgejo, GitHub, GitLab).
//! Pure Rust standalone HTTPS via `ureq`.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeSoftware {
    Forgejo,
    GitHub,
    GitLab,
}

impl std::fmt::Display for ForgeSoftware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forgejo => write!(f, "Forgejo"),
            Self::GitHub => write!(f, "GitHub"),
            Self::GitLab => write!(f, "GitLab"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeType {
    Codeberg,
    Tildegit,
    Forgejo,
    GitHub,
    GitLab,
}

impl ForgeType {
    pub fn software(&self) -> ForgeSoftware {
        match self {
            Self::Codeberg | Self::Tildegit | Self::Forgejo => ForgeSoftware::Forgejo,
            Self::GitHub => ForgeSoftware::GitHub,
            Self::GitLab => ForgeSoftware::GitLab,
        }
    }

    pub fn default_host(&self) -> &'static str {
        match self {
            Self::Codeberg => "codeberg.org",
            Self::Tildegit => "tildegit.org",
            Self::Forgejo => "gambi.2lp.in",
            Self::GitHub => "github.com",
            Self::GitLab => "gitlab.com",
        }
    }
}

impl std::fmt::Display for ForgeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Codeberg => write!(f, "Codeberg"),
            Self::Tildegit => write!(f, "TildeGit"),
            Self::Forgejo => write!(f, "Forgejo"),
            Self::GitHub => write!(f, "GitHub"),
            Self::GitLab => write!(f, "GitLab"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoForgeInfo {
    pub provider: ForgeType,
    pub host: String,
    pub owner: String,
    pub repo: String,
}

impl RepoForgeInfo {
    pub fn new(provider: ForgeType, host: String, owner: String, repo: String) -> Self {
        Self {
            provider,
            host,
            owner,
            repo,
        }
    }

    pub fn forge_name(&self) -> &str {
        match self.provider {
            ForgeType::Codeberg => "Codeberg",
            ForgeType::Tildegit => "TildeGit",
            ForgeType::GitHub => "GitHub",
            ForgeType::GitLab => "GitLab",
            ForgeType::Forgejo => {
                if self.host.contains("gambi.2lp.in") || self.host.contains("git.2lp.in") {
                    "Gambi"
                } else {
                    "Forgejo"
                }
            }
        }
    }

    pub fn repo_url(&self) -> String {
        format!("https://{}/{}/{}", self.host, self.owner, self.repo)
    }

    pub fn api_base_url(&self) -> String {
        match self.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!("https://{}/api/v1", self.host)
            }
            ForgeType::GitHub => "https://api.github.com".to_string(),
            ForgeType::GitLab => format!("https://{}/api/v4", self.host),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeIssue {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub html_url: String,
    pub body: String,
    pub labels: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub comments: Vec<ForgeComment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoUrn {
    pub forge: String,
    pub owner: String,
    pub repo: String,
}

impl RepoUrn {
    pub fn canonical(&self) -> String {
        format!("{}:{}/{}", self.forge, self.owner, self.repo)
    }
}

pub fn parse_repo_urn(input: &str) -> Result<RepoUrn, String> {
    if let Some((forge, rest)) = input.split_once(':') {
        if !forge.contains('/') && !forge.contains('@') {
            if let Some((owner, repo)) = rest.split_once('/') {
                if !owner.is_empty() && !repo.is_empty() {
                    return Ok(RepoUrn {
                        forge: forge.to_lowercase(),
                        owner: owner.to_string(),
                        repo: repo.trim_end_matches(".git").to_string(),
                    });
                }
            }
        }
    }
    let info = parse_remote_url(input)
        .ok_or_else(|| format!("URL remota ou URN inválida: '{}'", input))?;
    let forge = info.forge_name().to_ascii_lowercase();
    Ok(RepoUrn {
        forge,
        owner: info.owner,
        repo: info.repo,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeComment {
    pub id: u64,
    pub author: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Parses git remote URL into provider, host, owner, and repo
pub fn parse_remote_url(url: &str) -> Option<RepoForgeInfo> {
    let clean = url.trim();
    if clean.is_empty() {
        return None;
    }

    let clean_lower = clean.to_ascii_lowercase();
    let (host, path) = if clean_lower.starts_with("git@") {
        let stripped = &clean[4..];
        if let Some((h, p)) = stripped.split_once(':') {
            (h, p)
        } else if let Some((h, p)) = stripped.split_once('/') {
            (h, p)
        } else {
            return None;
        }
    } else if clean_lower.starts_with("ssh://") {
        let stripped = &clean[6..];
        let without_user = if let Some((_, rest)) = stripped.split_once('@') {
            rest
        } else {
            stripped
        };
        let (h_port, p) = without_user.split_once('/')?;
        let host = if let Some((h, _)) = h_port.split_once(':') {
            h
        } else {
            h_port
        };
        (host, p)
    } else {
        let stripped = if clean_lower.starts_with("https://") {
            &clean[8..]
        } else if clean_lower.starts_with("http://") {
            &clean[7..]
        } else {
            return None;
        };
        let without_user = if let Some((_, rest)) = stripped.split_once('@') {
            rest
        } else {
            stripped
        };
        without_user.split_once('/')?
    };

    let clean_path = path.trim_start_matches('/').trim_end_matches(".git");
    let parts: Vec<&str> = clean_path.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }

    let owner = parts[0].to_string();
    let repo = parts[1..].join("/");

    let host_lower = host.to_ascii_lowercase();
    let provider = if host_lower.contains("codeberg.org") {
        ForgeType::Codeberg
    } else if host_lower.contains("tildegit.org") {
        ForgeType::Tildegit
    } else if host_lower.contains("github.com") {
        ForgeType::GitHub
    } else if host_lower.contains("gitlab") || host_lower.contains("framagit") {
        ForgeType::GitLab
    } else {
        ForgeType::Forgejo
    };

    Some(RepoForgeInfo::new(provider, host.to_string(), owner, repo))
}

/// Detects the remote forge and coordinates from the git repository working dir
pub fn detect_forge_from_dir(root: &Path) -> Result<RepoForgeInfo, String> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("Failed to run 'git remote get-url origin': {}", e))?;

    if !output.status.success() {
        return Err("No 'origin' remote found in repository".to_string());
    }

    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    parse_remote_url(&url).ok_or_else(|| format!("Could not parse remote URL '{}'", url))
}

pub fn host_to_token_env_var(host: &str) -> String {
    let upper = host.to_ascii_uppercase();
    let sanitized: String = upper
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{}_TOKEN", sanitized)
}

/// Reads `KEY=value` from `~/.env`, mirroring the Maestro (cccp) config
/// hierarchy, so both tools resolve forge tokens from the same place.
fn token_from_home_env(var: &str) -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let content = std::fs::read_to_string(std::path::Path::new(&home).join(".env")).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == var {
                let value = value.trim().trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

pub fn resolve_token_for_host(host: &str, provider: ForgeType) -> Option<String> {
    let host_var = host_to_token_env_var(host);
    if let Ok(tok) = std::env::var(&host_var) {
        if !tok.trim().is_empty() {
            return Some(tok.trim().to_string());
        }
    }

    if let Some(tok) = token_from_home_env(&host_var) {
        return Some(tok);
    }

    match provider {
        ForgeType::Codeberg => {
            for var in &["CODEBERG_TOKEN", "TEA_TOKEN"] {
                if let Ok(tok) = std::env::var(var) {
                    if !tok.trim().is_empty() {
                        return Some(tok.trim().to_string());
                    }
                }
            }
        }
        ForgeType::Tildegit => {
            for var in &["TILDEGIT_TOKEN", "TEA_TOKEN"] {
                if let Ok(tok) = std::env::var(var) {
                    if !tok.trim().is_empty() {
                        return Some(tok.trim().to_string());
                    }
                }
            }
        }
        ForgeType::Forgejo => {
            for var in &["FORGEJO_TOKEN", "GITEA_TOKEN", "TEA_TOKEN"] {
                if let Ok(tok) = std::env::var(var) {
                    if !tok.trim().is_empty() {
                        return Some(tok.trim().to_string());
                    }
                }
            }
        }
        ForgeType::GitHub => {
            for var in &["GITHUB_TOKEN", "GH_TOKEN"] {
                if let Ok(tok) = std::env::var(var) {
                    if !tok.trim().is_empty() {
                        return Some(tok.trim().to_string());
                    }
                }
            }
        }
        ForgeType::GitLab => {
            for var in &["GITLAB_TOKEN", "GL_TOKEN"] {
                if let Ok(tok) = std::env::var(var) {
                    if !tok.trim().is_empty() {
                        return Some(tok.trim().to_string());
                    }
                }
            }
        }
    }

    load_token_from_tea_config(host)
}

pub fn load_token_from_tea_config(host: &str) -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let config_path = Path::new(&home).join(".config/tea/config.yml");
    let content = std::fs::read_to_string(config_path).ok()?;
    parse_tea_token_from_yaml(&content, host)
}

pub fn parse_tea_token_from_yaml(yaml: &str, target_host: &str) -> Option<String> {
    let parsed: serde_yaml::Value = serde_yaml::from_str(yaml).ok()?;
    let logins = parsed.get("logins")?.as_sequence()?;
    for login in logins {
        let url_str = login.get("url").and_then(|u| u.as_str()).unwrap_or("");
        let name_str = login.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if url_str.contains(target_host) || name_str.eq_ignore_ascii_case(target_host) {
            if let Some(token) = login.get("token").and_then(|t| t.as_str()) {
                return Some(token.to_string());
            }
        }
    }
    None
}

/// TLS configuration for outbound HTTPS: verify against the platform
/// certificate store (system store / `SSL_CERT_FILE`), not only the
/// bundled webpki roots, so environments behind a TLS-intercepting
/// egress proxy with a locally installed CA work like `curl`/`git`.
/// Verification stays strict; there is no insecure fallback.
pub(crate) fn forge_tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

pub struct ForgeClient {
    agent: ureq::Agent,
}

impl Default for ForgeClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ForgeClient {
    pub fn new() -> Self {
        Self::with_timeout(std::time::Duration::from_secs(10))
    }

    pub fn with_timeout(timeout: std::time::Duration) -> Self {
        let config = ureq::config::Config::builder()
            .timeout_global(Some(timeout))
            .tls_config(forge_tls_config())
            .build();
        let agent = ureq::Agent::new_with_config(config);
        Self { agent }
    }

    pub fn fetch_issues(
        &self,
        info: &RepoForgeInfo,
        state: &str,
        limit: usize,
    ) -> Result<Vec<ForgeIssue>, String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                let s = if state == "all" {
                    "all"
                } else if state == "closed" {
                    "closed"
                } else {
                    "open"
                };
                format!(
                    "https://{}/api/v1/repos/{}/{}/issues?state={}&type=issues&limit={}",
                    info.host, info.owner, info.repo, s, limit
                )
            }
            ForgeType::GitHub => {
                let s = if state == "all" {
                    "all"
                } else if state == "closed" {
                    "closed"
                } else {
                    "open"
                };
                format!(
                    "https://api.github.com/repos/{}/{}/issues?state={}&per_page={}",
                    info.owner, info.repo, s, limit
                )
            }
            ForgeType::GitLab => {
                let s = if state == "all" {
                    "all"
                } else if state == "closed" {
                    "closed"
                } else {
                    "opened"
                };
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/issues?state={}&per_page={}",
                    info.host, enc_path, s, limit
                )
            }
        };

        let mut req = self
            .agent
            .get(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(&info.host, info.provider) {
            match info.provider {
                ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitHub => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitLab => {
                    req = req.header("PRIVATE-TOKEN", &token);
                }
            }
        }

        let resp = req
            .call()
            .map_err(|e| format!("Failed to fetch issues from {}: {}", api_url, e))?;

        let body_str = resp
            .into_body()
            .read_to_string()
            .map_err(|e| format!("Failed to read issues response: {}", e))?;

        let val: serde_json::Value = serde_json::from_str(&body_str)
            .map_err(|e| format!("Failed to parse issues JSON: {}", e))?;

        parse_issues_json(&val, info.provider)
    }

    pub fn fetch_pull_requests(
        &self,
        info: &RepoForgeInfo,
        state: &str,
        limit: usize,
    ) -> Result<Vec<ForgeIssue>, String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                let s = match state {
                    "all" => "all",
                    "closed" => "closed",
                    _ => "open",
                };
                format!(
                    "https://{}/api/v1/repos/{}/{}/pulls?state={}&limit={}",
                    info.host, info.owner, info.repo, s, limit
                )
            }
            ForgeType::GitHub => {
                let s = match state {
                    "all" => "all",
                    "closed" => "closed",
                    _ => "open",
                };
                format!(
                    "https://api.github.com/repos/{}/{}/pulls?state={}&per_page={}",
                    info.owner, info.repo, s, limit
                )
            }
            ForgeType::GitLab => {
                let s = match state {
                    "all" => "all",
                    "closed" => "closed",
                    _ => "opened",
                };
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/merge_requests?state={}&per_page={}",
                    info.host, enc_path, s, limit
                )
            }
        };

        let mut req = self
            .agent
            .get(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(&info.host, info.provider) {
            match info.provider {
                ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitHub => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitLab => {
                    req = req.header("PRIVATE-TOKEN", &token);
                }
            }
        }

        let resp = req
            .call()
            .map_err(|e| format!("Failed to fetch pull requests from {}: {}", api_url, e))?;

        let body_str = resp
            .into_body()
            .read_to_string()
            .map_err(|e| format!("Failed to read pull requests response: {}", e))?;

        let val: serde_json::Value = serde_json::from_str(&body_str)
            .map_err(|e| format!("Failed to parse pull requests JSON: {}", e))?;

        parse_pull_requests_json(&val, info.provider)
    }

    pub fn fetch_single_issue(
        &self,
        info: &RepoForgeInfo,
        issue_number: u64,
    ) -> Result<ForgeIssue, String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/issues/{}",
                    info.host, info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/issues/{}",
                    info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/issues/{}",
                    info.host, enc_path, issue_number
                )
            }
        };

        let mut req = self
            .agent
            .get(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(&info.host, info.provider) {
            match info.provider {
                ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitHub => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitLab => {
                    req = req.header("PRIVATE-TOKEN", &token);
                }
            }
        }

        let resp = req.call().map_err(|e| {
            format!(
                "Failed to fetch issue #{} from {}: {}",
                issue_number, api_url, e
            )
        })?;

        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Failed to parse issue JSON: {}", e))?;

        parse_single_issue_json(&body).ok_or_else(|| "Failed to parse issue details".to_string())
    }

    pub fn create_repository(
        &self,
        host: &str,
        provider: ForgeType,
        owner: &str,
        name: &str,
        description: &str,
        private: bool,
    ) -> Result<String, String> {
        let token = resolve_token_for_host(host, provider).ok_or_else(|| {
            format!(
                "Authentication token required to create repository on {}",
                host
            )
        })?;

        let api_url = match provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!("https://{}/api/v1/user/repos", host)
            }
            ForgeType::GitHub => "https://api.github.com/user/repos".to_string(),
            ForgeType::GitLab => format!("https://{}/api/v4/projects", host),
        };

        let payload = build_create_repo_payload(name, description, private);

        let mut req = self
            .agent
            .post(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");

        match provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitHub => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitLab => {
                req = req.header("PRIVATE-TOKEN", &token);
            }
        }

        let resp = req.send_json(payload).map_err(|e| {
            format!(
                "Failed to create repository '{}/{}' on {}: {}",
                owner, name, host, e
            )
        })?;

        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Failed to parse repository creation response: {}", e))?;

        let ssh_url = body
            .get("ssh_url")
            .or_else(|| body.get("ssh_url_to_repo"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| build_ssh_remote_url(host, owner, name));

        Ok(ssh_url)
    }

    pub fn create_issue(
        &self,
        info: &RepoForgeInfo,
        title: &str,
        body: &str,
        labels: &[String],
    ) -> Result<ForgeIssue, String> {
        let token = resolve_token_for_host(&info.host, info.provider).ok_or_else(|| {
            format!(
                "Authentication token required to create issue on {}",
                info.host
            )
        })?;

        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/issues",
                    info.host, info.owner, info.repo
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/issues",
                    info.owner, info.repo
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!("https://{}/api/v4/projects/{}/issues", info.host, enc_path)
            }
        };

        let payload = build_create_issue_payload(info.provider, title, body, labels);

        let mut req = self
            .agent
            .post(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");

        match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitHub => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitLab => {
                req = req.header("PRIVATE-TOKEN", &token);
            }
        }

        let resp = req
            .send_json(payload)
            .map_err(|e| format!("Failed to create issue on {}: {}", api_url, e))?;

        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Failed to parse created issue response: {}", e))?;

        parse_single_issue_json(&body).ok_or_else(|| "Failed to parse issue output".to_string())
    }

    pub fn close_issue(&self, info: &RepoForgeInfo, issue_number: u64) -> Result<(), String> {
        let token = resolve_token_for_host(&info.host, info.provider).ok_or_else(|| {
            format!(
                "Authentication token required to close issue on {}",
                info.host
            )
        })?;

        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/issues/{}",
                    info.host, info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/issues/{}",
                    info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/issues/{}",
                    info.host, enc_path, issue_number
                )
            }
        };

        let payload = match info.provider {
            ForgeType::GitLab => serde_json::json!({ "state_event": "close" }),
            _ => serde_json::json!({ "state": "closed" }),
        };

        let mut req = self
            .agent
            .patch(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");

        match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitHub => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitLab => {
                req = req.header("PRIVATE-TOKEN", &token);
            }
        }

        req.send_json(payload).map_err(|e| {
            format!(
                "Failed to close issue #{} on {}: {}",
                issue_number, api_url, e
            )
        })?;

        Ok(())
    }

    pub fn create_comment(
        &self,
        info: &RepoForgeInfo,
        issue_number: u64,
        body: &str,
    ) -> Result<(), String> {
        let token = resolve_token_for_host(&info.host, info.provider)
            .ok_or_else(|| format!("Authentication token required to comment on {}", info.host))?;

        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/issues/{}/comments",
                    info.host, info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/issues/{}/comments",
                    info.owner, info.repo, issue_number
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/issues/{}/notes",
                    info.host, enc_path, issue_number
                )
            }
        };

        let payload = serde_json::json!({ "body": body });

        let mut req = self
            .agent
            .post(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");

        match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitHub => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitLab => {
                req = req.header("PRIVATE-TOKEN", &token);
            }
        }

        req.send_json(payload).map_err(|e| {
            format!(
                "Failed to post comment to #{} on {}: {}",
                issue_number, api_url, e
            )
        })?;

        Ok(())
    }

    pub fn register_repo_webhook(
        &self,
        info: &RepoForgeInfo,
        target_url: &str,
    ) -> Result<String, String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/hooks",
                    info.host, info.owner, info.repo
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/hooks",
                    info.owner, info.repo
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!("https://{}/api/v4/projects/{}/hooks", info.host, enc_path)
            }
        };

        let token = resolve_token_for_host(&info.host, info.provider).ok_or_else(|| {
            format!(
                "Token de autenticação não configurado para forja '{}' (defina GITEA_TOKEN, FORGEJO_TOKEN ou GAMBI_TOKEN)",
                info.host
            )
        })?;

        let payload = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                serde_json::json!({
                    "type": "forgejo",
                    "config": {
                        "url": target_url,
                        "content_type": "json"
                    },
                    "events": [
                        "push",
                        "pull_request",
                        "issues",
                        "issue_comment",
                        "release",
                        "package"
                    ],
                    "active": true
                })
            }
            ForgeType::GitHub => {
                serde_json::json!({
                    "name": "web",
                    "active": true,
                    "events": [
                        "push",
                        "pull_request",
                        "issues",
                        "issue_comment",
                        "release"
                    ],
                    "config": {
                        "url": target_url,
                        "content_type": "json"
                    }
                })
            }
            ForgeType::GitLab => {
                serde_json::json!({
                    "url": target_url,
                    "push_events": true,
                    "issues_events": true,
                    "merge_requests_events": true,
                    "tag_push_events": true,
                    "releases_events": true
                })
            }
        };

        let mut req = self
            .agent
            .post(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");

        match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitHub => {
                req = req.header("Authorization", &format!("Bearer {}", token));
            }
            ForgeType::GitLab => {
                req = req.header("PRIVATE-TOKEN", &token);
            }
        }

        let resp = match req.send_json(&payload) {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(409)) => {
                return Ok(format!(
                    "Webhook já registrado na forja em '{}'",
                    target_url
                ));
            }
            Err(e) => return Err(format!("Falha na requisição para '{}': {}", api_url, e)),
        };

        let status = resp.status().as_u16();
        if status == 201 || status == 200 {
            Ok(format!(
                "Webhook criado com sucesso na forja (HTTP {})",
                status
            ))
        } else if status == 409 {
            Ok(format!(
                "Webhook já registrado na forja em '{}'",
                target_url
            ))
        } else {
            Err(format!("Forja retornou status HTTP inexperado: {}", status))
        }
    }

    pub fn fetch_actions_runs(
        &self,
        info: &RepoForgeInfo,
        limit: usize,
    ) -> Result<Vec<ForgeActionRun>, String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/actions/runs?limit={}",
                    info.host, info.owner, info.repo, limit
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/actions/runs?per_page={}",
                    info.owner, info.repo, limit
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/pipelines?per_page={}",
                    info.host, enc_path, limit
                )
            }
        };

        let mut req = self
            .agent
            .get(&api_url)
            .header("User-Agent", "gossnab/1.0.0")
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(&info.host, info.provider) {
            match info.provider {
                ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitHub => {
                    req = req.header("Authorization", &format!("Bearer {}", token));
                }
                ForgeType::GitLab => {
                    req = req.header("PRIVATE-TOKEN", &token);
                }
            }
        }

        let resp = req
            .call()
            .map_err(|e| format!("Failed to fetch actions runs from {}: {}", api_url, e))?;

        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Failed to parse actions runs JSON: {}", e))?;

        Ok(parse_action_runs_json(&body))
    }

    pub fn cancel_action_run(&self, info: &RepoForgeInfo, run_id: u64) -> Result<(), String> {
        let api_url = match info.provider {
            ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                format!(
                    "https://{}/api/v1/repos/{}/{}/actions/runs/{}/cancel",
                    info.host, info.owner, info.repo, run_id
                )
            }
            ForgeType::GitHub => {
                format!(
                    "https://api.github.com/repos/{}/{}/actions/runs/{}/cancel",
                    info.owner, info.repo, run_id
                )
            }
            ForgeType::GitLab => {
                let enc_path = format!("{}%2F{}", info.owner, info.repo);
                format!(
                    "https://{}/api/v4/projects/{}/pipelines/{}/cancel",
                    info.host, enc_path, run_id
                )
            }
        };

        let mut req = self
            .agent
            .post(&api_url)
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(&info.host, info.provider) {
            match info.provider {
                ForgeType::GitHub => {
                    req = req
                        .header("Authorization", format!("Bearer {}", token))
                        .header("User-Agent", "gossnab/0.1.0");
                }
                ForgeType::GitLab => {
                    req = req.header("PRIVATE-TOKEN", token);
                }
                ForgeType::Codeberg | ForgeType::Tildegit | ForgeType::Forgejo => {
                    req = req.header("Authorization", format!("Bearer {}", token));
                }
            }
        }

        let resp = req
            .send_empty()
            .map_err(|e| format!("Failed to send cancel request to {}: {}", api_url, e))?;

        let status = resp.status().as_u16();
        // 200 (OK), 202 (Accepted - GitHub), 204 (No Content - Forgejo), 404/409 (Já finalizado ou não encontrado)
        if status == 200 || status == 202 || status == 204 || status == 404 || status == 409 {
            Ok(())
        } else {
            Err(format!(
                "Falha ao cancelar run {} em {}: status HTTP {}",
                run_id, api_url, status
            ))
        }
    }

    pub fn fetch_packages(
        &self,
        host: &str,
        owner: &str,
        limit: usize,
    ) -> Result<Vec<ForgePackageItem>, String> {
        let api_url = format!("https://{}/api/v1/packages/{}?limit={}", host, owner, limit);
        let mut req = self
            .agent
            .get(&api_url)
            .header("Accept", "application/json");

        if let Some(token) = resolve_token_for_host(host, ForgeType::Forgejo) {
            req = req.header("Authorization", format!("Bearer {}", token));
        }

        let resp = req
            .call()
            .map_err(|e| format!("Falha ao consultar pacotes em {}: {}", api_url, e))?;

        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao analisar JSON de pacotes: {}", e))?;

        let mut items = Vec::new();
        if let Some(arr) = body.as_array() {
            for item in arr {
                let id = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                let name = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let version = item
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let pkg_type = item
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("generic")
                    .to_string();
                let html_url = item
                    .get("html_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let created_at = item
                    .get("created_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                if !name.is_empty() && !version.is_empty() {
                    items.push(ForgePackageItem {
                        id,
                        name,
                        version,
                        pkg_type,
                        html_url,
                        created_at,
                    });
                }
            }
        }

        Ok(items)
    }

    /// Lista os nomes dos arquivos de uma versão de pacote na forja
    /// (Ticket #103) — o mesmo endpoint que o Kombinat usa para listar
    /// o pacote antes do delivery.
    pub fn fetch_package_files(
        &self,
        host: &str,
        owner: &str,
        pkg_type: &str,
        name: &str,
        version: &str,
    ) -> Result<Vec<String>, String> {
        let encoded_ver = version.replace('+', "%2B");
        let api_url = format!(
            "https://{}/api/v1/packages/{}/{}/{}/{}/files",
            host, owner, pkg_type, name, encoded_ver
        );
        let mut req = self
            .agent
            .get(&api_url)
            .header("Accept", "application/json");
        if let Some(token) = resolve_token_for_host(host, ForgeType::Forgejo) {
            req = req.header("Authorization", format!("Bearer {}", token));
        }
        let resp = req
            .call()
            .map_err(|e| format!("Falha ao listar arquivos do pacote em {}: {}", api_url, e))?;
        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao analisar JSON de arquivos do pacote: {}", e))?;
        let mut files = Vec::new();
        if let Some(arr) = body.as_array() {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    if !name.is_empty() {
                        files.push(name.to_string());
                    }
                }
            }
        }
        Ok(files)
    }

    /// Lê o arquivo `VERSION` da branch `main` e o timestamp do commit
    /// mais recente na `main` na forja Forgejo (Ticket #135).
    /// Retorna `Ok(None)` quando o repositório não possui `VERSION` na raiz (HTTP 404).
    pub fn fetch_repo_main_version(
        &self,
        host: &str,
        owner: &str,
        repo: &str,
    ) -> Result<Option<(String, i64)>, String> {
        let raw_url = format!(
            "https://{}/api/v1/repos/{}/{}/raw/VERSION?ref=main",
            host, owner, repo
        );
        let mut req = self.agent.get(&raw_url);
        if let Some(token) = resolve_token_for_host(host, ForgeType::Forgejo) {
            req = req.header("Authorization", format!("Bearer {}", token));
        }
        let version = match req.call() {
            Ok(resp) => resp
                .into_body()
                .read_to_string()
                .map_err(|e| format!("Falha ao ler VERSION em {}: {}", raw_url, e))?
                .trim()
                .to_string(),
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(e) => {
                return Err(format!(
                    "Falha ao consultar VERSION em {}/{}: {}",
                    owner, repo, e
                ))
            }
        };
        if version.is_empty() {
            return Ok(None);
        }

        let branch_url = format!(
            "https://{}/api/v1/repos/{}/{}/branches/main",
            host, owner, repo
        );
        let mut breq = self
            .agent
            .get(&branch_url)
            .header("Accept", "application/json");
        if let Some(token) = resolve_token_for_host(host, ForgeType::Forgejo) {
            breq = breq.header("Authorization", format!("Bearer {}", token));
        }
        let bresp = breq.call().map_err(|e| {
            format!(
                "Falha ao consultar branch main em {}/{}: {}",
                owner, repo, e
            )
        })?;
        let body: serde_json::Value = bresp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao analisar JSON da branch main: {}", e))?;
        let ts_str = body
            .get("commit")
            .and_then(|c| c.get("timestamp"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| format!("Branch main de {}/{} sem commit.timestamp", owner, repo))?;
        let commit_unix = chrono::DateTime::parse_from_rfc3339(ts_str)
            .map_err(|e| format!("Timestamp inválido em {}/{}: {}", owner, repo, e))?
            .timestamp();

        Ok(Some((version, commit_unix)))
    }

    /// Busca o catálogo público da Banca (Ticket #103) e devolve as
    /// entradas com o nome do arquivo entregue extraído da URL.
    pub fn fetch_banca_catalog(&self, catalog_url: &str) -> Result<Vec<BancaCatalogEntry>, String> {
        let resp = self
            .agent
            .get(catalog_url)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| {
                format!(
                    "Falha ao consultar catálogo da Banca em {}: {}",
                    catalog_url, e
                )
            })?;
        let body: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao analisar JSON do catálogo da Banca: {}", e))?;
        let mut entries = Vec::new();
        if let Some(arr) = body.get("entries").and_then(|v| v.as_array()) {
            for item in arr {
                let app = item
                    .get("app")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let version = item
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let file_name = url
                    .rsplit('/')
                    .next()
                    .unwrap_or("")
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .to_string();
                let platform = item
                    .get("platform")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !app.is_empty() && !version.is_empty() && !file_name.is_empty() {
                    entries.push(BancaCatalogEntry {
                        app,
                        version,
                        file_name,
                        platform,
                    });
                }
            }
        }
        Ok(entries)
    }

    /// Remove uma versão específica de um pacote na forja (GC/retenção de versões nightly obsoletas)
    pub fn delete_package(
        &self,
        host: &str,
        owner: &str,
        pkg_type: &str,
        name: &str,
        version: &str,
    ) -> Result<(), String> {
        let encoded_ver = version.replace('+', "%2B");
        let api_url = format!(
            "https://{}/api/v1/packages/{}/{}/{}/{}",
            host, owner, pkg_type, name, encoded_ver
        );
        let mut req = self.agent.delete(&api_url);
        if let Some(token) = resolve_token_for_host(host, ForgeType::Forgejo) {
            req = req.header("Authorization", format!("Bearer {}", token));
        }

        let resp = req
            .call()
            .map_err(|e| format!("Falha ao remover pacote {}: {}", api_url, e))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) || status == 404 {
            Ok(())
        } else {
            Err(format!(
                "Falha HTTP {} ao remover pacote {}",
                status, api_url
            ))
        }
    }
}

pub fn parse_single_issue_json(item: &serde_json::Value) -> Option<ForgeIssue> {
    let number = item
        .get("number")
        .or_else(|| item.get("iid"))
        .and_then(|v| v.as_u64())?;

    let title = item
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let state = item
        .get("state")
        .and_then(|v| v.as_str())
        .unwrap_or("open")
        .to_string();

    let html_url = item
        .get("html_url")
        .or_else(|| item.get("web_url"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let body = item
        .get("body")
        .or_else(|| item.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut labels = Vec::new();
    if let Some(lbls) = item.get("labels").and_then(|l| l.as_array()) {
        for lbl in lbls {
            if let Some(name) = lbl.get("name").and_then(|n| n.as_str()) {
                labels.push(name.to_string());
            } else if let Some(s) = lbl.as_str() {
                labels.push(s.to_string());
            }
        }
    }

    let created_at = item
        .get("created_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let updated_at = item
        .get("updated_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let closed_at = item
        .get("closed_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Some(ForgeIssue {
        number,
        title,
        state,
        html_url,
        body,
        labels,
        created_at,
        updated_at,
        closed_at,
        comments: Vec::new(),
    })
}

pub fn build_create_repo_payload(
    name: &str,
    description: &str,
    private: bool,
) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "description": description,
        "private": private,
        "auto_init": false,
    })
}

pub fn build_ssh_remote_url(host: &str, owner: &str, name: &str) -> String {
    format!("git@{}:{}/{}.git", host, owner, name)
}

pub fn build_create_issue_payload(
    provider: ForgeType,
    title: &str,
    body: &str,
    labels: &[String],
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(
        "title".to_string(),
        serde_json::Value::String(title.to_string()),
    );
    map.insert(
        "body".to_string(),
        serde_json::Value::String(body.to_string()),
    );

    if !labels.is_empty() {
        match provider {
            ForgeType::Forgejo | ForgeType::Codeberg | ForgeType::Tildegit => {
                // Forgejo API espera array de IDs numericos em POST /issues; strings disparam HTTP 422.
                let ids: Vec<serde_json::Value> = labels
                    .iter()
                    .filter_map(|s| s.trim().parse::<u64>().ok())
                    .map(|n| serde_json::Value::Number(n.into()))
                    .collect();
                if !ids.is_empty() {
                    map.insert("labels".to_string(), serde_json::Value::Array(ids));
                }
            }
            ForgeType::GitHub | ForgeType::GitLab => {
                let strs: Vec<serde_json::Value> = labels
                    .iter()
                    .map(|s| serde_json::Value::String(s.clone()))
                    .collect();
                map.insert("labels".to_string(), serde_json::Value::Array(strs));
            }
        }
    }

    serde_json::Value::Object(map)
}

pub fn parse_issues_json(
    val: &serde_json::Value,
    _provider: ForgeType,
) -> Result<Vec<ForgeIssue>, String> {
    let arr = val
        .as_array()
        .ok_or_else(|| "Expected JSON array of issues".to_string())?;

    let mut issues = Vec::new();
    for item in arr {
        // Ignora Pull Requests quando o campo `pull_request` esta presente e nao e null (Forgejo envia null para issues).
        if item.get("pull_request").is_some_and(|v| !v.is_null()) {
            continue;
        }
        if let Some(issue) = parse_single_issue_json(item) {
            issues.push(issue);
        }
    }
    Ok(issues)
}

pub fn parse_pull_requests_json(
    val: &serde_json::Value,
    _provider: ForgeType,
) -> Result<Vec<ForgeIssue>, String> {
    let arr = val
        .as_array()
        .ok_or_else(|| "Expected JSON array of pull requests".to_string())?;

    let mut prs = Vec::new();
    for item in arr {
        if let Some(pr) = parse_single_issue_json(item) {
            prs.push(pr);
        }
    }
    Ok(prs)
}

/// Entrada do catálogo público da Banca (`catalog.json`), com o nome
/// do arquivo entregue extraído da URL e a plataforma declarada
/// (Ticket #103).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BancaCatalogEntry {
    pub app: String,
    pub version: String,
    pub file_name: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForgePackageItem {
    pub id: u64,
    pub name: String,
    pub version: String,
    pub pkg_type: String,
    pub html_url: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForgeActionRun {
    pub id: u64,
    pub title: String,
    pub status: String,
    pub event: String,
    pub head_branch: String,
    pub head_sha: String,
    pub html_url: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

pub fn parse_action_runs_json(val: &serde_json::Value) -> Vec<ForgeActionRun> {
    let list_opt = val
        .get("workflow_runs")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());

    let mut runs = Vec::new();
    let Some(arr) = list_opt else {
        return runs;
    };

    for item in arr {
        let id = if let Some(num) = item.get("id").and_then(|v| v.as_u64()) {
            num
        } else if let Some(s) = item.get("id").and_then(|v| v.as_str()) {
            s.parse::<u64>().unwrap_or(0)
        } else {
            continue;
        };

        let title = item
            .get("title")
            .or_else(|| item.get("name"))
            .or_else(|| item.get("display_title"))
            .and_then(|v| v.as_str())
            .unwrap_or("workflow")
            .to_string();

        let status = item
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();

        let event = item
            .get("event")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let head_branch = item
            .get("head_branch")
            .or_else(|| item.get("ref"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let head_sha = item
            .get("head_sha")
            .or_else(|| item.get("sha"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let html_url = item
            .get("html_url")
            .or_else(|| item.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let created_at = item
            .get("created_at")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let updated_at = item
            .get("updated_at")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        runs.push(ForgeActionRun {
            id,
            title,
            status,
            event,
            head_branch,
            head_sha,
            html_url,
            created_at,
            updated_at,
        });
    }

    runs
}

/// Identifica runs obsoletas que devem ser canceladas em uma mesma branch.
///
/// Uma run é considerada obsoleta quando:
/// 1. Pertence à mesma branch alvo.
/// 2. Está em estado pendente ou em andamento (`waiting`, `queued`, `running`, `blocked`).
/// 3. O commit associado (`head_sha`) é diferente do commit mais recente (`current_sha`).
pub fn find_obsolete_runs_to_cancel<'a>(
    runs: &'a [ForgeActionRun],
    branch: &str,
    current_sha: &str,
) -> Vec<&'a ForgeActionRun> {
    let clean_branch = branch.trim_start_matches("refs/heads/");
    runs.iter()
        .filter(|run| {
            let run_branch = run.head_branch.trim_start_matches("refs/heads/");
            if run_branch != clean_branch {
                return false;
            }

            let is_active = matches!(
                run.status.as_str(),
                "waiting" | "queued" | "running" | "blocked" | "in_progress"
            );
            if !is_active {
                return false;
            }

            // Se for o mesmo commit, mantém ativo (não cancela a si próprio)
            if !current_sha.is_empty()
                && (run.head_sha == current_sha
                    || current_sha.starts_with(&run.head_sha)
                    || run.head_sha.starts_with(current_sha))
            {
                return false;
            }

            true
        })
        .collect()
}

#[cfg(test)]
mod tls_trust_tests {
    use super::forge_tls_config;
    use ureq::tls::RootCerts;

    #[test]
    fn forge_client_trusts_platform_ca_store() {
        assert!(
            matches!(forge_tls_config().root_certs(), RootCerts::PlatformVerifier),
            "HTTPS to forges must trust the platform CA store (SSL_CERT_FILE/system), not only webpki roots"
        );
    }
}

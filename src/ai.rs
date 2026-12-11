//! Gossnab Intelligent Triage & AI Engine (Divan)
//! Supports Google Gemini and local Ollama for ticket decomposition and refinement.

use crate::editor::{
    edit_prompt, edit_ticket, parse_ticket_buffer, prompt_recovery_action, DivanRecoveryAction,
};
use serde::{Deserialize, Serialize};
use std::io::{self, IsTerminal, Write};
use std::path::Path;

pub const CANONICAL_GEMINI_ENV_KEYS: &[&str] = &[
    "GOSSNAB_GEMINI_TOKEN",
    "GOSSNAB_GEMINI_KEY",
    "CCCP_GEMINI_TOKEN",
    "CCCP_GEMINI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

pub const CANONICAL_LOCAL_AI_HOST_ENV_KEYS: &[&str] = &[
    "GOSSNAB_LOCAL_AI_HOST",
    "CCCP_LOCAL_AI_HOST",
    "LOCAL_AI_HOST",
];

pub const CANONICAL_LOCAL_AI_MODEL_ENV_KEYS: &[&str] = &[
    "GOSSNAB_LOCAL_AI_MODEL",
    "CCCP_LOCAL_AI_MODEL",
    "LOCAL_AI_MODEL",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Gemini,
    Ollama,
    Local,
}

impl std::str::FromStr for AiProvider {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "gemini" => Ok(Self::Gemini),
            "ollama" => Ok(Self::Ollama),
            "local" | "openai" => Ok(Self::Local),
            _ => Err(format!("Provedor de IA desconhecido: '{}'", s)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DecomposedTicket {
    pub title: String,
    #[serde(rename = "type")]
    pub commit_type: String,
    pub scope: Option<String>,
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
}

pub fn resolve_first_env(keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Ok(v) = std::env::var(k) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn resolve_gemini_api_key() -> Option<String> {
    resolve_first_env(CANONICAL_GEMINI_ENV_KEYS)
}

pub struct AiClient {
    pub provider: AiProvider,
    pub model: String,
    pub host: String,
    pub temperature: f32,
    pub api_key: Option<String>,
    agent: ureq::Agent,
}

impl Default for AiClient {
    fn default() -> Self {
        Self::new(AiProvider::Gemini)
    }
}

impl AiClient {
    pub fn new(provider: AiProvider) -> Self {
        let (model, host) = match provider {
            AiProvider::Gemini => (
                "gemini-2.5-flash".to_string(),
                "https://generativelanguage.googleapis.com".to_string(),
            ),
            AiProvider::Ollama => (
                "qwen2.5-coder:7b".to_string(),
                "http://localhost:11434".to_string(),
            ),
            AiProvider::Local => (
                resolve_first_env(CANONICAL_LOCAL_AI_MODEL_ENV_KEYS)
                    .unwrap_or_else(|| "local-model".to_string()),
                resolve_first_env(CANONICAL_LOCAL_AI_HOST_ENV_KEYS)
                    .unwrap_or_else(|| "http://localhost:1234".to_string()),
            ),
        };
        let api_key = if provider == AiProvider::Gemini {
            resolve_gemini_api_key()
        } else {
            None
        };

        let config = ureq::config::Config::builder()
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .tls_config(crate::forges::forge_tls_config())
            .build();
        let agent = ureq::Agent::new_with_config(config);

        Self {
            provider,
            model,
            host,
            temperature: 0.2,
            api_key,
            agent,
        }
    }

    pub fn with_model(mut self, model: &str) -> Self {
        self.model = model.to_string();
        self
    }

    pub fn with_host(mut self, host: &str) -> Self {
        self.host = host.trim_end_matches('/').to_string();
        self
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = temperature;
        self
    }

    pub fn triage(
        &self,
        prompt: &str,
        context: Option<&str>,
    ) -> Result<Vec<DecomposedTicket>, String> {
        let system_instructions = "\
Você é o assistente inteligente de triagem técnica do ecossistema GOST/Gosplan.
Analise a demanda ou especificação fornecida e divida-a em tickets de engenharia acionáveis e atômicos.
Responda estritamente em JSON no seguinte formato:
[
  {
    \"title\": \"resumo curto no padrão conventional commits\",
    \"type\": \"feat|fix|refactor|docs|test|chore\",
    \"scope\": \"escopo opcional\",
    \"description\": \"descrição técnica detalhada e justificativa\",
    \"labels\": [\"label1\", \"label2\"],
    \"acceptance_criteria\": [\"critério 1\", \"critério 2\"]
  }
]";

        let full_prompt = if let Some(ctx) = context {
            format!(
                "Contexto do Projeto:\n{}\n\nDemanda do Desenvolvedor:\n{}",
                ctx, prompt
            )
        } else {
            prompt.to_string()
        };

        match self.provider {
            AiProvider::Gemini => self.call_gemini(system_instructions, &full_prompt),
            AiProvider::Ollama => self.call_ollama(system_instructions, &full_prompt),
            AiProvider::Local => self.call_local(system_instructions, &full_prompt),
        }
    }

    fn call_gemini(
        &self,
        system_instruction: &str,
        prompt: &str,
    ) -> Result<Vec<DecomposedTicket>, String> {
        let key = self
            .api_key
            .as_ref()
            .ok_or_else(|| "Chave de API do Gemini não configurada (defina GOSSNAB_GEMINI_TOKEN ou GEMINI_API_KEY)".to_string())?;

        let url = format!(
            "{}/v1beta/models/{}:generateContent?key={}",
            self.host, self.model, key
        );

        let body = serde_json::json!({
            "contents": [
                {
                    "role": "user",
                    "parts": [{ "text": prompt }]
                }
            ],
            "system_instruction": {
                "parts": [{ "text": system_instruction }]
            },
            "generationConfig": {
                "temperature": self.temperature,
                "responseMimeType": "application/json"
            }
        });

        let resp = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| format!("Falha na chamada Gemini ({}): {}", self.model, e))?;

        let json_resp: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao decodificar resposta JSON do Gemini: {}", e))?;

        let text = json_resp["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .ok_or_else(|| "Resposta do Gemini sem campo 'text'".to_string())?;

        parse_tickets_json(text)
    }

    fn call_ollama(
        &self,
        system_instruction: &str,
        prompt: &str,
    ) -> Result<Vec<DecomposedTicket>, String> {
        let url = format!("{}/api/generate", self.host);

        let body = serde_json::json!({
            "model": self.model,
            "system": system_instruction,
            "prompt": prompt,
            "stream": false,
            "format": "json",
            "options": {
                "temperature": self.temperature
            }
        });

        let resp = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| {
                format!(
                    "Falha na chamada Ollama ({}/{}): {}",
                    self.host, self.model, e
                )
            })?;

        let json_resp: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao decodificar resposta JSON do Ollama: {}", e))?;

        let text = json_resp["response"]
            .as_str()
            .ok_or_else(|| "Resposta do Ollama sem campo 'response'".to_string())?;

        parse_tickets_json(text)
    }

    fn call_local(
        &self,
        system_instruction: &str,
        prompt: &str,
    ) -> Result<Vec<DecomposedTicket>, String> {
        let base = self.host.trim_end_matches('/');
        let url = format!("{}/v1/chat/completions", base);

        let body = serde_json::json!({
            "model": self.model,
            "temperature": self.temperature,
            "messages": [
                { "role": "system", "content": system_instruction },
                { "role": "user", "content": prompt }
            ]
        });

        let mut req = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json");
        if let Some(key) = resolve_first_env(&["GOSSNAB_LOCAL_AI_KEY", "LOCAL_AI_KEY"]) {
            req = req.header("Authorization", &format!("Bearer {}", key));
        }

        let resp = req
            .send_json(body)
            .map_err(|e| format!("Falha na chamada Local AI ({}/{}): {}", base, self.model, e))?;

        let json_resp: serde_json::Value = resp
            .into_body()
            .read_json()
            .map_err(|e| format!("Falha ao decodificar resposta JSON Local AI: {}", e))?;

        let text = json_resp["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| "Resposta Local AI sem choices[0].message.content".to_string())?;

        parse_tickets_json(text)
    }
}

pub fn parse_tickets_json(raw: &str) -> Result<Vec<DecomposedTicket>, String> {
    let clean = clean_json_markdown(raw);
    if let Ok(tickets) = serde_json::from_str::<Vec<DecomposedTicket>>(clean) {
        return Ok(tickets);
    }

    if let Ok(single) = serde_json::from_str::<DecomposedTicket>(clean) {
        return Ok(vec![single]);
    }

    // Tenta encontrar array JSON no texto
    if let Some(start) = clean.find('[') {
        if let Some(end) = clean.rfind(']') {
            let slice = &clean[start..=end];
            if let Ok(tickets) = serde_json::from_str::<Vec<DecomposedTicket>>(slice) {
                return Ok(tickets);
            }
        }
    }

    Err(format!(
        "Não foi possível converter resposta do modelo em tickets válidos:\n{}",
        raw
    ))
}

pub fn clean_json_markdown(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed.strip_prefix("```json") {
        if let Some(end) = stripped.strip_suffix("```") {
            return end.trim();
        }
        return stripped.trim();
    }
    if let Some(stripped) = trimmed.strip_prefix("```") {
        if let Some(end) = stripped.strip_suffix("```") {
            return end.trim();
        }
        return stripped.trim();
    }
    trimmed
}

#[derive(Debug, Clone, Default)]
pub struct DivanRequest {
    pub repo: Option<String>,
    pub prompt: Option<String>,
    pub provider: Option<AiProvider>,
    pub model: Option<String>,
    pub host: Option<String>,
    pub temperature: Option<f32>,
    pub direct: bool,
    pub dry_run: bool,
    pub comment_issue: Option<u64>,
    pub create_on_forge: bool,
}

fn resolve_divan_forge(
    root: &Path,
    repo_arg: Option<&str>,
) -> Result<crate::forges::RepoForgeInfo, String> {
    if let Some(target) = repo_arg {
        if let Ok(cat) = crate::catalog::load_catalog(None) {
            for entry in &cat.repositories {
                if entry.name == target
                    || entry.slug == target
                    || entry.aliases.iter().any(|a| a == target)
                {
                    if let Some(ref p) = entry.path {
                        if let Ok(info) = crate::forges::detect_forge_from_dir(Path::new(p)) {
                            return Ok(info);
                        }
                    }
                    if let Some(ref url) = entry.remote_url {
                        if let Some(info) = crate::forges::parse_remote_url(url) {
                            return Ok(info);
                        }
                    }
                }
            }
        }
    }
    crate::hooks::resolve_repo_forge_info(root, repo_arg)
}

fn confirm_yes_no(prompt_text: &str) -> bool {
    if !io::stdin().is_terminal() {
        return false;
    }
    print!("{} [s/N]: ", prompt_text);
    let _ = io::stdout().flush();
    let mut buf = String::new();
    if io::stdin().read_line(&mut buf).is_ok() {
        let low = buf.trim().to_ascii_lowercase();
        return low == "s" || low == "sim" || low == "y" || low == "yes";
    }
    false
}

pub fn cmd_divan(root: &Path, req: &DivanRequest) -> Result<(), String> {
    let forge = resolve_divan_forge(root, req.repo.as_deref())?;
    let target_label = format!("{}:{}/{}", forge.forge_name(), forge.owner, forge.repo);
    let forge_client = crate::forges::ForgeClient::new();

    if let Some(issue_id) = req.comment_issue {
        let mut comment_text = match req.prompt.as_deref() {
            Some(p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => match edit_prompt(&format!("{} #{}", target_label, issue_id), None)? {
                Some(txt) if !txt.trim().is_empty() => txt,
                _ => {
                    println!("Operação cancelada.");
                    return Ok(());
                }
            },
        };

        if req.dry_run {
            println!(
                "★ [DRY-RUN] Comentário em {} #{}:\n{}",
                target_label, issue_id, comment_text
            );
            return Ok(());
        }

        loop {
            match forge_client.create_comment(&forge, issue_id, &comment_text) {
                Ok(_) => {
                    println!(
                        "✓ Comentário publicado no ticket #{} em {}.",
                        issue_id, target_label
                    );
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("✗ {}", e);
                    match prompt_recovery_action("publicar comentário") {
                        DivanRecoveryAction::Retry => continue,
                        DivanRecoveryAction::Edit => {
                            if let Some(edited) = edit_prompt(&target_label, Some(&comment_text))? {
                                if !edited.trim().is_empty() {
                                    comment_text = edited;
                                    continue;
                                }
                            }
                            return Err("Comentário cancelado pelo usuário.".to_string());
                        }
                        DivanRecoveryAction::Abort => return Err(e),
                    }
                }
            }
        }
    }

    if req.direct {
        let mut buffer = match req.prompt.as_deref() {
            Some(p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => match edit_ticket(&target_label, None)? {
                Some(raw) if !raw.trim().is_empty() => raw,
                _ => {
                    println!("Operação cancelada.");
                    return Ok(());
                }
            },
        };

        loop {
            let (title, body) = parse_ticket_buffer(&buffer)?;
            let final_body = if body.is_empty() {
                format!(
                    "Demanda direta registrada via `gossnab divan --direct` em {}.",
                    target_label
                )
            } else {
                body
            };

            if req.dry_run {
                println!(
                    "★ [DRY-RUN] Ticket direto em {}:\n  Título: {}\n  Corpo :\n{}",
                    target_label, title, final_body
                );
                return Ok(());
            }

            match forge_client.create_issue(&forge, &title, &final_body, &[]) {
                Ok(created) => {
                    println!(
                        "✓ Ticket #{} criado com sucesso: {}",
                        created.number, created.html_url
                    );
                    return Ok(());
                }
                Err(e) => {
                    eprintln!("✗ {}", e);
                    match prompt_recovery_action("criar ticket na forja") {
                        DivanRecoveryAction::Retry => continue,
                        DivanRecoveryAction::Edit => {
                            if let Some(edited) = edit_ticket(&target_label, Some(&buffer))? {
                                if !edited.trim().is_empty() {
                                    buffer = edited;
                                    continue;
                                }
                            }
                            return Err("Criação de ticket cancelada.".to_string());
                        }
                        DivanRecoveryAction::Abort => return Err(e),
                    }
                }
            }
        }
    }

    let mut prompt_text = match req.prompt.as_deref() {
        Some(p) if !p.trim().is_empty() => p.trim().to_string(),
        _ => match edit_prompt(&target_label, None)? {
            Some(txt) if !txt.trim().is_empty() => txt,
            _ => {
                println!("Triagem cancelada.");
                return Ok(());
            }
        },
    };

    let provider = req.provider.unwrap_or(AiProvider::Gemini);
    let mut client = AiClient::new(provider);
    if let Some(ref m) = req.model {
        client = client.with_model(m);
    }
    if let Some(ref h) = req.host {
        client = client.with_host(h);
    }
    if let Some(t) = req.temperature {
        client = client.with_temperature(t);
    }

    println!(
        "★ [GOSSNAB DIVAN] Triando demanda para {} via {:?} (modelo: {})...",
        target_label, client.provider, client.model
    );

    let mut context = String::new();
    if let Ok(c) = std::fs::read_to_string(root.join("README.md")) {
        context.push_str(&format!(
            "README:\n{}\n",
            c.chars().take(2000).collect::<String>()
        ));
    }

    let tickets = loop {
        match client.triage(
            &prompt_text,
            if context.is_empty() {
                None
            } else {
                Some(&context)
            },
        ) {
            Ok(list) => break list,
            Err(e) => {
                eprintln!("✗ {}", e);
                match prompt_recovery_action("triagem via IA") {
                    DivanRecoveryAction::Retry => continue,
                    DivanRecoveryAction::Edit => {
                        if let Some(edited) = edit_prompt(&target_label, Some(&prompt_text))? {
                            if !edited.trim().is_empty() {
                                prompt_text = edited;
                                continue;
                            }
                        }
                        return Err("Triagem cancelada após falha da IA.".to_string());
                    }
                    DivanRecoveryAction::Abort => return Err(e),
                }
            }
        }
    };

    println!("\n✓ Identificados {} ticket(s) sugerido(s):", tickets.len());
    for (i, t) in tickets.iter().enumerate() {
        let scope_str = t
            .scope
            .as_deref()
            .map(|s| format!("({})", s))
            .unwrap_or_default();
        println!("\n[{}] {}{}: {}", i + 1, t.commit_type, scope_str, t.title);
        println!("    {}", t.description);
        if !t.acceptance_criteria.is_empty() {
            println!("    Critérios de Aceite:");
            for crit in &t.acceptance_criteria {
                println!("      - {}", crit);
            }
        }
    }

    if req.dry_run {
        println!("\n★ [DRY-RUN] Nenhum ticket publicado na forja.");
        return Ok(());
    }

    let should_create =
        req.create_on_forge || confirm_yes_no("\nPublicar estes tickets na forja remota?");
    if !should_create {
        return Ok(());
    }

    println!(
        "\n★ Criando tickets em {} ({}/{})...",
        forge.forge_name(),
        forge.owner,
        forge.repo
    );

    for t in &tickets {
        let mut body = format!("## Objetivo\n{}\n", t.description);
        if !t.acceptance_criteria.is_empty() {
            body.push_str("\n## Critérios de Aceite\n");
            for crit in &t.acceptance_criteria {
                body.push_str(&format!("- [ ] {}\n", crit));
            }
        }
        let scope_prefix = t
            .scope
            .as_deref()
            .map(|s| format!("({}): ", s))
            .unwrap_or_else(|| ": ".to_string());
        let mut title = format!("{}{}{}", t.commit_type, scope_prefix, t.title);

        loop {
            match forge_client.create_issue(&forge, &title, &body, &t.labels) {
                Ok(created) => {
                    println!("  ✓ Criado #{}: {}", created.number, created.html_url);
                    break;
                }
                Err(e) => {
                    eprintln!("  ✗ Falha ao criar '{}': {}", title, e);
                    match prompt_recovery_action(&format!("criar ticket '{}'", title)) {
                        DivanRecoveryAction::Retry => continue,
                        DivanRecoveryAction::Edit => {
                            let combined = format!("# {}\n\n{}", title, body);
                            if let Some(edited) = edit_ticket(&target_label, Some(&combined))? {
                                if let Ok((new_t, new_b)) = parse_ticket_buffer(&edited) {
                                    title = new_t;
                                    if !new_b.is_empty() {
                                        body = new_b;
                                    }
                                    continue;
                                }
                            }
                            return Err("Publicação interrompida pelo usuário.".to_string());
                        }
                        DivanRecoveryAction::Abort => return Err(e),
                    }
                }
            }
        }
    }

    Ok(())
}

pub fn cmd_divan_triage(
    root: &Path,
    prompt: &str,
    provider_str: &str,
    model: Option<&str>,
    create_on_forge: bool,
) -> Result<(), String> {
    let provider: AiProvider = provider_str.parse()?;
    cmd_divan(
        root,
        &DivanRequest {
            repo: None,
            prompt: Some(prompt.to_string()),
            provider: Some(provider),
            model: model.map(String::from),
            create_on_forge,
            ..Default::default()
        },
    )
}

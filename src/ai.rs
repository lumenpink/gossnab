//! Gossnab Intelligent Triage & AI Engine (Divan)
//! Supports Google Gemini and local Ollama for ticket decomposition and refinement.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CANONICAL_GEMINI_ENV_KEYS: &[&str] = &[
    "GOSSNAB_GEMINI_TOKEN",
    "GOSSNAB_GEMINI_KEY",
    "CCCP_GEMINI_TOKEN",
    "CCCP_GEMINI_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Gemini,
    Ollama,
}

impl std::str::FromStr for AiProvider {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "gemini" => Ok(Self::Gemini),
            "ollama" => Ok(Self::Ollama),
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

pub fn resolve_gemini_api_key() -> Option<String> {
    for &k in CANONICAL_GEMINI_ENV_KEYS {
        if let Ok(v) = std::env::var(k) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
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
        };
        let api_key = if provider == AiProvider::Gemini {
            resolve_gemini_api_key()
        } else {
            None
        };

        let config = ureq::config::Config::builder()
            .timeout_global(Some(std::time::Duration::from_secs(60)))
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

pub fn cmd_divan_triage(
    root: &Path,
    prompt: &str,
    provider_str: &str,
    model: Option<&str>,
    create_on_forge: bool,
) -> Result<(), String> {
    let provider: AiProvider = provider_str.parse()?;
    let mut client = AiClient::new(provider);
    if let Some(m) = model {
        client.model = m.to_string();
    }

    println!(
        "★ [GOSSNAB DIVAN] Triando demanda via {:?} (modelo: {})...",
        client.provider, client.model
    );

    // Carrega README ou GOSTVER como contexto se existir
    let mut context = String::new();
    if let Ok(c) = std::fs::read_to_string(root.join("README.md")) {
        context.push_str(&format!(
            "README:\n{}\n",
            c.chars().take(2000).collect::<String>()
        ));
    }

    let tickets = client.triage(
        prompt,
        if context.is_empty() {
            None
        } else {
            Some(&context)
        },
    )?;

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

    if create_on_forge {
        let forge = crate::forges::detect_forge_from_dir(root)?;
        let forge_client = crate::forges::ForgeClient::new();
        println!(
            "\n★ Criando tickets diretamente em {} ({}/{})...",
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
            let title = format!("{}{}{}", t.commit_type, scope_prefix, t.title);
            let created = forge_client.create_issue(&forge, &title, &body, &t.labels)?;
            println!("  ✓ Criado #{}: {}", created.number, created.html_url);
        }
    }

    Ok(())
}

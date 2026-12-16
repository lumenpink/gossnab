//! Emissão e gestão de tokens de serviço (Ticket #84, spec
//! `docs/specs/spec-84-token-servico-blau-e-cliente.md`).
//!
//! Reconciliação com o #83: não há tabela de tokens — o servidor
//! autentica os hashes da env `GOSSNAB_SERVICE_TOKENS`
//! (`nome:sha256hex:escopo1,escopo2`, entradas separadas por `;`).
//! Este módulo opera sobre essa mesma representação: o que ele emite
//! é exatamente o que [`crate::auth::AuthConfig::parse_service_tokens`]
//! lê e o middleware confere. O valor do token aparece uma única vez,
//! na criação, na sessão da operadora; aqui só o hash é derivado.

use std::io::Read;

use crate::auth::{hash_service_token, Scope, SERVICE_TOKEN_PREFIX};

/// Rótulo textual de um escopo, no formato da env do #83.
pub fn scope_label(scope: Scope) -> &'static str {
    match scope {
        Scope::Read => "read",
        Scope::Write => "write",
        Scope::Admin => "admin",
    }
}

/// Nome de token válido na env: não vazio e sem os separadores do
/// formato (`:`, `;`, `,`) nem espaços.
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || ":;,".contains(c)) {
        return Err(format!(
            "nome de token inválido: '{}' (não pode ser vazio nem conter ':', ';', ',' ou espaços)",
            name
        ));
    }
    Ok(())
}

/// Gera um token novo: prefixo obrigatório `goss_svc_` + 32 bytes de
/// `/dev/urandom` em hex (64 caracteres).
pub fn generate_service_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    let mut file = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("falha ao abrir /dev/urandom: {}", e))?;
    file.read_exact(&mut bytes)
        .map_err(|e| format!("falha ao ler /dev/urandom: {}", e))?;
    let hex: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    Ok(format!("{}{}", SERVICE_TOKEN_PREFIX, hex))
}

/// A entrada de env de um token: `nome:sha256hex:escopo1,escopo2`.
/// Só o hash do valor entra — o valor em si nunca é guardado.
pub fn entry_for(name: &str, token_value: &str, scopes: &[Scope]) -> String {
    let labels: Vec<&str> = scopes.iter().map(|s| scope_label(*s)).collect();
    format!(
        "{}:{}:{}",
        name,
        hash_service_token(token_value),
        labels.join(",")
    )
}

/// Acrescenta uma entrada à representação da env, sem gerar entrada
/// vazia quando a env atual termina em `;`.
pub fn compose_env(existing: Option<&str>, entry: &str) -> String {
    match existing {
        None => entry.to_string(),
        Some(raw) => {
            let trimmed = raw.trim().trim_end_matches(';');
            if trimmed.is_empty() {
                entry.to_string()
            } else {
                format!("{};{}", trimmed, entry)
            }
        }
    }
}

/// Remove a entrada de `name` da representação da env (revogação).
/// Erro explícito quando o nome não está presente.
pub fn remove_entry(env_raw: &str, name: &str) -> Result<String, String> {
    let entries: Vec<&str> = env_raw
        .split(';')
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .collect();
    if !entries.iter().any(|e| e.split(':').next() == Some(name)) {
        return Err(format!(
            "token '{}' não encontrado em GOSSNAB_SERVICE_TOKENS",
            name
        ));
    }
    Ok(entries
        .into_iter()
        .filter(|e| e.split(':').next() != Some(name))
        .collect::<Vec<&str>>()
        .join(";"))
}

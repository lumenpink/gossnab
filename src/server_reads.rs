//! Leituras do cliente `gossnab` no servidor (Ticket #84):
//! `gossnab dispatches`, `gossnab queue` e `gossnab ci`.
//!
//! A URL segue a resolução de servidor existente
//! ([`crate::config::resolve_server_url`]); o token de serviço vem da
//! env `GOSSNAB_TOKEN` — a mesma que o cliente do Kombinat já usa — e
//! é enviado como `Authorization: Bearer <redacted>` quando presente.
//! Sem token, a requisição vai sem o header: com a autenticação
//! armada (#83) o servidor responde 401, que aqui vira erro nomeado.

use serde::de::DeserializeOwned;

use crate::models::{CiRunsResponse, DispatchRecord, QueueResponse};

/// Env com o token de serviço do cliente.
pub const SERVICE_TOKEN_ENV: &str = "GOSSNAB_TOKEN";

/// Token de serviço do cliente, da env `GOSSNAB_TOKEN`.
pub fn resolve_service_token() -> Option<String> {
    std::env::var(SERVICE_TOKEN_ENV)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// GET autenticado devolvendo o JSON cru. Status HTTP ≠ 200 vira
/// erro com o código nomeado (401 é o caso esperado sem token válido
/// com a autenticação armada).
pub fn get_json(
    server: &str,
    path: &str,
    token: Option<&str>,
) -> Result<serde_json::Value, String> {
    let endpoint = format!("{}{}", server.trim_end_matches('/'), path);
    let mut request = ureq::get(&endpoint);
    if let Some(t) = token {
        request = request.header("Authorization", format!("Bearer {}", t));
    }
    match request.call() {
        Ok(mut response) => response
            .body_mut()
            .read_json()
            .map_err(|e| format!("Falha ao decodificar resposta de '{}': {}", endpoint, e)),
        Err(ureq::Error::StatusCode(code)) => Err(format!(
            "Servidor respondeu HTTP {} em '{}'",
            code, endpoint
        )),
        Err(e) => Err(format!("Falha ao consultar '{}': {}", endpoint, e)),
    }
}

fn get_typed<T: DeserializeOwned>(
    server: &str,
    path: &str,
    token: Option<&str>,
) -> Result<T, String> {
    let value = get_json(server, path, token)?;
    serde_json::from_value(value)
        .map_err(|e| format!("Resposta inesperada do servidor em '{}': {}", path, e))
}

fn encode_query_value(raw: &str) -> String {
    // Percent-encoding mínimo e determinístico para valores de query:
    // mantém o alfabeto de slugs/status e codifica o restante.
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ---------- Formatadores (puros, testáveis) ----------

/// Lista de despachos: uma linha por registro.
pub fn format_dispatch_list(records: &[DispatchRecord]) -> String {
    if records.is_empty() {
        return "Nenhum dispatch encontrado.".to_string();
    }
    records
        .iter()
        .map(|r| {
            format!(
                "{}  {} {} [{}/{}] {} {}",
                r.id, r.app, r.version, r.channel, r.kind, r.status, r.created_at
            )
        })
        .collect::<Vec<String>>()
        .join("\n")
}

/// Detalhe de um despacho, incluindo erro e log quando existirem.
pub fn format_dispatch_detail(record: &DispatchRecord) -> String {
    let mut out = format!(
        "{}  {} {} [{}/{}] {}\ncriado: {}  atualizado: {}",
        record.id,
        record.app,
        record.version,
        record.channel,
        record.kind,
        record.status,
        record.created_at,
        record.updated_at
    );
    if let Some(duration) = record.duration_ms {
        out.push_str(&format!("\nduração: {} ms", duration));
    }
    if let Some(error) = &record.error_message {
        out.push_str(&format!("\nerro: {}", error));
    }
    out.push_str("\n--- log ---");
    match &record.log_output {
        Some(log) if !log.is_empty() => out.push_str(&format!("\n{}", log)),
        _ => out.push_str("\n(sem log)"),
    }
    out
}

/// Fila de jobs ativos.
pub fn format_queue(response: &QueueResponse) -> String {
    let mut out = format!("Jobs ativos: {}", response.active_jobs_count);
    for item in &response.queue {
        out.push_str(&format!(
            "\n{}  {} {} {} {}",
            item.job_id, item.app, item.job, item.status, item.commit
        ));
    }
    out
}

/// Resumo e últimos runs de CI conhecidos pelo servidor.
pub fn format_ci_runs(response: &CiRunsResponse) -> String {
    let mut out = format!(
        "CI: total {} (executando {}, na fila {}, ok {}, falha {})",
        response.total, response.running, response.queued, response.ok, response.failed
    );
    for run in &response.runs {
        out.push_str(&format!(
            "\n{} #{} {} {} {}",
            run.repo, run.id, run.status, run.title, run.commit
        ));
    }
    out
}

// ---------- Comandos ----------

/// `gossnab dispatches [id] [--app X] [--status Y] [--limit N]`
pub fn cmd_dispatches(
    server_override: Option<&str>,
    id: Option<&str>,
    app: Option<&str>,
    status: Option<&str>,
    limit: Option<usize>,
) -> Result<(), String> {
    let server = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let token = resolve_service_token();
    if let Some(id) = id {
        let record: DispatchRecord = get_typed(
            &server,
            &format!("/api/v1/dispatches/{}", id),
            token.as_deref(),
        )?;
        println!("{}", format_dispatch_detail(&record));
        return Ok(());
    }
    let mut query: Vec<String> = Vec::new();
    if let Some(app) = app {
        query.push(format!("app={}", encode_query_value(app)));
    }
    if let Some(status) = status {
        query.push(format!("status={}", encode_query_value(status)));
    }
    if let Some(limit) = limit {
        query.push(format!("limit={}", limit));
    }
    let path = if query.is_empty() {
        "/api/v1/dispatches".to_string()
    } else {
        format!("/api/v1/dispatches?{}", query.join("&"))
    };
    let records: Vec<DispatchRecord> = get_typed(&server, &path, token.as_deref())?;
    println!("{}", format_dispatch_list(&records));
    Ok(())
}

/// `gossnab queue`
pub fn cmd_queue(server_override: Option<&str>) -> Result<(), String> {
    let server = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let token = resolve_service_token();
    let response: QueueResponse = get_typed(&server, "/api/v1/queue", token.as_deref())?;
    println!("{}", format_queue(&response));
    Ok(())
}

/// `gossnab ci`
pub fn cmd_ci(server_override: Option<&str>) -> Result<(), String> {
    let server = crate::config::resolve_server_url(server_override)
        .map_err(|e| format!("Não foi possível resolver servidor Gossnab: {}", e))?;
    let token = resolve_service_token();
    let response: CiRunsResponse = get_typed(&server, "/api/v1/ci/runs", token.as_deref())?;
    println!("{}", format_ci_runs(&response));
    Ok(())
}

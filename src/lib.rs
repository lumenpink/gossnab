pub mod ai;
pub mod auth;
pub mod catalog;
pub mod ci_reconcile;
pub mod cli;
pub mod config;
pub mod convergence;
pub mod db;
pub mod editor;
pub mod forges;
pub mod github_webhook;
pub mod hooks;
pub mod models;
pub mod notifications;
pub mod package_debounce;
pub mod repo_top;
pub mod scaffold;
pub mod server_cli;
pub mod server_reads;
pub mod service_tokens;
pub mod tickets;
pub mod webhooks;

use axum::{
    extract::State,
    http::StatusCode,
    response::Html,
    routing::{get, post},
    Json, Router,
};
use models::*;
use std::sync::Arc;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use webhooks::WebhookPayload;

#[derive(OpenApi)]
#[openapi(
    paths(
        get_healthz,
        get_queue,
        get_dispatches,
        get_dispatch_summary,
        get_dispatch_detail,
        get_pending_cd,
        post_deployment_event,
        get_app_update,
        get_catalog,
        post_catalog_ingest,
        post_repo_hook,
        get_repo_health,
        post_forgejo_webhook,
        post_github_webhook,
        post_sourcehut_webhook,
        post_convergence_reconcile,
        post_dispatch_retry,
        get_ci_runs,
    ),
    components(
        schemas(
            App,
            PipelineRun,
            StagingArtifact,
            DispatchRecord,
            crate::models::DispatchSummary,
            DeploymentEvent,
            QueueItem,
            QueueResponse,
            CiRunEntry,
            CiRunsResponse,
            AppUpdateResponse,
            CatalogApp,
            CatalogResponse,
            RepoEntry,
            RepoCiStatus,
            RepoHookRegistration,
            RepoHealthResponse,
            WebhookPayload,
            convergence::ConvergenceReport,
            RetryResponse,
        )
    ),
    tags(
        (name = "Gossnab", description = "Fonte Única da Verdade de Releases, Artefatos e Fila Integrada")
    ),
    info(
        title = "Gossnab API",
        version = "1.0.0",
        description = "API canônica do Órgão Central de Abastecimento e Estado do Ecossistema Gosplan."
    )
)]
pub struct ApiDoc;

/// Retorna a representação YAML da especificação OpenAPI 3.1
pub fn openapi_yaml() -> Result<String, serde_yaml::Error> {
    let doc = ApiDoc::openapi();
    doc.to_yaml()
}

/// Sanitiza tokens e segredos de logs antes de persistir no SQLite ou expor na UI.
pub fn sanitize_log_output(raw: &str) -> String {
    let mut out_lines = Vec::new();
    for line in raw.lines() {
        let mut tokens: Vec<String> = Vec::new();
        let mut redact_next = false;
        for part in line.split_whitespace() {
            if redact_next {
                tokens.push("[REDACTED]".to_string());
                redact_next = false;
                continue;
            }
            let lower = part.to_ascii_lowercase();
            if lower == "bearer" || lower == "token" {
                tokens.push(part.to_string());
                redact_next = true;
                continue;
            }
            if let Some((k, _v)) = part.split_once('=') {
                let ku = k.to_ascii_uppercase();
                if ku.contains("TOKEN")
                    || ku.contains("SECRET")
                    || ku.contains("PASSWORD")
                    || ku.contains("PASSWD")
                    || ku.contains("API_KEY")
                    || ku.contains("PRIVATE_KEY")
                {
                    tokens.push(format!("{}=[REDACTED]", k));
                    continue;
                }
            }
            tokens.push(part.to_string());
        }
        out_lines.push(tokens.join(" "));
    }
    out_lines.join("\n")
}

/// Teto padrão do log por dispatch: 64 KiB (Ticket #87).
pub const DEFAULT_DISPATCH_LOG_MAX_BYTES: usize = 65536;

/// Teto de log por dispatch, configurável por `GOSSNAB_DISPATCH_LOG_MAX_BYTES`.
/// Valor inválido ou zero volta ao padrão — nunca corte silencioso nem teto zero.
pub fn dispatch_log_max_bytes() -> usize {
    std::env::var("GOSSNAB_DISPATCH_LOG_MAX_BYTES")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_DISPATCH_LOG_MAX_BYTES)
}

const STDERR_SEPARATOR: &str = "\n--- stderr ---\n";

/// Acumulador do log de um dispatch (Ticket #87): guarda os últimos `cap`
/// bytes do fluxo combinado e contabiliza tudo o que foi descartado, para o
/// marcador de truncamento nunca ser silencioso.
#[derive(Debug, Clone)]
pub struct DispatchLogCapture {
    stdout: String,
    stderr: String,
    dropped_bytes: usize,
    cap: usize,
}

impl DispatchLogCapture {
    pub fn new(cap: usize) -> Self {
        Self {
            stdout: String::new(),
            stderr: String::new(),
            dropped_bytes: 0,
            cap: cap.max(1),
        }
    }

    pub fn push_stdout(&mut self, chunk: &str) {
        self.stdout.push_str(chunk);
        self.enforce_cap();
    }

    pub fn push_stderr(&mut self, chunk: &str) {
        self.stderr.push_str(chunk);
        self.enforce_cap();
    }

    pub fn dropped_bytes(&self) -> usize {
        self.dropped_bytes
    }

    pub fn stdout_text(&self) -> &str {
        &self.stdout
    }

    pub fn stderr_text(&self) -> &str {
        &self.stderr
    }

    fn combined_len(&self) -> usize {
        let sep = if !self.stdout.is_empty() && !self.stderr.is_empty() {
            STDERR_SEPARATOR.len()
        } else {
            0
        };
        self.stdout.len() + sep + self.stderr.len()
    }

    /// Descarta do início do fluxo mais antigo (stdout primeiro) até caber no
    /// teto, sempre em fronteira de caractere UTF-8.
    fn enforce_cap(&mut self) {
        let mut excess = self.combined_len().saturating_sub(self.cap);
        while excess > 0 {
            let target = if !self.stdout.is_empty() {
                &mut self.stdout
            } else if !self.stderr.is_empty() {
                &mut self.stderr
            } else {
                break;
            };
            let drop = excess.min(target.len());
            let mut cut = drop;
            while cut < target.len() && !target.is_char_boundary(cut) {
                cut += 1;
            }
            target.drain(..cut);
            self.dropped_bytes += cut;
            excess = excess.saturating_sub(cut);
        }
    }

    fn combined(&self) -> String {
        if self.stderr.trim().is_empty() {
            self.stdout.clone()
        } else if self.stdout.trim().is_empty() {
            self.stderr.clone()
        } else {
            format!("{}{}{}", self.stdout, STDERR_SEPARATOR, self.stderr)
        }
    }

    /// Log persistido: marcador de truncamento (metadado, fora do teto)
    /// seguido do corpo combinado.
    pub fn render(&self) -> String {
        let body = self.combined();
        if self.dropped_bytes > 0 {
            format!(
                "[log truncado: {} bytes descartados]\n{}",
                self.dropped_bytes, body
            )
        } else {
            body
        }
    }
}

/// Resultado da captura em fluxo de um processo filho (Ticket #87).
#[derive(Debug, Clone)]
pub struct ProcessCapture {
    pub success: bool,
    pub code: Option<i32>,
    pub log: String,
    pub stdout: String,
    pub stderr: String,
    pub dropped_bytes: usize,
}

/// Executa `cmd` lendo stdout/stderr em fluxo: cada trecho é sanitizado com
/// `sanitize_log_output` e gravado em `dispatches.log_output` (flush com
/// coalescência de 100 ms), de modo que `GET /api/v1/dispatches/{id}` de um
/// dispatch `running` devolve o log parcial. O teto `cap` é aplicado com
/// truncamento sinalizado via [`DispatchLogCapture`].
pub async fn capture_process_output(
    db: &Option<Arc<crate::db::Database>>,
    dispatch_id: &str,
    mut cmd: tokio::process::Command,
    cap: usize,
) -> std::io::Result<ProcessCapture> {
    use tokio::io::AsyncReadExt;

    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn()?;

    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(bool, Vec<u8>)>(32);

    let tx_out = tx.clone();
    let tx_err = tx.clone();
    let out_task = tokio::spawn(async move {
        let tx = tx_out;
        let mut buf = [0u8; 8192];
        if let Some(ref mut pipe) = out_pipe {
            loop {
                match pipe.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send((false, buf[..n].to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    });
    let err_task = tokio::spawn(async move {
        let mut buf = [0u8; 8192];
        if let Some(ref mut pipe) = err_pipe {
            loop {
                match pipe.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx_err.send((true, buf[..n].to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    });
    drop(tx);

    let mut capture = DispatchLogCapture::new(cap);
    // Primeiro trecho grava na hora; os demais coalescem em janelas de 100 ms.
    let mut last_flush = std::time::Instant::now() - std::time::Duration::from_millis(100);
    while let Some((is_stderr, chunk)) = rx.recv().await {
        let text = String::from_utf8_lossy(&chunk);
        // sanitize_log_output descarta a quebra de linha final do trecho;
        // ela é restaurada para o próximo trecho não colar nesta linha.
        let clean = if text.ends_with('\n') {
            format!("{}\n", sanitize_log_output(&text))
        } else {
            sanitize_log_output(&text)
        };
        if is_stderr {
            capture.push_stderr(&clean);
        } else {
            capture.push_stdout(&clean);
        }
        if last_flush.elapsed() >= std::time::Duration::from_millis(100) {
            if let Some(ref db) = db {
                let _ = db.update_dispatch_log(dispatch_id, &capture.render());
            }
            last_flush = std::time::Instant::now();
        }
    }
    let _ = out_task.await;
    let _ = err_task.await;

    // Flush final: o registro guarda exatamente o log devolvido.
    if let Some(ref db) = db {
        let _ = db.update_dispatch_log(dispatch_id, &capture.render());
    }

    let status = child.wait().await?;
    Ok(ProcessCapture {
        success: status.success(),
        code: status.code(),
        log: capture.render(),
        stdout: capture.stdout_text().to_string(),
        stderr: capture.stderr_text().to_string(),
        dropped_bytes: capture.dropped_bytes(),
    })
}

pub async fn get_dashboard_ui() -> Html<&'static str> {
    Html(include_str!("ui/dashboard.html"))
}

#[derive(Debug, serde::Deserialize)]
pub struct DispatchesQuery {
    pub app: Option<String>,
    pub status: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<usize>,
}

#[utoipa::path(
    get,
    path = "/api/v1/dispatches",
    params(
        ("app" = Option<String>, Query, description = "Filtro parcial pelo nome do app"),
        ("status" = Option<String>, Query, description = "Filtro por status (pending, running, success, failed)"),
        ("kind" = Option<String>, Query, description = "Filtro por tipo (cd ou bump)"),
        ("limit" = Option<usize>, Query, description = "Limite de registros retornados (padrao 50)"),
    ),
    responses(
        (status = 200, description = "Historico de execucoes do Kombinat (CD e bumps)", body = Vec<DispatchRecord>)
    )
)]
pub async fn get_dispatches(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(query): axum::extract::Query<DispatchesQuery>,
) -> Json<Vec<DispatchRecord>> {
    let limit = query.limit.unwrap_or(50);
    let items = if let Some(ref db) = state.db {
        db.list_dispatches(
            query.app.as_deref(),
            query.status.as_deref(),
            query.kind.as_deref(),
            limit,
        )
        .unwrap_or_default()
    } else {
        Vec::new()
    };
    Json(items)
}

#[utoipa::path(
    get,
    path = "/api/v1/dispatches/summary",
    responses(
        (status = 200, description = "Totais de dispatches calculados no banco", body = crate::models::DispatchSummary)
    )
)]
pub async fn get_dispatch_summary(
    State(state): State<Arc<AppState>>,
) -> Json<crate::models::DispatchSummary> {
    let summary = state
        .db
        .as_ref()
        .and_then(|db| db.dispatch_summary().ok())
        .unwrap_or_default();
    Json(summary)
}

#[utoipa::path(
    get,
    path = "/api/v1/dispatches/{id}",
    params(
        ("id" = String, Path, description = "Identificador do dispatch"),
    ),
    responses(
        (status = 200, description = "Detalhes e log sanitizado do dispatch", body = DispatchRecord),
        (status = 404, description = "Dispatch nao encontrado")
    )
)]
pub async fn get_dispatch_detail(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<DispatchRecord>, StatusCode> {
    let found = state
        .db
        .as_ref()
        .and_then(|db| db.get_dispatch_by_id(&id).ok().flatten());
    match found {
        Some(rec) => Ok(Json(rec)),
        None => Err(StatusCode::NOT_FOUND),
    }
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RetryResponse {
    pub message: String,
    pub original_dispatch_id: String,
    pub new_dispatch_id: String,
}

/// Argumentos do `kn` pra reexecução de um dispatch (gossnab#138).
///
/// O retry **rejoga o comando original** gravado no registro
/// (`command`, a string `kn <args>` persistida na criação): é o único
/// lugar onde a invocação verdadeira sobrevive. Reconstruir dos
/// campos era o defeito — nos dispatches do ci_ready o campo
/// `version` guarda o SHA do commit (chave de idempotência), então a
/// reconstrução montava `kn delivery --version <SHA>` e a entrega
/// morria em 404 (provado em produção, tulipa-infra#443).
///
/// Os comandos são montados pelo próprio `enqueue_and_spawn_kn` a
/// partir de tokens simples (sem espaços nem aspas), então a divisão
/// por espaços é exata. Registro sem comando gravado (legado) ou com
/// comando inutilizável cai na reconstrução anterior.
pub fn retry_kn_args(original: &crate::models::DispatchRecord) -> Vec<String> {
    if let Some(command) = original.command.as_deref() {
        if let Some(rest) = command.strip_prefix("kn ") {
            let args: Vec<String> = rest.split_whitespace().map(|s| s.to_string()).collect();
            if !args.is_empty() {
                return args;
            }
        }
    }
    if original.kind == "bump" {
        vec![
            "cascade".to_string(),
            "--kind".to_string(),
            "cargo".to_string(),
            "--package".to_string(),
            original.app.clone(),
            "--version".to_string(),
            original.version.clone(),
        ]
    } else {
        let workspace_task = crate::config::resolve_workspace_root()
            .unwrap_or_else(|_| std::path::PathBuf::from("."));
        crate::catalog::build_kn_dispatch_args(
            &workspace_task,
            &original.app,
            &original.version,
            &original.channel,
        )
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/dispatches/{id}/retry",
    params(
        ("id" = String, Path, description = "Identificador do dispatch a ser reexecutado"),
    ),
    responses(
        (status = 202, description = "Reexecução aceita e enfileirada", body = RetryResponse),
        (status = 404, description = "Dispatch original não encontrado")
    )
)]
pub async fn post_dispatch_retry(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<(StatusCode, Json<RetryResponse>), StatusCode> {
    let original = state
        .db
        .as_ref()
        .and_then(|db| db.get_dispatch_by_id(&id).ok().flatten())
        .ok_or(StatusCode::NOT_FOUND)?;

    let kn_args = retry_kn_args(&original);

    let app = original.app;
    let version = original.version;
    let channel = original.channel;
    let kind = original.kind;

    let new_dispatch_id = enqueue_and_spawn_kn(&state, &app, &version, &channel, &kind, kn_args);

    Ok((
        StatusCode::ACCEPTED,
        Json(RetryResponse {
            message: "Reexecução de dispatch enfileirada com sucesso".to_string(),
            original_dispatch_id: id,
            new_dispatch_id,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/healthz",
    responses(
        (status = 200, description = "Probe de vitalidade e integridade do Gossnab")
    )
)]
pub async fn get_healthz() -> &'static str {
    "OK"
}

#[utoipa::path(
    get,
    path = "/api/v1/queue",
    responses(
        (status = 200, description = "Fila integrada de CI/CD em tempo real", body = QueueResponse)
    )
)]
pub async fn get_queue(State(state): State<Arc<AppState>>) -> Json<QueueResponse> {
    // Fonte primária (Ticket #78): estado de CI persistido via webhook.
    if let Some(ref db) = state.db {
        if let Ok(records) = db.list_ci_state() {
            return Json(queue_response_from_state(&records));
        }
    }
    let jobs = state.active_jobs.read().unwrap();
    let mut queue: Vec<QueueItem> = jobs.values().cloned().collect();
    queue.sort_by(|a, b| a.app.cmp(&b.app).then_with(|| a.job_id.cmp(&b.job_id)));
    Json(QueueResponse {
        active_jobs_count: queue.len(),
        queue,
    })
}

/// Deriva a fila ativa do estado de CI persistido: apenas runs/jobs
/// em `running` ou `na fila`, com o status bruto da forja.
pub fn queue_response_from_state(records: &[crate::models::CiStateRecord]) -> QueueResponse {
    let mut queue: Vec<QueueItem> = records
        .iter()
        .filter(|r| r.status == "running" || r.status == "na fila")
        .map(|r| QueueItem {
            job_id: r
                .run_key
                .split(':')
                .nth(1)
                .unwrap_or(&r.run_key)
                .to_string(),
            app: r.repo.clone(),
            forge: "forgejo".to_string(),
            status: r.raw_status.clone(),
            job: r.title.clone(),
            commit: r.commit.clone(),
        })
        .collect();
    queue.sort_by(|a, b| a.app.cmp(&b.app).then_with(|| a.job_id.cmp(&b.job_id)));
    QueueResponse {
        active_jobs_count: queue.len(),
        queue,
    }
}

/// Monta a resposta de `/api/v1/ci/runs` a partir do estado persistido:
/// uma entrada por repo (a transição mais recente), ordenada por prioridade.
pub fn ci_runs_response_from_state(records: &[crate::models::CiStateRecord]) -> CiRunsResponse {
    let mut latest: std::collections::HashMap<&str, &crate::models::CiStateRecord> =
        std::collections::HashMap::new();
    for rec in records {
        let replace = match latest.get(rec.repo.as_str()) {
            None => true,
            Some(cur) => {
                (rec.updated_at.as_str(), rec.run_id) > (cur.updated_at.as_str(), cur.run_id)
            }
        };
        if replace {
            latest.insert(rec.repo.as_str(), rec);
        }
    }
    let mut entries: Vec<CiRunEntry> = latest
        .values()
        .map(|r| CiRunEntry {
            id: r.run_id,
            repo: r.repo.clone(),
            title: r.title.clone(),
            status: r.status.clone(),
            commit: r.commit.clone(),
            html_url: r.html_url.clone(),
            updated_at: r.updated_at.clone(),
            fetched_at: r.fetched_at.clone(),
        })
        .collect();
    entries.sort_by(|a, b| {
        ci_status_priority(&a.status)
            .cmp(&ci_status_priority(&b.status))
            .then_with(|| b.id.cmp(&a.id))
    });
    entries.truncate(100);
    let running = entries.iter().filter(|e| e.status == "running").count();
    let queued = entries.iter().filter(|e| e.status == "na fila").count();
    let ok = entries.iter().filter(|e| e.status == "ok").count();
    let failed = entries.iter().filter(|e| e.status == "falha").count();
    CiRunsResponse {
        total: entries.len(),
        running,
        queued,
        ok,
        failed,
        runs: entries,
        divergences_corrected: 0,
    }
}

/// Normaliza o status/conclusão do Forgejo/GitHub para os 4 rótulos compactos de CI.
pub fn normalize_ci_status(status: &str, conclusion: Option<&str>) -> &'static str {
    let st = status.trim().to_ascii_lowercase();
    let conc = conclusion.unwrap_or("").trim().to_ascii_lowercase();
    match st.as_str() {
        "running" | "in_progress" => "running",
        "waiting" | "queued" | "pending" => "na fila",
        "failure" | "error" | "cancelled" | "timed_out" | "action_required" => "falha",
        "success" => "ok",
        "completed" => match conc.as_str() {
            "success" | "" => "ok",
            _ => "falha",
        },
        _ => match conc.as_str() {
            "failure" | "error" | "cancelled" | "timed_out" => "falha",
            "success" => "ok",
            _ => "na fila",
        },
    }
}

fn ci_status_priority(label: &str) -> u8 {
    match label {
        "running" => 0,
        "na fila" => 1,
        "falha" => 2,
        _ => 3,
    }
}

/// Coleta runs de CI em paralelo (até 10 workers) e ordena por prioridade operacional.
pub fn collect_ci_runs_parallel<F>(
    repos: &[crate::forges::RepoForgeInfo],
    fetch: F,
) -> CiRunsResponse
where
    F: Fn(&crate::forges::RepoForgeInfo) -> Result<Vec<crate::forges::ForgeActionRun>, String>
        + Sync,
{
    use std::sync::atomic::{AtomicUsize, Ordering};

    if repos.is_empty() {
        return CiRunsResponse {
            total: 0,
            running: 0,
            queued: 0,
            ok: 0,
            failed: 0,
            runs: Vec::new(),
            divergences_corrected: 0,
        };
    }

    let next_idx = AtomicUsize::new(0);
    let workers = repos.len().min(10);
    let mut entries: Vec<CiRunEntry> = std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            handles.push(s.spawn(|| {
                let mut local = Vec::new();
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    let Some(info) = repos.get(idx) else {
                        break;
                    };
                    if let Some(r) = fetch(info)
                        .ok()
                        .and_then(|runs| runs.into_iter().max_by_key(|r| r.id))
                    {
                        let norm = normalize_ci_status(&r.status, None).to_string();
                        let short_sha = if r.head_sha.len() >= 7 {
                            r.head_sha[..7].to_string()
                        } else {
                            r.head_sha
                        };
                        local.push(CiRunEntry {
                            id: r.id,
                            repo: info.repo.clone(),
                            title: if r.title.is_empty() {
                                format!("{} @ {}", info.repo, short_sha)
                            } else {
                                r.title
                            },
                            status: norm,
                            commit: short_sha,
                            html_url: r.html_url,
                            updated_at: r.updated_at.or(r.created_at).unwrap_or_default(),
                            fetched_at: chrono::Utc::now().to_rfc3339(),
                        });
                    }
                }
                local
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });

    entries.sort_by(|a, b| {
        ci_status_priority(&a.status)
            .cmp(&ci_status_priority(&b.status))
            .then_with(|| b.id.cmp(&a.id))
    });
    entries.truncate(100);

    let running = entries.iter().filter(|e| e.status == "running").count();
    let queued = entries.iter().filter(|e| e.status == "na fila").count();
    let ok = entries.iter().filter(|e| e.status == "ok").count();
    let failed = entries.iter().filter(|e| e.status == "falha").count();

    CiRunsResponse {
        total: entries.len(),
        running,
        queued,
        ok,
        failed,
        runs: entries,
        divergences_corrected: 0,
    }
}

/// Atualiza o cache de runs de CI consultando a forja em paralelo.
pub fn refresh_ci_runs_cache(state: &Arc<AppState>) -> CiRunsResponse {
    let repos_to_query: Vec<crate::forges::RepoForgeInfo> = if let Some(ref db) = state.db {
        db.get_all_repos()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.forge.eq_ignore_ascii_case("gambi") && !r.is_mirror)
            .map(|r| crate::forges::RepoForgeInfo {
                provider: crate::forges::ForgeType::Forgejo,
                host: "gambi.2lp.in".to_string(),
                owner: r.slug.split('/').next().unwrap_or("lumen").to_string(),
                repo: r.name,
            })
            .collect()
    } else {
        Vec::new()
    };

    let client = crate::forges::ForgeClient::with_timeout(std::time::Duration::from_secs(10));
    let payload =
        collect_ci_runs_parallel(&repos_to_query, |info| client.fetch_actions_runs(info, 3));

    let mut cache = state.ci_runs_cache.write().unwrap();
    *cache = Some((std::time::Instant::now(), payload.clone()));
    payload
}

/// Seleciona apenas repositórios com webhook recente ou runs ativas (`running`/`na fila`),
/// evitando rajadas contra o Forgejo quando a fila de CI está ociosa.
pub fn select_repos_for_ci_refresh(state: &Arc<AppState>) -> Vec<crate::forges::RepoForgeInfo> {
    let mut targets: std::collections::HashSet<String> = {
        let mut dirty = state.ci_runs_dirty_repos.write().unwrap();
        dirty.drain().collect()
    };

    if let Some((_, ref cached)) = *state.ci_runs_cache.read().unwrap() {
        for run in &cached.runs {
            if run.status == "running" || run.status == "na fila" {
                targets.insert(run.repo.clone());
            }
        }
    }

    if targets.is_empty() {
        return Vec::new();
    }

    if let Some(ref db) = state.db {
        db.get_all_repos()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                r.forge.eq_ignore_ascii_case("gambi") && !r.is_mirror && targets.contains(&r.name)
            })
            .map(|r| crate::forges::RepoForgeInfo {
                provider: crate::forges::ForgeType::Forgejo,
                host: "gambi.2lp.in".to_string(),
                owner: r.slug.split('/').next().unwrap_or("lumen").to_string(),
                repo: r.name,
            })
            .collect()
    } else {
        targets
            .into_iter()
            .map(|repo| crate::forges::RepoForgeInfo {
                provider: crate::forges::ForgeType::Forgejo,
                host: "gambi.2lp.in".to_string(),
                owner: "lumen".to_string(),
                repo,
            })
            .collect()
    }
}

/// Atualiza no cache apenas os repositórios com atividade recente ou runs em andamento.
pub fn refresh_active_or_dirty_ci_runs(state: &Arc<AppState>) {
    let repos_to_query = select_repos_for_ci_refresh(state);
    if repos_to_query.is_empty() {
        return;
    }

    let queried_names: std::collections::HashSet<String> =
        repos_to_query.iter().map(|r| r.repo.clone()).collect();
    let client = crate::forges::ForgeClient::with_timeout(std::time::Duration::from_secs(10));
    let partial =
        collect_ci_runs_parallel(&repos_to_query, |info| client.fetch_actions_runs(info, 3));

    let mut cache = state.ci_runs_cache.write().unwrap();
    let mut merged: Vec<CiRunEntry> = match cache.as_ref() {
        Some((_, existing)) => existing
            .runs
            .iter()
            .filter(|r| !queried_names.contains(&r.repo))
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    merged.extend(partial.runs);

    let priority = |s: &str| match s {
        "running" => 0,
        "na fila" => 1,
        "falha" => 2,
        _ => 3,
    };
    merged.sort_by(|a, b| {
        priority(&a.status)
            .cmp(&priority(&b.status))
            .then_with(|| b.id.cmp(&a.id))
    });

    let running = merged.iter().filter(|r| r.status == "running").count();
    let queued = merged.iter().filter(|r| r.status == "na fila").count();
    let ok = merged.iter().filter(|r| r.status == "ok").count();
    let failed = merged.iter().filter(|r| r.status == "falha").count();
    let total = merged.len();

    *cache = Some((
        std::time::Instant::now(),
        CiRunsResponse {
            total,
            running,
            queued,
            ok,
            failed,
            runs: merged,
            divergences_corrected: 0,
        },
    ));
}

#[utoipa::path(
    get,
    path = "/api/v1/ci/runs",
    responses(
        (status = 200, description = "Lista compacta de runs de CI (ok, running, na fila, falha)", body = CiRunsResponse)
    )
)]
pub async fn get_ci_runs(State(state): State<Arc<AppState>>) -> Json<CiRunsResponse> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REFRESHING: AtomicBool = AtomicBool::new(false);

    // Fonte primária (Ticket #78): estado persistido via webhook, sem polling.
    if let Some(ref db) = state.db {
        if let Ok(records) = db.list_ci_state() {
            let mut resp = ci_runs_response_from_state(&records);
            resp.divergences_corrected = state.ci_reconcile.read().unwrap().divergences_corrected;
            return Json(resp);
        }
    }

    let cached_payload = {
        let cache = state.ci_runs_cache.read().unwrap();
        cache
            .as_ref()
            .map(|(cached_at, payload)| (cached_at.elapsed(), payload.clone()))
    };

    if let Some((elapsed, payload)) = cached_payload {
        if elapsed >= std::time::Duration::from_secs(300)
            && REFRESHING
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let state_clone = Arc::clone(&state);
            tokio::spawn(async move {
                let _ =
                    tokio::task::spawn_blocking(move || refresh_ci_runs_cache(&state_clone)).await;
                REFRESHING.store(false, Ordering::Release);
            });
        }
        return Json(payload);
    }

    let state_clone = Arc::clone(&state);
    let resp = tokio::task::spawn_blocking(move || refresh_ci_runs_cache(&state_clone))
        .await
        .unwrap_or(CiRunsResponse {
            total: 0,
            running: 0,
            queued: 0,
            ok: 0,
            failed: 0,
            runs: Vec::new(),
            divergences_corrected: 0,
        });

    Json(resp)
}

pub fn sync_actions_runs_for_repo(
    state: &Arc<AppState>,
    info: &crate::forges::RepoForgeInfo,
    limit: usize,
) -> Result<usize, String> {
    let client = crate::forges::ForgeClient::new();
    let runs = client.fetch_actions_runs(info, limit)?;
    let app_name = info.repo.clone();
    let forge_name = info.forge_name().to_string();

    let mut active = state.active_jobs.write().unwrap();
    let mut updated = 0;

    // Purga do estado quaisquer jobs concluídos desse repo
    active.retain(|_k, v| {
        if v.app == app_name {
            if let Some(r) = runs.iter().find(|r| r.id.to_string() == v.job_id) {
                return r.status == "waiting" || r.status == "running" || r.status == "in_progress";
            }
        }
        true
    });

    for run in runs {
        if run.status == "waiting" || run.status == "running" || run.status == "in_progress" {
            let job_id = run.id.to_string();
            active.insert(
                job_id.clone(),
                QueueItem {
                    job_id,
                    app: app_name.clone(),
                    forge: forge_name.clone(),
                    status: run.status,
                    job: run.title,
                    commit: if run.head_sha.len() >= 7 {
                        run.head_sha[..7].to_string()
                    } else {
                        run.head_sha
                    },
                },
            );
            updated += 1;
        }
    }

    Ok(updated)
}

/// Cancela runs obsoletas na mesma branch de um repositório após um push mais recente
pub fn cancel_obsolete_runs_for_push(
    info: &crate::forges::RepoForgeInfo,
    branch: &str,
    new_sha: &str,
) -> Result<usize, String> {
    let client = crate::forges::ForgeClient::new();
    let runs = client.fetch_actions_runs(info, 30)?;
    let to_cancel = crate::forges::find_obsolete_runs_to_cancel(&runs, branch, new_sha);

    let mut cancelled_count = 0;
    for run in to_cancel {
        eprintln!(
            "★ [AUTO-CANCEL] cancelando run obsoleta #{} ({}) na branch '{}' superada pelo commit {}",
            run.id, run.title, branch, new_sha
        );
        if let Err(e) = client.cancel_action_run(info, run.id) {
            eprintln!("★ [AUTO-CANCEL] aviso ao cancelar run #{}: {}", run.id, e);
        } else {
            cancelled_count += 1;
        }
    }

    Ok(cancelled_count)
}

/// Recolhe dispatches órfãos (Ticket #81). `max_age = None` recolhe
/// todos os `pending`/`running` (caso do boot: nenhum processo executor
/// sobrevive ao restart). Retorna quantos foram recolhidos e registra em log.
pub fn reap_orphan_dispatches(state: &AppState, max_age: Option<std::time::Duration>) -> usize {
    let Some(ref db) = state.db else {
        return 0;
    };
    let cutoff = max_age.map(|age| {
        (chrono::Utc::now() - chrono::Duration::from_std(age).unwrap_or_default()).to_rfc3339()
    });
    // Ticket #85: identifica os presos antes do recolhimento para
    // notificar um a um (dedup por dispatch_id no notificador).
    let stuck: Vec<DispatchRecord> = db
        .list_dispatches(None, None, None, 500)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| {
            (d.status == "pending" || d.status == "running")
                && match cutoff.as_deref() {
                    Some(cut) => d.updated_at.as_str() < cut,
                    None => true,
                }
        })
        .collect();
    match db.reap_orphan_dispatches(cutoff.as_deref()) {
        Ok(n) => {
            if n > 0 {
                eprintln!(
                    "★ [REAPER] {} dispatch(es) órfão(s) recolhido(s) como failed",
                    n
                );
                let now = chrono::Utc::now().timestamp();
                for rec in &stuck {
                    let event = crate::notifications::NotificationEvent::dispatch_stuck(
                        rec,
                        state.notifier.detail_url(&rec.id).as_deref(),
                        now,
                    );
                    crate::notifications::notify_and_log(&state.notifier, &event, now);
                }
            }
            n
        }
        Err(e) => {
            eprintln!("★ [REAPER] erro ao recolher órfãos: {}", e);
            0
        }
    }
}

/// Despacha um pacote cuja janela de debounce fechou (Ticket #103):
/// executa exatamente os despachos que o handler do webhook fazia no
/// primeiro evento — artefato de staging + `kn delivery` (generic),
/// cascata cargo e cascata de imagem de CI.
fn dispatch_package_now(state: &Arc<AppState>, pending: &package_debounce::PendingPackageDispatch) {
    let app = &pending.app;
    let version = &pending.version;
    let channel = &pending.channel;

    // 1. Crates Cargo no registry Gambi -> bump em cascata (aceita estáveis e -dev)
    if pending.pkg_type.eq_ignore_ascii_case("cargo") {
        enqueue_and_spawn_kn(
            state,
            app,
            version,
            channel,
            "bump",
            vec![
                "cascade".to_string(),
                "--kind".to_string(),
                "cargo".to_string(),
                "--package".to_string(),
                app.clone(),
                "--version".to_string(),
                version.clone(),
            ],
        );
        return;
    }

    // 2. Pacote generic/container -> CD via `kn delivery`
    {
        let art = StagingArtifact {
            id: uuid::Uuid::new_v4(),
            app: app.clone(),
            version: version.clone(),
            channel: channel.clone(),
            commit_sha: "head".to_string(),
            file_name: format!("{}-{}.tar.gz", app, version),
            sha256: "".to_string(),
            staging_download_url: format!(
                "https://gambi.2lp.in/api/packages/lumen/generic/{}/{}/{}-{}.tar.gz",
                app, version, app, version
            ),
        };
        if let Some(ref db) = state.db {
            let _ = db.upsert_staging_artifact(&art);
        }
        let mut artifacts = state.staging_artifacts.write().unwrap();
        artifacts.push(art);
    }

    let workspace_task =
        crate::config::resolve_workspace_root().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let kn_args = crate::catalog::build_kn_dispatch_args(&workspace_task, app, version, channel);
    enqueue_and_spawn_kn(state, app, version, channel, "cd", kn_args);

    // 3. Ferramentas base do gost-ci (cccp, lunokhod, gossnab, kombinat) -> rebuild gost-ci / gossnab
    if should_trigger_ci_image_cascade(app) {
        enqueue_and_spawn_kn(
            state,
            app,
            version,
            channel,
            "bump",
            vec![
                "cascade".to_string(),
                "--kind".to_string(),
                "ci-image".to_string(),
                "--package".to_string(),
                app.clone(),
                "--version".to_string(),
                version.clone(),
            ],
        );
    }
}

/// Borda final do debounce de pacotes (Ticket #103): despacha os
/// pacotes cuja janela de silêncio fechou até `now`. Retorna quantos
/// pacotes foram despachados. O daemon chama a cada poucos segundos;
/// os testes chamam com o instante que quiserem simular.
pub fn flush_due_package_dispatches_at(state: &Arc<AppState>, now: std::time::Instant) -> usize {
    let due = {
        let mut debouncer = state.package_debounce.write().unwrap();
        debouncer.take_due(now)
    };
    let count = due.len();
    for pending in &due {
        eprintln!(
            "★ [WEBHOOK/FORGEJO] janela de silêncio fechada para '{}' ({}): {} evento(s) agrupados, despachando com o pacote completo",
            pending.app, pending.version, pending.events
        );
        dispatch_package_now(state, pending);
    }
    count
}

/// Flush do debounce usando o relógio atual (ver
/// [`flush_due_package_dispatches_at`]).
pub fn flush_due_package_dispatches(state: &Arc<AppState>) -> usize {
    flush_due_package_dispatches_at(state, std::time::Instant::now())
}

#[utoipa::path(
    get,
    path = "/api/v1/artifacts/pending-cd",
    responses(
        (status = 200, description = "Lista de artefatos de staging pendentes para CD", body = Vec<StagingArtifact>)
    )
)]
pub async fn get_pending_cd(State(state): State<Arc<AppState>>) -> Json<Vec<StagingArtifact>> {
    // Fonte persistida (Ticket #81): restart não perde pendências de CD.
    if let Some(ref db) = state.db {
        if let Ok(arts) = db.list_staging_artifacts() {
            return Json(arts);
        }
    }
    let artifacts = state.staging_artifacts.read().unwrap();
    Json(artifacts.clone())
}

#[utoipa::path(
    post,
    path = "/api/v1/events/deployment",
    request_body = DeploymentEvent,
    responses(
        (status = 200, description = "Deploy e purga de staging confirmados"),
        (status = 400, description = "JSON sintaticamente inválido"),
        (status = 422, description = "Payload fora do contrato: campo desconhecido (deny_unknown_fields), campo obrigatório ausente ou tipo errado; a mensagem nomeia o problema e nenhum artefato é removido")
    )
)]
pub async fn post_deployment_event(
    State(state): State<Arc<AppState>>,
    Json(event): Json<DeploymentEvent>,
) -> &'static str {
    // Ticket #86: deployment com sucesso publica a release do app,
    // com snapshot do artefato de staging (SHA-256 e URL reais)
    // ANTES da purga. Sem artefato correspondente, nada é publicado:
    // sem dado real, não há versão a anunciar.
    if event.status == "success" {
        let artifact = find_staging_artifact(&state, &event.artifact_id);
        if let Some(art) = artifact {
            let release = AppRelease {
                app: event.app.clone(),
                version: event.version.clone(),
                channel: event.channel.clone(),
                sha256: art.sha256,
                download_url: art.staging_download_url,
                published_at: chrono::Utc::now().to_rfc3339(),
            };
            if let Some(ref db) = state.db {
                let _ = db.insert_app_release(&release);
            }
            state.app_releases.write().unwrap().push(release);
        }
    }
    if let Some(ref db) = state.db {
        let _ = db.insert_deployment(&event);
        let _ = db.delete_staging_artifact(&event.artifact_id);
    }
    let mut artifacts = state.staging_artifacts.write().unwrap();
    artifacts.retain(|a| a.id != event.artifact_id);
    let mut deps = state.deployments.write().unwrap();
    deps.push(event);
    "OK"
}

/// Localiza um artefato de staging pelo id (banco primeiro, memória
/// como fallback — mesmo padrão de `get_pending_cd`, Ticket #81).
fn find_staging_artifact(state: &AppState, id: &uuid::Uuid) -> Option<StagingArtifact> {
    if let Some(ref db) = state.db {
        if let Ok(arts) = db.list_staging_artifacts() {
            if let Some(art) = arts.into_iter().find(|a| &a.id == id) {
                return Some(art);
            }
        }
    }
    state
        .staging_artifacts
        .read()
        .unwrap()
        .iter()
        .find(|a| &a.id == id)
        .cloned()
}

/// Releases registradas (banco primeiro, memória como fallback).
fn load_app_releases(state: &AppState) -> Vec<AppRelease> {
    if let Some(ref db) = state.db {
        if let Ok(rels) = db.list_app_releases() {
            return rels;
        }
    }
    state.app_releases.read().unwrap().clone()
}

/// Release vigente de um app num canal: a última registrada.
fn latest_release(releases: &[AppRelease], app: &str, channel: &str) -> Option<AppRelease> {
    releases
        .iter()
        .rev()
        .find(|r| r.app == app && r.channel == channel)
        .cloned()
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateQuery {
    pub channel: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/apps/{slug}/update",
    params(
        ("slug" = String, Path, description = "Slug do aplicativo"),
        ("channel" = Option<String>, Query, description = "Canal de distribuição (padrão: stable)"),
    ),
    responses(
        (status = 200, description = "Informações de atualização para o app e canal solicitado, da release registrada mais recente", body = AppUpdateResponse),
        (status = 404, description = "Nenhuma release registrada para este app neste canal")
    )
)]
pub async fn get_app_update(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(slug): axum::extract::Path<String>,
    axum::extract::Query(query): axum::extract::Query<UpdateQuery>,
) -> Result<Json<AppUpdateResponse>, StatusCode> {
    let channel = query.channel.unwrap_or_else(|| "stable".to_string());
    let releases = load_app_releases(&state);
    let release = latest_release(&releases, &slug, &channel).ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(AppUpdateResponse {
        app: release.app,
        channel: release.channel,
        latest_version: release.version,
        download_url: release.download_url,
        sha256: release.sha256,
        published_at: release.published_at,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/catalog",
    responses(
        (status = 200, description = "Catálogo consolidado de aplicativos e repositórios do ecossistema", body = CatalogResponse)
    )
)]
pub async fn get_catalog(State(state): State<Arc<AppState>>) -> Json<CatalogResponse> {
    let repos: Vec<RepoEntry> = if let Some(ref db) = state.db {
        db.get_all_repos().unwrap_or_else(|_| {
            state
                .catalog_repos
                .read()
                .unwrap()
                .values()
                .cloned()
                .collect()
        })
    } else {
        state
            .catalog_repos
            .read()
            .unwrap()
            .values()
            .cloned()
            .collect()
    };
    // Ticket #86: apps derivados das releases registradas (mesma
    // fonte de `get_app_update`).
    let releases = load_app_releases(&state);
    let apps = catalog_apps_from_releases(&releases, &repos);
    Json(CatalogResponse { apps, repos })
}

/// Deriva os `apps` do catálogo das releases registradas: uma
/// entrada por app, com a release mais recente dele; nome e
/// descrição vêm do `RepoEntry` catalogado correspondente, quando
/// existe. Função pura, sem I/O (GOST-27).
pub fn catalog_apps_from_releases(releases: &[AppRelease], repos: &[RepoEntry]) -> Vec<CatalogApp> {
    let mut latest_by_app: std::collections::HashMap<String, AppRelease> =
        std::collections::HashMap::new();
    for rel in releases {
        latest_by_app.insert(rel.app.clone(), rel.clone());
    }
    let mut apps: Vec<CatalogApp> = latest_by_app
        .into_values()
        .map(|rel| {
            let repo = repos
                .iter()
                .find(|r| r.name == rel.app || r.slug.rsplit('/').next() == Some(rel.app.as_str()));
            CatalogApp {
                slug: rel.app.clone(),
                name: repo
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rel.app.clone()),
                description: repo.map(|r| r.description.clone()).unwrap_or_default(),
                latest_version: rel.version,
                channel: rel.channel,
                download_url: rel.download_url,
            }
        })
        .collect();
    apps.sort_by(|a, b| a.slug.cmp(&b.slug));
    apps
}

#[utoipa::path(
    post,
    path = "/api/v1/catalog/ingest",
    request_body = Vec<RepoEntry>,
    responses(
        (status = 200, description = "Ingestão de repositórios no catálogo concluída")
    )
)]
pub async fn post_catalog_ingest(
    State(state): State<Arc<AppState>>,
    Json(repos): Json<Vec<RepoEntry>>,
) -> StatusCode {
    if let Some(ref db) = state.db {
        let _ = db.upsert_repos(&repos);
    }
    let mut catalog = state.catalog_repos.write().unwrap();
    for repo in repos {
        catalog.insert(repo.slug.clone(), repo);
    }
    StatusCode::OK
}

#[utoipa::path(
    post,
    path = "/api/v1/repos/{owner}/{repo}/hooks",
    params(
        ("owner" = String, Path, description = "Proprietário ou organização do repositório"),
        ("repo" = String, Path, description = "Nome do repositório"),
    ),
    request_body = RepoHookRegistration,
    responses(
        (status = 201, description = "Webhook do repositório cadastrado com sucesso")
    )
)]
pub async fn post_repo_hook(
    State(state): State<Arc<AppState>>,
    axum::extract::Path((owner, repo)): axum::extract::Path<(String, String)>,
    Json(reg): Json<RepoHookRegistration>,
) -> StatusCode {
    let slug = format!("{}/{}", owner, repo);
    let mut hooks = state.repo_hooks.write().unwrap();
    hooks.entry(slug).or_default().push(reg);
    StatusCode::CREATED
}

#[utoipa::path(
    get,
    path = "/api/v1/repos/{owner}/{repo}/health",
    params(
        ("owner" = String, Path, description = "Proprietário ou organização do repositório"),
        ("repo" = String, Path, description = "Nome do repositório"),
    ),
    responses(
        (status = 200, description = "Diagnóstico de saúde e estado do repositório", body = RepoHealthResponse)
    )
)]
pub async fn get_repo_health(
    State(state): State<Arc<AppState>>,
    axum::extract::Path((owner, repo)): axum::extract::Path<(String, String)>,
) -> Json<RepoHealthResponse> {
    let slug = format!("{}/{}", owner, repo);
    let cataloged = state.catalog_repos.read().unwrap().contains_key(&slug);
    let hooks_configured = state
        .repo_hooks
        .read()
        .unwrap()
        .get(&slug)
        .map(|h| !h.is_empty())
        .unwrap_or(false);
    Json(RepoHealthResponse {
        repo: slug,
        cataloged,
        hooks_configured,
        last_checked_at: chrono::Utc::now().to_rfc3339(),
    })
}

/// Retorna `true` apenas para versões SemVer estáveis/taggeadas (`X.Y.Z` ou `vX.Y.Z`).
/// Rejeita `-dev`, `nightly`, `-alpha`, `-beta`, `-rc` e build metadata (`+...`).
pub fn is_tagged_stable_version(version: &str) -> bool {
    let trimmed = version.trim();
    let clean = trimmed.strip_prefix('v').unwrap_or(trimmed);
    if clean.is_empty() || clean.contains('-') || clean.contains('+') {
        return false;
    }
    let parts: Vec<&str> = clean.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

pub fn enqueue_and_spawn_kn(
    state: &Arc<AppState>,
    app: &str,
    version: &str,
    channel: &str,
    kind: &str,
    kn_args: Vec<String>,
) -> String {
    let now = chrono::Utc::now().to_rfc3339();
    let dispatch_id = format!("disp-{}", uuid::Uuid::new_v4());
    let command_str = format!("kn {}", kn_args.join(" "));

    let record = DispatchRecord {
        id: dispatch_id.clone(),
        app: app.to_string(),
        version: version.to_string(),
        channel: channel.to_string(),
        kind: kind.to_string(),
        command: Some(command_str),
        status: "pending".to_string(),
        error_message: None,
        log_output: None,
        duration_ms: None,
        created_at: now.clone(),
        updated_at: now,
    };

    if let Some(ref db) = state.db {
        let _ = db.insert_dispatch(&record);
    }

    let id_task = dispatch_id.clone();
    let db_task = state.db.clone();
    // Ticket #85: a transição final observada aqui é o ponto de
    // disparo das notificações de despacho.
    let notifier_task = state.notifier.clone();
    let app_task = app.to_string();
    let version_task = version.to_string();
    let kind_task = kind.to_string();

    tokio::spawn(async move {
        if let Some(ref db) = db_task {
            let _ = db.update_dispatch_status(&id_task, "running", None);
        }
        let started = std::time::Instant::now();
        let mut cmd = tokio::process::Command::new("kn");
        cmd.args(&kn_args);

        // Captura em fluxo com flush parcial e teto (Ticket #87): o log vai
        // sendo gravado durante a execução, não só ao fim do processo.
        match capture_process_output(&db_task, &id_task, cmd, dispatch_log_max_bytes()).await {
            Ok(out) => {
                let duration_ms = started.elapsed().as_millis() as i64;
                let clean_log = out.log.clone();

                if out.success {
                    if let Some(ref db) = db_task {
                        let _ = db.update_dispatch_result(
                            &id_task,
                            "success",
                            None,
                            Some(&clean_log),
                            Some(duration_ms),
                        );
                    }
                    let rec = DispatchRecord {
                        id: id_task.clone(),
                        app: app_task.clone(),
                        version: version_task.clone(),
                        kind: kind_task.clone(),
                        status: "success".to_string(),
                        ..Default::default()
                    };
                    let event = crate::notifications::NotificationEvent::dispatch_succeeded(
                        &rec,
                        kind_task == "cd",
                        chrono::Utc::now().timestamp(),
                    );
                    crate::notifications::notify_async(notifier_task.clone(), event).await;
                } else {
                    let err_raw = if out.stderr.trim().is_empty() {
                        if out.stdout.trim().is_empty() {
                            format!("Comando encerrou com código de falha: {:?}", out.code)
                        } else {
                            out.stdout.clone()
                        }
                    } else {
                        out.stderr.clone()
                    };
                    let clean_err = sanitize_log_output(&err_raw);
                    if let Some(ref db) = db_task {
                        let _ = db.update_dispatch_result(
                            &id_task,
                            "failed",
                            Some(&clean_err),
                            Some(&clean_log),
                            Some(duration_ms),
                        );
                    }
                    let rec = DispatchRecord {
                        id: id_task.clone(),
                        app: app_task.clone(),
                        version: version_task.clone(),
                        kind: kind_task.clone(),
                        status: "failed".to_string(),
                        error_message: Some(clean_err),
                        ..Default::default()
                    };
                    let event = crate::notifications::NotificationEvent::dispatch_failed(
                        &rec,
                        notifier_task.detail_url(&id_task).as_deref(),
                        chrono::Utc::now().timestamp(),
                    );
                    crate::notifications::notify_async(notifier_task.clone(), event).await;
                }
            }
            Err(e) => {
                let duration_ms = started.elapsed().as_millis() as i64;
                let err = sanitize_log_output(&format!("Falha ao invocar kn: {}", e));
                if let Some(ref db) = db_task {
                    let _ = db.update_dispatch_result(
                        &id_task,
                        "failed",
                        Some(&err),
                        Some(&err),
                        Some(duration_ms),
                    );
                }
                let rec = DispatchRecord {
                    id: id_task.clone(),
                    app: app_task.clone(),
                    version: version_task.clone(),
                    kind: kind_task.clone(),
                    status: "failed".to_string(),
                    error_message: Some(err),
                    ..Default::default()
                };
                let event = crate::notifications::NotificationEvent::dispatch_failed(
                    &rec,
                    notifier_task.detail_url(&id_task).as_deref(),
                    chrono::Utc::now().timestamp(),
                );
                crate::notifications::notify_async(notifier_task.clone(), event).await;
            }
        }
    });

    dispatch_id
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/forgejo",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook Forgejo aceito para processamento assíncrono")
    )
)]
pub async fn post_forgejo_webhook(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    // Autenticação do segmento webhook-forgejo (Ticket #83): com a
    // autenticação armada, o segredo compartilhado é obrigatório e a
    // assinatura HMAC do corpo é verificada em tempo constante;
    // sem segredo configurado, fail-closed (503); assinatura inválida,
    // 401 sem fallback anônimo.
    if state.auth.armed {
        let Some(secret) = state.auth.forgejo_webhook_secret.as_deref() else {
            return StatusCode::SERVICE_UNAVAILABLE;
        };
        if !crate::auth::verify_forgejo_signature(secret, &body, &headers) {
            return StatusCode::UNAUTHORIZED;
        }
    }
    let payload: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(payload) => payload,
        Err(_) => return StatusCode::BAD_REQUEST,
    };
    let repo_name = payload["repository"]["full_name"]
        .as_str()
        .or_else(|| payload["package"]["name"].as_str())
        .unwrap_or("unknown");
    let event_kind = if payload.get("package").is_some() {
        "package"
    } else if payload.get("workflow_job").is_some() {
        "workflow_job"
    } else if payload.get("release").is_some() {
        "release"
    } else if payload.get("commits").is_some() {
        "push"
    } else {
        "other"
    };
    eprintln!(
        "★ [WEBHOOK/FORGEJO] recebido evento='{}' alvo='{}'",
        event_kind, repo_name
    );

    if let Some(job) = payload.get("workflow_job") {
        let app = payload["repository"]["name"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        let job_id = job["id"].to_string();
        let status = job["status"].as_str().unwrap_or("in_progress").to_string();
        let job_name = job["name"].as_str().unwrap_or("job").to_string();
        let commit = job["head_sha"].as_str().unwrap_or("").to_string();

        let mut active = state.active_jobs.write().unwrap();
        if status == "completed" {
            active.remove(&job_id);
        } else {
            active.insert(
                job_id.clone(),
                QueueItem {
                    job_id: job_id.clone(),
                    app: app.clone(),
                    forge: "forgejo".to_string(),
                    status: status.clone(),
                    job: job_name.clone(),
                    commit: commit.clone(),
                },
            );
        }
        drop(active);

        // Persistência da transição (Ticket #78): o webhook é a fonte primária.
        if let Some(ref db) = state.db {
            let job_id_num: u64 = job["id"].as_u64().unwrap_or(0);
            let run_id: u64 = job["run_id"].as_u64().unwrap_or(job_id_num);
            let conclusion = job["conclusion"].as_str();
            let normalized = normalize_ci_status(&status, conclusion).to_string();
            let short_sha = if commit.len() >= 7 {
                commit[..7].to_string()
            } else {
                commit.clone()
            };
            let updated_at = job["updated_at"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
            let _ = db.upsert_ci_state(&crate::models::CiStateRecord {
                repo: app.clone(),
                run_key: format!("job:{}", job_id_num),
                run_id,
                title: job_name.clone(),
                status: normalized,
                raw_status: status.clone(),
                commit: short_sha,
                html_url: job["html_url"].as_str().unwrap_or("").to_string(),
                updated_at,
                fetched_at: String::new(),
            });
        }
    }

    // workflow_run: conclusão da run fecha os jobs ativos daquela run (Ticket #78)
    if let Some(run) = payload.get("workflow_run") {
        let app = payload["repository"]["name"]
            .as_str()
            .unwrap_or("unknown")
            .to_string();
        let run_id: u64 = run["id"].as_u64().unwrap_or(0);
        let status = run["status"].as_str().unwrap_or("").to_string();
        let conclusion = run["conclusion"].as_str();
        let normalized = normalize_ci_status(&status, conclusion).to_string();
        let commit_raw = run["head_sha"].as_str().unwrap_or("").to_string();
        let short_sha = if commit_raw.len() >= 7 {
            commit_raw[..7].to_string()
        } else {
            commit_raw
        };
        let updated_at = run["updated_at"]
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
        if let Some(ref db) = state.db {
            let _ = db.upsert_ci_state(&crate::models::CiStateRecord {
                repo: app.clone(),
                run_key: format!("run:{}", run_id),
                run_id,
                title: run["name"]
                    .as_str()
                    .or_else(|| run["display_title"].as_str())
                    .unwrap_or("workflow")
                    .to_string(),
                status: normalized.clone(),
                raw_status: status.clone(),
                commit: short_sha,
                html_url: run["html_url"].as_str().unwrap_or("").to_string(),
                updated_at: updated_at.clone(),
                fetched_at: String::new(),
            });
            if status == "completed" {
                let _ =
                    db.close_ci_state_for_run(&app, run_id, &normalized, "completed", &updated_at);
            }
        }
    }

    // Auto-cancellation de runs obsoletas da mesma branch em eventos de push
    if payload.get("commits").is_some() || event_kind == "push" {
        let repo_owner = payload["repository"]["owner"]["login"]
            .as_str()
            .or_else(|| payload["repository"]["owner"]["username"].as_str())
            .unwrap_or("lumen");
        let repo_short_name = payload["repository"]["name"].as_str().unwrap_or("");
        let branch = payload["ref"].as_str().unwrap_or("");
        let after_sha = payload["after"]
            .as_str()
            .or_else(|| payload["head_commit"]["id"].as_str())
            .unwrap_or("");

        if !repo_short_name.is_empty() {
            state
                .ci_runs_dirty_repos
                .write()
                .unwrap()
                .insert(repo_short_name.to_string());
        }

        if !repo_short_name.is_empty() && !branch.is_empty() && !after_sha.is_empty() {
            let forge_info = crate::forges::RepoForgeInfo {
                provider: crate::forges::ForgeType::Forgejo,
                host: "gambi.2lp.in".to_string(),
                owner: repo_owner.to_string(),
                repo: repo_short_name.to_string(),
            };
            let info_clone = forge_info.clone();
            let branch_str = branch.to_string();
            let sha_str = after_sha.to_string();
            let state_clone = Arc::clone(&state);

            // Executa em background para não travar o webhook
            tokio::task::spawn_blocking(move || {
                match cancel_obsolete_runs_for_push(&info_clone, &branch_str, &sha_str) {
                    Ok(count) if count > 0 => {
                        eprintln!(
                            "★ [WEBHOOK/FORGEJO] canceladas {} run(s) obsoleta(s) para {} na branch {}",
                            count, info_clone.repo, branch_str
                        );
                        let _ = sync_actions_runs_for_repo(&state_clone, &info_clone, 30);
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("★ [WEBHOOK/FORGEJO] erro no auto-cancel: {}", e),
                }
            });
        }
    }

    if let Some(pkg) = payload.get("package") {
        let action = payload["action"].as_str().unwrap_or("");
        let app = pkg["name"]
            .as_str()
            .or_else(|| payload["repository"]["name"].as_str())
            .unwrap_or("unknown")
            .to_string();
        let version = pkg["version"].as_str().unwrap_or("0.1.0").to_string();
        let pkg_type = pkg["type"]
            .as_str()
            .or_else(|| pkg["package_type"].as_str())
            .unwrap_or("generic");

        // Forgejo dispara 'created' para pacotes Cargo e genéricos.
        // Em containers Docker, pode disparar 'created' e 'published' sucessivos.
        // Aceitamos tanto 'created' quanto 'published'; os eventos são
        // agrupados pelo debounce de borda final (Ticket #103) abaixo.
        if !matches!(action, "created" | "published") {
            eprintln!(
                "★ [WEBHOOK/FORGEJO] ignorando ação de pacote não suportada '{}' para '{}' (tipo: '{}')",
                action, repo_name, pkg_type
            );
            return StatusCode::ACCEPTED;
        }

        // Ignora camadas intermediárias do Kaniko, imagens container, tag latest, digests e libs estáticas C-ABI
        if crate::convergence::is_ignored_package_artifact(&app, pkg_type, &version) {
            eprintln!(
                "★ [WEBHOOK/FORGEJO] ignorando artefato interno/container '{}' (tipo: '{}', versao: '{}')",
                app, pkg_type, version
            );
            return StatusCode::ACCEPTED;
        }
        let channel = if version.contains("dev") || version.contains("nightly") {
            "nightly".to_string()
        } else {
            "stable".to_string()
        };

        // Debounce de borda final (Ticket #103): a CI sobe os arquivos
        // do pacote em laço rápido, um webhook por arquivo. Em vez de
        // despachar no primeiro evento (lista parcial) e descartar os
        // seguintes, o evento só renova a janela do pacote; o dispatch
        // nasce uma única vez, quando a janela de silêncio fecha, em
        // `flush_due_package_dispatches` — com o pacote completo.
        let is_new = {
            let mut debouncer = state.package_debounce.write().unwrap();
            debouncer.note_event(
                &app,
                &version,
                pkg_type,
                &channel,
                std::time::Instant::now(),
            )
        };
        eprintln!(
            "★ [WEBHOOK/FORGEJO] pacote '{}' ({}) registrado no debounce ({})",
            app,
            version,
            if is_new {
                "nova janela"
            } else {
                "janela renovada"
            }
        );
    }

    // 4. Releases taggeadas de GOST ou perfis (`gost`, `gost-profile-*`) -> bump GOSTVER + `cccp repo assemble`
    if let Some(rel) = payload.get("release") {
        let action = payload["action"].as_str().unwrap_or("");
        let is_prerelease = rel["prerelease"].as_bool().unwrap_or(false);
        let repo_name = payload["repository"]["name"].as_str().unwrap_or("");
        let tag_name = rel["tag_name"].as_str().unwrap_or("");
        if matches!(action, "published" | "released" | "created")
            && !is_prerelease
            && (repo_name == "gost" || repo_name.starts_with("gost-profile-"))
            && is_tagged_stable_version(tag_name)
        {
            enqueue_and_spawn_kn(
                &state,
                repo_name,
                tag_name,
                "stable",
                "bump",
                vec![
                    "cascade".to_string(),
                    "--kind".to_string(),
                    "gost".to_string(),
                    "--package".to_string(),
                    repo_name.to_string(),
                    "--version".to_string(),
                    tag_name.to_string(),
                ],
            );
        }
    }

    StatusCode::ACCEPTED
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/github",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook GitHub aceito; check_suite verde de repo catalogado despacha o publish da dev pro Kombinat; o evento ci_ready (notificação explícita com manifesto, Ticket #111; autenticação OIDC do GitHub Actions, Ticket #119) despacha a CD do SHA, uma única vez por (repo, SHA)"),
        (status = 400, description = "Manifesto ci_ready recusado na validação, com o erro nomeado ERR_CI_READY_*"),
        (status = 401, description = "Autenticação recusada: assinatura X-Hub-Signature-256 ausente ou inválida (check_suite) ou token OIDC ausente, inválido, sem vínculo com o manifesto ou em replay (ci_ready), com o erro nomeado ERR_CI_READY_OIDC_*"),
        (status = 503, description = "Fail-closed: segredo do webhook não configurado (check_suite) ou JWKS do GitHub indisponível (ci_ready)")
    )
)]
pub async fn post_github_webhook(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    let secret = std::env::var("GOSSNAB_GITHUB_WEBHOOK_SECRET").ok();
    let event = headers.get("x-github-event").and_then(|v| v.to_str().ok());
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok());
    if event == Some("ci_ready") {
        // Autenticação OIDC do GitHub Actions (Ticket #119): o
        // token efêmero do run no header Authorization, validado
        // contra o JWKS do GitHub — sem segredo compartilhado.
        let authorization = headers.get("authorization").and_then(|v| v.to_str().ok());
        let (status, _decision, _err) = crate::github_webhook::handle_ci_ready_webhook(
            &state,
            authorization,
            &body,
            crate::github_webhook::production_jwks_source(),
            chrono::Utc::now().timestamp(),
        );
        return status;
    }
    let (status, _decision) = crate::github_webhook::handle_github_webhook(
        &state,
        secret.as_deref(),
        event,
        signature,
        &body,
    );
    status
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/github/recover",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Manifesto buscado na URL padronizada e decisão aplicada (o mesmo despacho único do notify, ou nenhum se já despachado)"),
        (status = 400, description = "URL ausente ou manifesto recusado, com o erro nomeado ERR_CI_READY_*")
    )
)]
pub async fn post_github_webhook_recover(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, String) {
    // Disparo por recuperação (Ticket #111): segmento Admin da
    // matriz de autenticação — token de serviço, como os demais
    // disparos manuais. Busca o manifesto publicado e aplica a
    // mesma decisão do notify.
    let Some(url) = payload["manifest_url"].as_str().filter(|u| !u.is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            "ERR_CI_READY_MANIFEST_URL_MISSING".to_string(),
        );
    };
    match crate::github_webhook::recover_ci_ready_notification(
        &state,
        url,
        &crate::github_webhook::fetch_manifest_body,
    ) {
        Ok(_decision) => (StatusCode::ACCEPTED, String::new()),
        Err(e) => (StatusCode::BAD_REQUEST, e),
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/sourcehut",
    request_body = serde_json::Value,
    responses(
        (status = 202, description = "Webhook SourceHut aceito para processamento assíncrono")
    )
)]
pub async fn post_sourcehut_webhook(
    State(state): State<Arc<AppState>>,
    Json(_payload): Json<serde_json::Value>,
) -> StatusCode {
    // Segmento webhook-sourcehut (Ticket #83): não há esquema de
    // segredo implementado para esta origem; com a autenticação
    // armada o endpoint falha fechado (503) em vez de aceitar às cegas.
    if state.auth.armed {
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    StatusCode::ACCEPTED
}

/// Cria o router oficial com Swagger UI e endpoints de webhook e consulta
#[utoipa::path(
    post,
    path = "/api/v1/convergence/reconcile",
    responses(
        (status = 200, description = "Reconciliação disparada com sucesso", body = convergence::ConvergenceReport),
        (status = 500, description = "Falha ao consultar ou reconciliar pacotes da forja")
    )
)]
pub async fn post_convergence_reconcile(
    State(state): State<Arc<AppState>>,
) -> Result<Json<convergence::ConvergenceReport>, (StatusCode, String)> {
    let report = convergence::reconcile_forge_packages(&state, "gambi.2lp.in", "lumen")
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(report))
}

/// Indica se o pacote publicado deve disparar cascata `ci-image` (`gost-ci` / `gossnab`).
pub fn should_trigger_ci_image_cascade(app: &str) -> bool {
    matches!(app, "cccp" | "lunokhod" | "gossnab" | "kombinat")
}

pub fn app_router() -> Router {
    let db_path = crate::db::default_db_path();
    let db = crate::db::Database::open(&db_path).ok().map(Arc::new);
    let state = AppState {
        db,
        ..Default::default()
    };
    app_router_with_state(Arc::new(state))
}

pub fn app_router_with_state(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .route("/", get(get_dashboard_ui))
        .route("/healthz", get(get_healthz))
        .route("/api/v1/queue", get(get_queue))
        .route("/api/v1/ci/runs", get(get_ci_runs))
        .route("/api/v1/dispatches", get(get_dispatches))
        .route("/api/v1/dispatches/summary", get(get_dispatch_summary))
        .route("/api/v1/dispatches/:id", get(get_dispatch_detail))
        .route("/api/v1/dispatches/:id/retry", post(post_dispatch_retry))
        .route("/api/v1/artifacts/pending-cd", get(get_pending_cd))
        .route("/api/v1/events/deployment", post(post_deployment_event))
        .route("/api/v1/apps/:slug/update", get(get_app_update))
        .route("/api/v1/catalog", get(get_catalog))
        .route("/api/v1/catalog/ingest", post(post_catalog_ingest))
        .route("/api/v1/repos/:owner/:repo/hooks", post(post_repo_hook))
        .route("/api/v1/repos/:owner/:repo/health", get(get_repo_health))
        .route("/api/v1/webhooks/forgejo", post(post_forgejo_webhook))
        .route("/api/v1/webhooks/github", post(post_github_webhook))
        .route(
            "/api/v1/webhooks/github/recover",
            post(post_github_webhook_recover),
        )
        .route("/api/v1/webhooks/sourcehut", post(post_sourcehut_webhook))
        .route(
            "/api/v1/convergence/reconcile",
            post(post_convergence_reconcile),
        )
        .route(
            "/api/v1/openapi.yaml",
            get(|| async {
                match openapi_yaml() {
                    Ok(yaml) => (
                        [(axum::http::header::CONTENT_TYPE, "application/yaml")],
                        yaml,
                    ),
                    Err(e) => (
                        [(axum::http::header::CONTENT_TYPE, "text/plain")],
                        e.to_string(),
                    ),
                }
            }),
        )
        // Autenticação de entrada segmentada (Ticket #83): a camada
        // envolve todas as rotas acima, inclusive o Swagger UI.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::auth::auth_middleware,
        ))
        .with_state(state)
}

//! Reconciliação de CI com orçamento de carga (Ticket #79).
//!
//! O polling NÃO é fonte de estado: ele compara o estado persistido via
//! webhook (#78) com a forja e corrige divergências, sob orçamento
//! explícito — a Gambi é um servidor fraco que roda quase tudo.

use crate::forges::{ForgeActionRun, RepoForgeInfo};
use crate::models::AppState;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Orçamento de carga da reconciliação contra a forja.
#[derive(Debug, Clone)]
pub struct ReconcileBudget {
    /// Consultas simultâneas no máximo (2–3 por desenho).
    pub max_concurrency: usize,
    /// Teto de requisições à forja por minuto (marcapasso).
    pub max_requests_per_minute: usize,
    /// Rede de segurança para repos ativos (segundos).
    pub active_interval_secs: u64,
    /// Varredura completa no máximo a cada (segundos).
    pub full_sweep_interval_secs: u64,
    /// Base do backoff exponencial por repo (segundos).
    pub backoff_base_secs: u64,
    /// Teto do backoff por repo (segundos).
    pub backoff_max_secs: u64,
}

impl Default for ReconcileBudget {
    fn default() -> Self {
        Self {
            max_concurrency: 3,
            max_requests_per_minute: 12,
            active_interval_secs: 300,
            full_sweep_interval_secs: 3600,
            backoff_base_secs: 60,
            backoff_max_secs: 3600,
        }
    }
}

impl ReconcileBudget {
    pub fn from_env() -> Self {
        let mut b = Self::default();
        let parse =
            |key: &str| -> Option<u64> { std::env::var(key).ok().and_then(|v| v.parse().ok()) };
        if let Some(v) = parse("GOSSNAB_RECONCILE_MAX_CONCURRENCY") {
            b.max_concurrency = (v as usize).clamp(1, 3);
        }
        if let Some(v) = parse("GOSSNAB_RECONCILE_MAX_PER_MINUTE") {
            b.max_requests_per_minute = (v as usize).max(1);
        }
        if let Some(v) = parse("GOSSNAB_RECONCILE_ACTIVE_INTERVAL_SECS") {
            b.active_interval_secs = v.max(60);
        }
        if let Some(v) = parse("GOSSNAB_RECONCILE_FULL_SWEEP_SECS") {
            b.full_sweep_interval_secs = v.max(600);
        }
        b
    }
}

/// Atraso de backoff para a n-ésima falha consecutiva: base * 2^(n-1), com teto.
pub fn backoff_delay_secs(failures: u32, base_secs: u64, max_secs: u64) -> u64 {
    if failures == 0 {
        return base_secs.min(max_secs);
    }
    let shift = (failures - 1).min(20);
    base_secs
        .saturating_mul(1u64 << shift)
        .min(max_secs)
        .max(base_secs.min(max_secs))
}

/// Marcapasso de requisições: no máximo `max_per_minute` aquisições por janela de 60s.
pub struct RequestPacer {
    max_per_minute: usize,
    window: VecDeque<Instant>,
}

impl RequestPacer {
    pub fn new(max_per_minute: usize) -> Self {
        Self {
            max_per_minute: max_per_minute.max(1),
            window: VecDeque::new(),
        }
    }

    pub fn try_acquire(&mut self, now: Instant) -> bool {
        while let Some(t) = self.window.front() {
            if now.duration_since(*t) >= Duration::from_secs(60) {
                self.window.pop_front();
            } else {
                break;
            }
        }
        if self.window.len() >= self.max_per_minute {
            return false;
        }
        self.window.push_back(now);
        true
    }
}

/// Fatia rotativa de uma varredura diluída: `slice_len` itens a partir de
/// `cursor`, com wrap; devolve a fatia e o próximo cursor.
pub fn select_reconcile_slice(
    items: &[String],
    cursor: usize,
    slice_len: usize,
) -> (Vec<String>, usize) {
    if items.is_empty() || slice_len == 0 {
        return (Vec::new(), cursor);
    }
    let start = cursor % items.len();
    let mut out = Vec::with_capacity(slice_len.min(items.len()));
    for i in 0..slice_len.min(items.len()) {
        out.push(items[(start + i) % items.len()].clone());
    }
    let next = (start + out.len()) % items.len();
    (out, next)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    pub checked: usize,
    pub divergences: usize,
    pub deferred: usize,
    pub failed: usize,
}

/// Reconcilia os repos dados com a forja, respeitando o orçamento:
/// backoff por repo e marcapasso filtram antes; a busca roda com no
/// máximo `max_concurrency` trabalhadores. Divergência = registro
/// persistido diferente do que a forja reporta para a mesma run.
pub fn reconcile_ci_runs<F>(
    state: &Arc<AppState>,
    repos: &[RepoForgeInfo],
    budget: &ReconcileBudget,
    fetch: F,
) -> ReconcileReport
where
    F: Fn(&RepoForgeInfo) -> Result<Vec<ForgeActionRun>, String> + Sync,
{
    let now = Instant::now();
    let mut deferred = 0usize;
    let mut to_check: Vec<&RepoForgeInfo> = Vec::new();
    {
        let mut st = state.ci_reconcile.write().unwrap();
        let mut pacer = RequestPacer {
            max_per_minute: budget.max_requests_per_minute,
            window: std::mem::take(&mut st.request_log),
        };
        for info in repos {
            if let Some((_, until)) = st.backoff.get(&info.repo) {
                if *until > now {
                    deferred += 1;
                    continue;
                }
            }
            if !pacer.try_acquire(now) {
                deferred += 1;
                continue;
            }
            to_check.push(info);
        }
        st.request_log = pacer.window;
    }

    // Busca paralela limitada pelo orçamento de concorrência.
    let next_idx = AtomicUsize::new(0);
    let workers = budget.max_concurrency.max(1).min(to_check.len().max(1));
    let results: Vec<(String, Result<Vec<ForgeActionRun>, String>)> = std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            handles.push(s.spawn(|| {
                let mut local = Vec::new();
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    let Some(info) = to_check.get(idx) else {
                        break;
                    };
                    local.push((info.repo.clone(), fetch(info)));
                }
                local
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let now_str = chrono::Utc::now().to_rfc3339();
    let mut report = ReconcileReport {
        deferred,
        ..Default::default()
    };
    for (repo_name, result) in results {
        match result {
            Ok(runs) => {
                report.checked += 1;
                {
                    let mut st = state.ci_reconcile.write().unwrap();
                    st.backoff.remove(&repo_name);
                    st.fetched_at.insert(repo_name.clone(), now_str.clone());
                    st.checks += 1;
                }
                let Some(latest) = runs.iter().max_by_key(|r| r.id) else {
                    continue;
                };
                if let Some(ref db) = state.db {
                    let short_sha = if latest.head_sha.len() >= 7 {
                        latest.head_sha[..7].to_string()
                    } else {
                        latest.head_sha.clone()
                    };
                    let title = if latest.title.is_empty() {
                        format!("{} @ {}", repo_name, short_sha)
                    } else {
                        latest.title.clone()
                    };
                    let status = crate::normalize_ci_status(&latest.status, None).to_string();
                    let rec = crate::models::CiStateRecord {
                        repo: repo_name.clone(),
                        run_key: format!("run:{}", latest.id),
                        run_id: latest.id,
                        title: title.clone(),
                        status: status.clone(),
                        raw_status: latest.status.clone(),
                        commit: short_sha.clone(),
                        html_url: latest.html_url.clone(),
                        updated_at: latest
                            .updated_at
                            .clone()
                            .or_else(|| latest.created_at.clone())
                            .unwrap_or_else(|| now_str.clone()),
                        fetched_at: now_str.clone(),
                    };
                    let existing = db.list_ci_state().unwrap_or_default();
                    let prior = existing
                        .iter()
                        .find(|r| r.repo == rec.repo && r.run_key == rec.run_key);
                    let diverged = match prior {
                        None => false,
                        Some(p) => {
                            p.status != rec.status || p.title != rec.title || p.commit != rec.commit
                        }
                    };
                    if diverged {
                        report.divergences += 1;
                        state.ci_reconcile.write().unwrap().divergences_corrected += 1;
                        eprintln!(
                            "★ [RECONCILIAÇÃO] divergência corrigida em {}: run {} {} -> {}",
                            repo_name,
                            latest.id,
                            prior.map(|p| p.status.as_str()).unwrap_or("?"),
                            rec.status
                        );
                    }
                    let _ = db.upsert_ci_state(&rec);
                }
            }
            Err(e) => {
                report.failed += 1;
                let mut st = state.ci_reconcile.write().unwrap();
                let entry = st
                    .backoff
                    .entry(repo_name.clone())
                    .or_insert((0, Instant::now()));
                entry.0 += 1;
                let delay =
                    backoff_delay_secs(entry.0, budget.backoff_base_secs, budget.backoff_max_secs);
                entry.1 = Instant::now() + Duration::from_secs(delay);
                eprintln!(
                    "★ [RECONCILIAÇÃO] falha ao conferir {} ({}); backoff de {}s",
                    repo_name, e, delay
                );
            }
        }
    }
    report
}

/// Um tique da reconciliação periódica (a cada ~60s no daemon):
/// candidatos = repos `dirty` (webhook de push) + repos ativos vencidos
/// + fatia rotativa da varredura completa horária.
///
/// Sem rajada no boot: o daemon agenda o primeiro tique para depois do
/// intervalo inicial.
pub fn run_reconciliation_tick(state: &Arc<AppState>, budget: &ReconcileBudget) {
    let Some(ref db) = state.db else {
        return;
    };
    let all_repos = db.get_all_repos().unwrap_or_default();
    let mut names: Vec<String> = all_repos
        .iter()
        .filter(|r| r.forge.eq_ignore_ascii_case("gambi") && !r.is_mirror)
        .map(|r| r.name.clone())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return;
    }

    let mut candidates: std::collections::HashSet<String> = {
        let mut dirty = state.ci_runs_dirty_repos.write().unwrap();
        dirty.drain().collect()
    };

    // Repos ativos cuja última conferência venceu o intervalo de segurança.
    if let Ok(records) = db.list_ci_state() {
        let now = chrono::Utc::now();
        for rec in &records {
            if rec.status == "running" || rec.status == "na fila" {
                let stale = chrono::DateTime::parse_from_rfc3339(&rec.fetched_at)
                    .map(|t| {
                        now.signed_duration_since(t.with_timezone(&chrono::Utc))
                            .num_seconds()
                            >= budget.active_interval_secs as i64
                    })
                    .unwrap_or(true);
                if stale {
                    candidates.insert(rec.repo.clone());
                }
            }
        }
    }

    // Fatia rotativa da varredura completa (no máximo 1x/hora, diluída).
    {
        let slice_len = (names.len() / 60).max(1);
        let mut st = state.ci_reconcile.write().unwrap();
        let (slice, next) = select_reconcile_slice(&names, st.cursor, slice_len);
        st.cursor = next;
        for n in slice {
            candidates.insert(n);
        }
    }

    let infos: Vec<RepoForgeInfo> = all_repos
        .iter()
        .filter(|r| candidates.contains(&r.name))
        .map(|r| RepoForgeInfo {
            provider: crate::forges::ForgeType::Forgejo,
            host: "gambi.2lp.in".to_string(),
            owner: r.slug.split('/').next().unwrap_or("lumen").to_string(),
            repo: r.name.clone(),
        })
        .collect();
    if infos.is_empty() {
        return;
    }
    let client = crate::forges::ForgeClient::with_timeout(Duration::from_secs(10));
    let report = reconcile_ci_runs(state, &infos, budget, |info| {
        client.fetch_actions_runs(info, 3)
    });
    if report.divergences > 0 || report.failed > 0 {
        eprintln!(
            "★ [RECONCILIAÇÃO] tique: {} conferidos, {} divergências corrigidas, {} adiados, {} falhas",
            report.checked, report.divergences, report.deferred, report.failed
        );
    }
}

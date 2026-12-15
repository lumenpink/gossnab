//! Ticket #79: polling só como reconciliação, com orçamento de carga.
//! A reconciliação compara o estado persistido (webhook, #78) com a forja,
//! respeitando teto de requisições/minuto, concorrência máxima e backoff
//! por repo — a Gambi é fraca e roda quase tudo.

use gossnab::ci_reconcile::{
    backoff_delay_secs, reconcile_ci_runs, select_reconcile_slice, ReconcileBudget, RequestPacer,
};
use gossnab::db::Database;
use gossnab::forges::{ForgeActionRun, ForgeType, RepoForgeInfo};
use gossnab::models::{AppState, CiStateRecord};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn repo(name: &str) -> RepoForgeInfo {
    RepoForgeInfo {
        provider: ForgeType::Forgejo,
        host: "gambi.2lp.in".to_string(),
        owner: "lumen".to_string(),
        repo: name.to_string(),
    }
}

fn run(id: u64, status: &str) -> ForgeActionRun {
    ForgeActionRun {
        id,
        title: format!("run {}", id),
        status: status.to_string(),
        event: "push".to_string(),
        head_branch: "main".to_string(),
        head_sha: "abcdef123456".to_string(),
        html_url: format!("https://gambi.2lp.in/lumen/x/actions/runs/{}", id),
        created_at: None,
        updated_at: Some("2026-12-15T09:00:00Z".to_string()),
    }
}

fn state_with_db() -> (Arc<AppState>, Arc<Database>, tempfile::TempDir) {
    let dir = tempdir().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("gossnab.db")).unwrap());
    let state = Arc::new(AppState {
        db: Some(db.clone()),
        ..Default::default()
    });
    (state, db, dir)
}

#[test]
fn test_backoff_delay_grows_exponentially_and_caps() {
    assert_eq!(backoff_delay_secs(1, 60, 3600), 60);
    assert_eq!(backoff_delay_secs(2, 60, 3600), 120);
    assert_eq!(backoff_delay_secs(3, 60, 3600), 240);
    assert_eq!(backoff_delay_secs(20, 60, 3600), 3600);
}

#[test]
fn test_request_pacer_enforces_per_minute_budget() {
    let mut pacer = RequestPacer::new(3);
    let t0 = Instant::now();
    assert!(pacer.try_acquire(t0));
    assert!(pacer.try_acquire(t0 + Duration::from_secs(1)));
    assert!(pacer.try_acquire(t0 + Duration::from_secs(2)));
    assert!(!pacer.try_acquire(t0 + Duration::from_secs(3)));
    // Janela de 60s depois, volta a liberar.
    assert!(pacer.try_acquire(t0 + Duration::from_secs(61)));
}

#[test]
fn test_reconcile_slice_rotates_without_repeats() {
    let items: Vec<String> = (0..10).map(|i| format!("repo{}", i)).collect();
    let (slice, next) = select_reconcile_slice(&items, 8, 4);
    assert_eq!(slice, vec!["repo8", "repo9", "repo0", "repo1"]);
    assert_eq!(next, 2);
    let (slice2, next2) = select_reconcile_slice(&items, next, 4);
    assert_eq!(slice2, vec!["repo2", "repo3", "repo4", "repo5"]);
    assert_eq!(next2, 6);
}

#[test]
fn test_reconcile_respects_request_budget_over_40_repos() {
    let (state, _db, _dir) = state_with_db();
    let repos: Vec<RepoForgeInfo> = (0..40).map(|i| repo(&format!("repo{}", i))).collect();
    let calls = AtomicUsize::new(0);
    let budget = ReconcileBudget {
        max_concurrency: 3,
        max_requests_per_minute: 5,
        ..Default::default()
    };
    let report = reconcile_ci_runs(&state, &repos, &budget, |_info| {
        calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![run(1, "success")])
    });
    assert_eq!(calls.load(Ordering::SeqCst), 5);
    assert_eq!(report.checked, 5);
    assert_eq!(report.deferred, 35);
}

#[test]
fn test_reconcile_respects_max_concurrency() {
    let (state, _db, _dir) = state_with_db();
    let repos: Vec<RepoForgeInfo> = (0..12).map(|i| repo(&format!("repo{}", i))).collect();
    let current = AtomicUsize::new(0);
    let max_seen = AtomicUsize::new(0);
    let budget = ReconcileBudget {
        max_concurrency: 3,
        max_requests_per_minute: 1000,
        ..Default::default()
    };
    let report = reconcile_ci_runs(&state, &repos, &budget, |_info| {
        let now = current.fetch_add(1, Ordering::SeqCst) + 1;
        max_seen.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(25));
        current.fetch_sub(1, Ordering::SeqCst);
        Ok(vec![run(1, "success")])
    });
    assert_eq!(report.checked, 12);
    assert!(
        max_seen.load(Ordering::SeqCst) <= 3,
        "concorrência observada {} acima do orçamento",
        max_seen.load(Ordering::SeqCst)
    );
}

#[test]
fn test_reconcile_corrects_divergence_and_counts_it() {
    let (state, db, _dir) = state_with_db();
    db.upsert_ci_state(&CiStateRecord {
        repo: "lauda".to_string(),
        run_key: "run:55".to_string(),
        run_id: 55,
        title: "CI".to_string(),
        status: "running".to_string(),
        raw_status: "in_progress".to_string(),
        commit: "abcdef1".to_string(),
        html_url: String::new(),
        updated_at: "2026-12-15T08:00:00Z".to_string(),
        fetched_at: String::new(),
    })
    .unwrap();

    let budget = ReconcileBudget::default();
    let report = reconcile_ci_runs(&state, &[repo("lauda")], &budget, |_info| {
        Ok(vec![run(55, "completed")])
    });
    assert_eq!(report.checked, 1);
    assert_eq!(report.divergences, 1);

    let stored = db.list_ci_state().unwrap();
    assert_eq!(stored[0].status, "ok");
    assert!(!stored[0].fetched_at.is_empty());

    let stats = state.ci_reconcile.read().unwrap();
    assert_eq!(stats.divergences_corrected, 1);
}

#[test]
fn test_reconcile_backs_off_failing_repo() {
    let (state, _db, _dir) = state_with_db();
    let calls = AtomicUsize::new(0);
    let budget = ReconcileBudget::default();
    let repos = vec![repo("falho")];
    let fetch = |_info: &RepoForgeInfo| -> Result<Vec<ForgeActionRun>, String> {
        calls.fetch_add(1, Ordering::SeqCst);
        Err("forja respondeu 429".to_string())
    };
    let r1 = reconcile_ci_runs(&state, &repos, &budget, &fetch);
    assert_eq!(r1.failed, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // Segunda passada imediata: repo em backoff é adiado, sem nova requisição.
    let r2 = reconcile_ci_runs(&state, &repos, &budget, &fetch);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(r2.deferred, 1);
}

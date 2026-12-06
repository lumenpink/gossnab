//! Interactive top-style CI & repository status monitor for Gossnab (`gossnab catalog top`).

use crate::catalog::{inspect_local_git_state, load_catalog_entries_with_fallback};
use crate::forges::{resolve_token_for_host, ForgeClient, ForgeType, RepoForgeInfo};
use crate::models::RepoEntry;
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode},
    execute,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TopFilter {
    #[default]
    All,
    FailAndPending,
    Ok,
    Fail,
    Queued,
    None,
}

impl TopFilter {
    pub fn parse_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("all").trim().to_ascii_lowercase().as_str() {
            "fail+pending" | "pending+fail" | "active" => Self::FailAndPending,
            "ok" | "pass" | "success" => Self::Ok,
            "fail" | "failure" => Self::Fail,
            "queued" | "pending" | "running" => Self::Queued,
            "none" => Self::None,
            _ => Self::All,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::FailAndPending,
            Self::FailAndPending => Self::Ok,
            Self::Ok => Self::Fail,
            Self::Fail => Self::Queued,
            Self::Queued => Self::None,
            Self::None => Self::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::FailAndPending => "fail+pending",
            Self::Ok => "ok",
            Self::Fail => "fail",
            Self::Queued => "queued",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TopSort {
    #[default]
    Status,
    Name,
    Tickets,
}

impl TopSort {
    pub fn parse_opt(raw: Option<&str>) -> Self {
        match raw.unwrap_or("status").trim().to_ascii_lowercase().as_str() {
            "name" | "slug" => Self::Name,
            "tickets" | "open_tickets" => Self::Tickets,
            _ => Self::Status,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Status => Self::Name,
            Self::Name => Self::Tickets,
            Self::Tickets => Self::Status,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Name => "name",
            Self::Tickets => "tickets",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopEntry {
    pub name: String,
    pub ci_state: String,
    pub open_tickets: usize,
    pub dirty: bool,
    pub unpushed: bool,
    pub elapsed: String,
}

pub struct TopState {
    pub interval_secs: u64,
    pub filter: TopFilter,
    pub sort: TopSort,
    pub selected: usize,
    pub should_quit: bool,
    pub force_refresh: bool,
}

impl TopState {
    pub fn new(interval_secs: u64, filter: TopFilter, sort: TopSort) -> Self {
        Self {
            interval_secs: interval_secs.max(1),
            filter,
            sort,
            selected: 0,
            should_quit: false,
            force_refresh: false,
        }
    }

    pub fn handle_key(&mut self, key: char, total_items: usize) {
        match key {
            'q' | 'Q' => self.should_quit = true,
            'f' | 'F' => {
                self.filter = self.filter.next();
                self.selected = 0;
            }
            's' | 'S' => {
                self.sort = self.sort.next();
            }
            'r' | 'R' => {
                self.force_refresh = true;
            }
            'j' if total_items > 0 && self.selected + 1 < total_items => {
                self.selected += 1;
            }
            'k' if self.selected > 0 => {
                self.selected -= 1;
            }
            _ => {}
        }
    }
}

fn ci_priority(state: &str) -> usize {
    match state {
        "fail" | "failure" | "error" => 0,
        "running" | "in_progress" | "queued" | "pending" | "waiting" => 1,
        "pass" | "success" => 2,
        _ => 3,
    }
}

pub fn apply_top_filters_and_sorting(
    entries: &[TopEntry],
    filter: TopFilter,
    sort: TopSort,
) -> Vec<TopEntry> {
    let mut list: Vec<TopEntry> = entries
        .iter()
        .filter(|e| {
            let st = e.ci_state.as_str();
            match filter {
                TopFilter::All => true,
                TopFilter::FailAndPending => {
                    matches!(
                        st,
                        "fail" | "failure" | "error" | "running" | "queued" | "pending"
                    )
                }
                TopFilter::Ok => matches!(st, "pass" | "success"),
                TopFilter::Fail => matches!(st, "fail" | "failure" | "error"),
                TopFilter::Queued => matches!(st, "queued" | "pending" | "running"),
                TopFilter::None => matches!(st, "none" | "" | "-"),
            }
        })
        .cloned()
        .collect();

    list.sort_by(|a, b| match sort {
        TopSort::Status => ci_priority(&a.ci_state)
            .cmp(&ci_priority(&b.ci_state))
            .then_with(|| a.name.cmp(&b.name)),
        TopSort::Name => a.name.cmp(&b.name),
        TopSort::Tickets => b
            .open_tickets
            .cmp(&a.open_tickets)
            .then_with(|| a.name.cmp(&b.name)),
    });

    list
}

pub fn render_top_frame(entries: &[TopEntry], state: &TopState) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "★ GOSSNAB TOP — Repos: {} | Filter: {} [f] | Sort: {} [s] | Refresh: {}s [r] | Quit [q]\n",
        entries.len(),
        state.filter.label(),
        state.sort.label(),
        state.interval_secs
    ));
    out.push_str(&format!(
        "{:<24} {:<10} {:<8} {:<10} {}\n",
        "REPOSITORY", "CI", "TICKETS", "GIT", "ELAPSED"
    ));
    out.push_str(&"-".repeat(66));
    out.push('\n');

    for (idx, e) in entries.iter().enumerate() {
        let marker = if idx == state.selected { ">" } else { " " };
        let git_flag = match (e.dirty, e.unpushed) {
            (true, _) => "dirty",
            (false, true) => "unpushed",
            (false, false) => "clean",
        };
        out.push_str(&format!(
            "{} {:<22} {:<10} {:<8} {:<10} {}\n",
            marker, e.name, e.ci_state, e.open_tickets, git_flag, e.elapsed
        ));
    }

    if entries.is_empty() {
        out.push_str("  (nenhum repositório corresponde ao filtro atual)\n");
    }
    out
}

fn entry_to_forge_info(entry: &RepoEntry) -> Option<RepoForgeInfo> {
    let parts: Vec<&str> = entry.slug.split('/').collect();
    if parts.len() >= 2 {
        let provider = match entry.forge.as_str() {
            "codeberg" => ForgeType::Codeberg,
            "tildegit" => ForgeType::Tildegit,
            "github" => ForgeType::GitHub,
            "gitlab" => ForgeType::GitLab,
            _ => ForgeType::Forgejo,
        };
        let host = entry
            .server_host
            .clone()
            .unwrap_or_else(|| provider.default_host().to_string());
        Some(RepoForgeInfo::new(
            provider,
            host,
            parts[0].to_string(),
            parts[1].to_string(),
        ))
    } else {
        None
    }
}

fn collect_top_entries(
    server_override: Option<&str>,
    workspace: Option<&PathBuf>,
) -> Vec<TopEntry> {
    let repos = load_catalog_entries_with_fallback(server_override);
    let client = ForgeClient::with_timeout(Duration::from_secs(4));
    let mut entries = Vec::new();

    for r in repos.into_iter().filter(|r| !r.is_mirror) {
        let mut ci_state = r
            .ci_status
            .first()
            .map(|c| c.status.to_ascii_lowercase())
            .unwrap_or_else(|| "none".to_string());
        let mut elapsed = "-".to_string();

        if ci_state == "none" {
            if let Some(info) = entry_to_forge_info(&r) {
                if resolve_token_for_host(&info.host, info.provider).is_some() {
                    if let Ok(runs) = client.fetch_actions_runs(&info, 1) {
                        if let Some(run) = runs.first() {
                            ci_state = match run.status.to_ascii_lowercase().as_str() {
                                "success" | "pass" => "pass".to_string(),
                                "failure" | "fail" | "error" => "fail".to_string(),
                                "running" | "in_progress" | "queued" | "waiting" => {
                                    "queued".to_string()
                                }
                                other if !other.is_empty() => other.to_string(),
                                _ => "none".to_string(),
                            };
                            if let Some(ts) = run.updated_at.as_ref().or(run.created_at.as_ref()) {
                                elapsed = ts.chars().take(16).collect();
                            }
                        }
                    }
                }
            }
        }

        let (dirty, unpushed) = if let Some(ws) = workspace {
            let repo_dir = ws.join(&r.name);
            if repo_dir.join(".git").exists() {
                let gs = inspect_local_git_state(&repo_dir);
                (gs.dirty, gs.unpushed)
            } else {
                (false, false)
            }
        } else {
            (false, false)
        };

        entries.push(TopEntry {
            name: r.name,
            ci_state,
            open_tickets: r.open_tickets.unwrap_or(0),
            dirty,
            unpushed,
            elapsed,
        });
    }

    entries
}

pub fn run_catalog_top(
    server_override: Option<&str>,
    interval: u64,
    filter: Option<&str>,
    sort: Option<&str>,
) -> Result<(), String> {
    let workspace = crate::config::resolve_workspace_root().ok();
    let mut state = TopState::new(
        interval,
        TopFilter::parse_opt(filter),
        TopSort::parse_opt(sort),
    );
    let raw_entries = collect_top_entries(server_override, workspace.as_ref());

    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let filtered = apply_top_filters_and_sorting(&raw_entries, state.filter, state.sort);
        print!("{}", render_top_frame(&filtered, &state));
        return Ok(());
    }

    let mut cached = raw_entries;
    let mut last_refresh = Instant::now();
    let mut stdout = io::stdout();

    terminal::enable_raw_mode().map_err(|e| format!("Falha ao ativar raw mode: {}", e))?;
    execute!(stdout, EnterAlternateScreen, Hide).map_err(|e| {
        let _ = terminal::disable_raw_mode();
        format!("Falha ao abrir monitor: {}", e)
    })?;

    loop {
        if state.force_refresh || last_refresh.elapsed() >= Duration::from_secs(state.interval_secs)
        {
            cached = collect_top_entries(server_override, workspace.as_ref());
            last_refresh = Instant::now();
            state.force_refresh = false;
        }

        let filtered = apply_top_filters_and_sorting(&cached, state.filter, state.sort);
        let frame = render_top_frame(&filtered, &state);
        let _ = execute!(stdout, MoveTo(0, 0), Clear(ClearType::All));
        for (i, line) in frame.lines().enumerate() {
            let _ = execute!(stdout, MoveTo(0, i as u16));
            let _ = write!(stdout, "{}", line);
        }
        let _ = stdout.flush();

        if event::poll(Duration::from_millis(250)).unwrap_or(false) {
            if let Ok(Event::Key(ev)) = event::read() {
                match ev.code {
                    KeyCode::Char(c) => state.handle_key(c, filtered.len()),
                    KeyCode::Up => state.handle_key('k', filtered.len()),
                    KeyCode::Down => state.handle_key('j', filtered.len()),
                    KeyCode::Esc => state.should_quit = true,
                    _ => {}
                }
            }
        }

        if state.should_quit {
            break;
        }
    }

    let _ = execute!(stdout, Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
    Ok(())
}

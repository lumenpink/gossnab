//! Gossnab SQLite Database Engine
//! Provides embedded, ACID-compliant persistence for repositories, apps, and fleet state.

use crate::models::RepoEntry;
use rusqlite::{params, Connection};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let conn = Connection::open(path)
            .map_err(|e| format!("Falha ao abrir SQLite em '{}': {}", path.display(), e))?;

        // Ativa journal WAL e busy timeout
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

        conn.execute(
            "CREATE TABLE IF NOT EXISTS repos (
                forge TEXT NOT NULL,
                owner TEXT NOT NULL,
                name TEXT NOT NULL,
                slug TEXT NOT NULL,
                description TEXT,
                topics TEXT,
                license TEXT,
                website TEXT,
                is_upstream INTEGER NOT NULL DEFAULT 1,
                is_mirror INTEGER NOT NULL DEFAULT 0,
                open_tickets INTEGER,
                canonical_url TEXT,
                server_host TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (forge, owner, name)
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de repos: {}", e))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS dispatches (
                id TEXT PRIMARY KEY,
                app TEXT NOT NULL,
                version TEXT NOT NULL,
                channel TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'cd',
                command TEXT,
                status TEXT NOT NULL,
                error_message TEXT,
                log_output TEXT,
                duration_ms INTEGER,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de dispatches: {}", e))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS ci_runs (
                repo TEXT NOT NULL,
                run_key TEXT NOT NULL,
                run_id INTEGER NOT NULL,
                title TEXT NOT NULL,
                status TEXT NOT NULL,
                raw_status TEXT NOT NULL,
                commit_sha TEXT NOT NULL,
                html_url TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                fetched_at TEXT NOT NULL DEFAULT '',
                PRIMARY KEY (repo, run_key)
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de ci_runs: {}", e))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS staging_artifacts (
                id TEXT PRIMARY KEY,
                app TEXT NOT NULL,
                version TEXT NOT NULL,
                channel TEXT NOT NULL,
                commit_sha TEXT NOT NULL,
                file_name TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                staging_download_url TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de staging_artifacts: {}", e))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS deployments (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                artifact_id TEXT NOT NULL,
                app TEXT NOT NULL,
                version TEXT NOT NULL,
                channel TEXT NOT NULL,
                status TEXT NOT NULL,
                staging_purged INTEGER NOT NULL DEFAULT 0,
                nodes_updated TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de deployments: {}", e))?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS app_releases (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                app TEXT NOT NULL,
                version TEXT NOT NULL,
                channel TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                download_url TEXT NOT NULL,
                published_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de app_releases: {}", e))?;

        // Migração aditiva idempotente para bancos já existentes
        for alter in [
            "ALTER TABLE repos ADD COLUMN aliases TEXT",
            "ALTER TABLE dispatches ADD COLUMN kind TEXT NOT NULL DEFAULT 'cd'",
            "ALTER TABLE dispatches ADD COLUMN command TEXT",
            "ALTER TABLE dispatches ADD COLUMN log_output TEXT",
            "ALTER TABLE dispatches ADD COLUMN duration_ms INTEGER",
            "ALTER TABLE ci_runs ADD COLUMN fetched_at TEXT NOT NULL DEFAULT ''",
        ] {
            let _ = conn.execute(alter, []);
        }

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn upsert_repos(&self, repos: &[RepoEntry]) -> Result<(), String> {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let now = chrono::Utc::now().to_rfc3339();

        for r in repos {
            let parts: Vec<&str> = r.slug.split('/').collect();
            let owner = if parts.len() >= 2 {
                parts[0].to_string()
            } else {
                "unknown".to_string()
            };

            let aliases_json =
                serde_json::to_string(&r.aliases).unwrap_or_else(|_| "[]".to_string());
            let topics_json = serde_json::to_string(&r.topics).unwrap_or_else(|_| "[]".to_string());
            let is_upstream_int = if r.is_upstream { 1 } else { 0 };
            let is_mirror_int = if r.is_mirror { 1 } else { 0 };

            tx.execute(
                "INSERT INTO repos (
                    forge, owner, name, slug, aliases, description, topics, license, website,
                    is_upstream, is_mirror, open_tickets, canonical_url, server_host,
                    created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                ON CONFLICT(forge, owner, name) DO UPDATE SET
                    slug = excluded.slug,
                    aliases = excluded.aliases,
                    description = excluded.description,
                    topics = excluded.topics,
                    license = excluded.license,
                    website = excluded.website,
                    is_upstream = excluded.is_upstream,
                    is_mirror = excluded.is_mirror,
                    open_tickets = excluded.open_tickets,
                    canonical_url = excluded.canonical_url,
                    server_host = excluded.server_host,
                    updated_at = excluded.updated_at",
                params![
                    r.forge,
                    owner,
                    r.name,
                    r.slug,
                    aliases_json,
                    r.description,
                    topics_json,
                    r.license,
                    r.website,
                    is_upstream_int,
                    is_mirror_int,
                    r.open_tickets,
                    r.canonical_url,
                    r.server_host,
                    now,
                    now,
                ],
            )
            .map_err(|e| format!("Falha ao salvar repo '{}/{}': {}", r.forge, r.name, e))?;
        }

        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_all_repos(&self) -> Result<Vec<RepoEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT forge, name, slug, aliases, description, topics, license, website,
                        is_upstream, is_mirror, open_tickets, canonical_url, server_host
                 FROM repos ORDER BY name ASC, forge ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let aliases_str: Option<String> = row.get(3)?;
                let aliases: Vec<String> = aliases_str
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();

                let topics_str: Option<String> = row.get(5)?;
                let topics: Vec<String> = topics_str
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();

                let is_upstream_int: i64 = row.get(8)?;
                let is_mirror_int: i64 = row.get(9)?;

                Ok(RepoEntry {
                    forge: row.get(0)?,
                    name: row.get(1)?,
                    slug: row.get(2)?,
                    aliases,
                    description: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    topics,
                    license: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    website: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                    is_upstream: is_upstream_int != 0,
                    is_mirror: is_mirror_int != 0,
                    open_tickets: row.get(10)?,
                    ci_status: Vec::new(),
                    canonical_url: row.get(11)?,
                    server_host: row.get(12)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    pub fn update_repo_aliases(&self, target: &str, aliases: &[String]) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        let json = serde_json::to_string(aliases).unwrap_or_else(|_| "[]".to_string());
        let affected = conn
            .execute(
                "UPDATE repos SET aliases = ?1, updated_at = ?2 WHERE name = ?3 OR slug = ?3",
                params![json, now, target],
            )
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    pub fn update_repo_open_tickets(
        &self,
        target: &str,
        open_tickets: usize,
    ) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        let affected = conn
            .execute(
                "UPDATE repos SET open_tickets = ?1, updated_at = ?2 WHERE name = ?3 OR slug = ?3",
                params![open_tickets as i64, now, target],
            )
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    pub fn delete_repo(&self, target: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "DELETE FROM repos WHERE name = ?1 OR slug = ?1",
                params![target],
            )
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    /// Existe dispatch com (app, kind, version) exatos? É a consulta
    /// de idempotência do publish da dev (gossnab#94): um despacho
    /// por (repo, SHA), nem um a mais.
    pub fn dispatch_exists(&self, app: &str, kind: &str, version: &str) -> bool {
        let Ok(conn) = self.conn.lock() else {
            return false;
        };
        conn.query_row(
            "SELECT COUNT(*) FROM dispatches WHERE app = ?1 AND kind = ?2 AND version = ?3",
            params![app, kind, version],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
        .unwrap_or(false)
    }

    pub fn insert_dispatch(&self, record: &crate::models::DispatchRecord) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let kind = if record.kind.trim().is_empty() {
            "cd"
        } else {
            record.kind.as_str()
        };
        conn.execute(
            "INSERT INTO dispatches (id, app, version, channel, kind, command, status, error_message, log_output, duration_ms, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                record.id,
                record.app,
                record.version,
                record.channel,
                kind,
                record.command,
                record.status,
                record.error_message,
                record.log_output,
                record.duration_ms,
                record.created_at,
                record.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_dispatches_by_status(
        &self,
        status: &str,
    ) -> Result<Vec<crate::models::DispatchRecord>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, app, version, channel, kind, command, status, error_message, log_output, duration_ms, created_at, updated_at
                 FROM dispatches WHERE status = ?1 ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![status], |row| {
                Ok(crate::models::DispatchRecord {
                    id: row.get(0)?,
                    app: row.get(1)?,
                    version: row.get(2)?,
                    channel: row.get(3)?,
                    kind: row
                        .get::<_, Option<String>>(4)?
                        .unwrap_or_else(|| "cd".to_string()),
                    command: row.get(5)?,
                    status: row.get(6)?,
                    error_message: row.get(7)?,
                    log_output: row.get(8)?,
                    duration_ms: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    pub fn list_dispatches(
        &self,
        app_filter: Option<&str>,
        status_filter: Option<&str>,
        kind_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<crate::models::DispatchRecord>, String> {
        // Filtros no WHERE, antes do LIMIT (Ticket #80): filtrar em memória
        // depois do limite escondia registros fora da primeira página.
        let mut sql = String::from(
            "SELECT id, app, version, channel, kind, command, status, error_message, log_output, duration_ms, created_at, updated_at FROM dispatches WHERE 1=1",
        );
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(a) = app_filter {
            let a = a.trim();
            if !a.is_empty() {
                sql.push_str(" AND instr(LOWER(app), LOWER(?)) > 0");
                values.push(rusqlite::types::Value::Text(a.to_string()));
            }
        }
        if let Some(st) = status_filter {
            let st = st.trim();
            if !st.is_empty() {
                sql.push_str(" AND LOWER(status) = LOWER(?)");
                values.push(rusqlite::types::Value::Text(st.to_string()));
            }
        }
        if let Some(k) = kind_filter {
            let k = k.trim();
            if !k.is_empty() {
                sql.push_str(" AND LOWER(kind) = LOWER(?)");
                values.push(rusqlite::types::Value::Text(k.to_string()));
            }
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT ?");
        values.push(rusqlite::types::Value::Integer(limit.clamp(1, 500) as i64));

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |row| {
                Ok(crate::models::DispatchRecord {
                    id: row.get(0)?,
                    app: row.get(1)?,
                    version: row.get(2)?,
                    channel: row.get(3)?,
                    kind: row
                        .get::<_, Option<String>>(4)?
                        .unwrap_or_else(|| "cd".to_string()),
                    command: row.get(5)?,
                    status: row.get(6)?,
                    error_message: row.get(7)?,
                    log_output: row.get(8)?,
                    duration_ms: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    /// Totais de dispatches calculados no banco (Ticket #80).
    pub fn dispatch_summary(&self) -> Result<crate::models::DispatchSummary, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut summary = crate::models::DispatchSummary {
            total: conn
                .query_row("SELECT COUNT(*) FROM dispatches", [], |row| {
                    row.get::<_, i64>(0)
                })
                .map_err(|e| e.to_string())? as usize,
            ..Default::default()
        };
        {
            let mut stmt = conn
                .prepare("SELECT status, COUNT(*) FROM dispatches GROUP BY status")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
                })
                .map_err(|e| e.to_string())?;
            for r in rows {
                let (status, count) = r.map_err(|e| e.to_string())?;
                match status.as_str() {
                    "success" => summary.success = count,
                    "failed" => summary.failed = count,
                    "running" => summary.running = count,
                    "pending" => summary.pending = count,
                    _ => {}
                }
            }
        }
        summary.bumps = conn
            .query_row(
                "SELECT COUNT(*) FROM dispatches WHERE kind = 'bump'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())? as usize;
        summary.latest_updated_at = conn
            .query_row("SELECT MAX(updated_at) FROM dispatches", [], |row| {
                row.get::<_, Option<String>>(0)
            })
            .map_err(|e| e.to_string())?;
        Ok(summary)
    }

    pub fn get_dispatch_by_id(
        &self,
        id: &str,
    ) -> Result<Option<crate::models::DispatchRecord>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, app, version, channel, kind, command, status, error_message, log_output, duration_ms, created_at, updated_at
                 FROM dispatches WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;

        let mut rows = stmt
            .query_map(params![id], |row| {
                Ok(crate::models::DispatchRecord {
                    id: row.get(0)?,
                    app: row.get(1)?,
                    version: row.get(2)?,
                    channel: row.get(3)?,
                    kind: row
                        .get::<_, Option<String>>(4)?
                        .unwrap_or_else(|| "cd".to_string()),
                    command: row.get(5)?,
                    status: row.get(6)?,
                    error_message: row.get(7)?,
                    log_output: row.get(8)?,
                    duration_ms: row.get(9)?,
                    created_at: row.get(10)?,
                    updated_at: row.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;

        match rows.next() {
            Some(r) => Ok(Some(r.map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    }

    pub fn update_dispatch_status(
        &self,
        id: &str,
        status: &str,
        error_message: Option<&str>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE dispatches SET status = ?1, error_message = ?2, updated_at = ?3 WHERE id = ?4",
            params![status, error_message, now, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Grava apenas o log (parcial ou final) de um dispatch, sem tocar no
    /// status — é o flush incremental do Ticket #87.
    pub fn update_dispatch_log(&self, id: &str, log_output: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE dispatches SET log_output = ?1, updated_at = ?2 WHERE id = ?3",
            params![log_output, now, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_dispatch_result(
        &self,
        id: &str,
        status: &str,
        error_message: Option<&str>,
        log_output: Option<&str>,
        duration_ms: Option<i64>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE dispatches SET status = ?1, error_message = ?2, log_output = ?3, duration_ms = ?4, updated_at = ?5 WHERE id = ?6",
            params![status, error_message, log_output, duration_ms, now, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Insere ou atualiza uma transição de CI persistida (Ticket #78).
    pub fn upsert_ci_state(&self, rec: &crate::models::CiStateRecord) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO ci_runs (repo, run_key, run_id, title, status, raw_status, commit_sha, html_url, updated_at, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(repo, run_key) DO UPDATE SET
                run_id = excluded.run_id,
                title = excluded.title,
                status = excluded.status,
                raw_status = excluded.raw_status,
                commit_sha = excluded.commit_sha,
                html_url = excluded.html_url,
                updated_at = excluded.updated_at,
                fetched_at = CASE WHEN excluded.fetched_at != '' THEN excluded.fetched_at ELSE ci_runs.fetched_at END",
            params![
                rec.repo,
                rec.run_key,
                rec.run_id as i64,
                rec.title,
                rec.status,
                rec.raw_status,
                rec.commit,
                rec.html_url,
                rec.updated_at,
                rec.fetched_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Lista todo o estado de CI persistido, mais recente primeiro.
    pub fn list_ci_state(&self) -> Result<Vec<crate::models::CiStateRecord>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT repo, run_key, run_id, title, status, raw_status, commit_sha, html_url, updated_at, fetched_at
                 FROM ci_runs ORDER BY updated_at DESC, run_id DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(crate::models::CiStateRecord {
                    repo: row.get(0)?,
                    run_key: row.get(1)?,
                    run_id: row.get::<_, i64>(2)? as u64,
                    title: row.get(3)?,
                    status: row.get(4)?,
                    raw_status: row.get(5)?,
                    commit: row.get(6)?,
                    html_url: row.get(7)?,
                    updated_at: row.get(8)?,
                    fetched_at: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
                })
            })
            .map_err(|e| e.to_string())?;
        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    /// Fecha os registros ativos de uma run quando o `workflow_run` conclui:
    /// jobs daquela run herdam o status final da run.
    pub fn close_ci_state_for_run(
        &self,
        repo: &str,
        run_id: u64,
        status: &str,
        raw_status: &str,
        updated_at: &str,
    ) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "UPDATE ci_runs SET status = ?1, raw_status = ?2, updated_at = ?3
                 WHERE repo = ?4 AND run_id = ?5 AND status IN ('running', 'na fila')",
                params![status, raw_status, updated_at, repo, run_id as i64],
            )
            .map_err(|e| e.to_string())?;
        Ok(affected)
    }

    /// Persiste (insere ou substitui) um artefato de staging (Ticket #81).
    pub fn upsert_staging_artifact(
        &self,
        art: &crate::models::StagingArtifact,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO staging_artifacts (id, app, version, channel, commit_sha, file_name, sha256, staging_download_url)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                app = excluded.app, version = excluded.version, channel = excluded.channel,
                commit_sha = excluded.commit_sha, file_name = excluded.file_name,
                sha256 = excluded.sha256, staging_download_url = excluded.staging_download_url",
            params![
                art.id.to_string(),
                art.app,
                art.version,
                art.channel,
                art.commit_sha,
                art.file_name,
                art.sha256,
                art.staging_download_url,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_staging_artifacts(&self) -> Result<Vec<crate::models::StagingArtifact>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, app, version, channel, commit_sha, file_name, sha256, staging_download_url FROM staging_artifacts ORDER BY app ASC, version ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                Ok(crate::models::StagingArtifact {
                    id: uuid::Uuid::parse_str(&id_str).unwrap_or_default(),
                    app: row.get(1)?,
                    version: row.get(2)?,
                    channel: row.get(3)?,
                    commit_sha: row.get(4)?,
                    file_name: row.get(5)?,
                    sha256: row.get(6)?,
                    staging_download_url: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    pub fn delete_staging_artifact(&self, id: &uuid::Uuid) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let affected = conn
            .execute(
                "DELETE FROM staging_artifacts WHERE id = ?1",
                params![id.to_string()],
            )
            .map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    pub fn insert_deployment(&self, ev: &crate::models::DeploymentEvent) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let nodes = serde_json::to_string(&ev.nodes_updated).unwrap_or_else(|_| "[]".to_string());
        conn.execute(
            "INSERT INTO deployments (artifact_id, app, version, channel, status, staging_purged, nodes_updated, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                ev.artifact_id.to_string(),
                ev.app,
                ev.version,
                ev.channel,
                ev.status,
                if ev.staging_purged { 1_i64 } else { 0_i64 },
                nodes,
                chrono::Utc::now().to_rfc3339(),
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_deployments(&self) -> Result<Vec<crate::models::DeploymentEvent>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT artifact_id, app, version, channel, status, staging_purged, nodes_updated FROM deployments ORDER BY seq ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                let nodes_str: String = row.get(6)?;
                Ok(crate::models::DeploymentEvent {
                    artifact_id: uuid::Uuid::parse_str(&id_str).unwrap_or_default(),
                    app: row.get(1)?,
                    version: row.get(2)?,
                    channel: row.get(3)?,
                    status: row.get(4)?,
                    staging_purged: row.get::<_, i64>(5)? != 0,
                    nodes_updated: serde_json::from_str(&nodes_str).unwrap_or_default(),
                })
            })
            .map_err(|e| e.to_string())?;
        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    /// Registra uma release publicada de app (Ticket #86).
    pub fn insert_app_release(&self, rel: &crate::models::AppRelease) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_releases (app, version, channel, sha256, download_url, published_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                rel.app,
                rel.version,
                rel.channel,
                rel.sha256,
                rel.download_url,
                rel.published_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Lista as releases em ordem de registro (a última de cada
    /// app/canal é a vigente).
    pub fn list_app_releases(&self) -> Result<Vec<crate::models::AppRelease>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT app, version, channel, sha256, download_url, published_at FROM app_releases ORDER BY seq ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(crate::models::AppRelease {
                    app: row.get(0)?,
                    version: row.get(1)?,
                    channel: row.get(2)?,
                    sha256: row.get(3)?,
                    download_url: row.get(4)?,
                    published_at: row.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    /// Recolhe dispatches `pending`/`running` como órfãos (Ticket #81):
    /// marca `failed` com erro explícito, preservando o log parcial.
    /// `cutoff = None` recolhe todos (boot); com cutoff, só os mais velhos.
    pub fn reap_orphan_dispatches(&self, cutoff: Option<&str>) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().to_rfc3339();
        let msg = "órfão por restart/interrupção: processo executor não está mais vivo";
        let affected = match cutoff {
            Some(cut) => conn.execute(
                "UPDATE dispatches SET status = 'failed', error_message = ?1, updated_at = ?2 WHERE status IN ('pending', 'running') AND updated_at < ?3",
                params![msg, now, cut],
            ),
            None => conn.execute(
                "UPDATE dispatches SET status = 'failed', error_message = ?1, updated_at = ?2 WHERE status IN ('pending', 'running')",
                params![msg, now],
            ),
        }
        .map_err(|e| e.to_string())?;
        Ok(affected)
    }
}

pub fn default_db_path() -> PathBuf {
    if let Ok(p) = std::env::var("GOSSNAB_DB_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if Path::new("/data").is_dir() {
        return PathBuf::from("/data/gossnab.db");
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("gossnab/gossnab.db");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".local/share/gossnab/gossnab.db");
        }
    }
    PathBuf::from("gossnab.db")
}

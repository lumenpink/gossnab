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
                status TEXT NOT NULL,
                error_message TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )
        .map_err(|e| format!("Falha ao inicializar schema de dispatches: {}", e))?;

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

            let topics_json = serde_json::to_string(&r.topics).unwrap_or_else(|_| "[]".to_string());
            let is_upstream_int = if r.is_upstream { 1 } else { 0 };
            let is_mirror_int = if r.is_mirror { 1 } else { 0 };

            tx.execute(
                "INSERT INTO repos (
                    forge, owner, name, slug, description, topics, license, website,
                    is_upstream, is_mirror, open_tickets, canonical_url, server_host,
                    created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                ON CONFLICT(forge, owner, name) DO UPDATE SET
                    slug = excluded.slug,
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
                "SELECT forge, name, slug, description, topics, license, website,
                        is_upstream, is_mirror, open_tickets, canonical_url, server_host
                 FROM repos ORDER BY name ASC, forge ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |row| {
                let topics_str: Option<String> = row.get(4)?;
                let topics: Vec<String> = topics_str
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();

                let is_upstream_int: i64 = row.get(7)?;
                let is_mirror_int: i64 = row.get(8)?;

                Ok(RepoEntry {
                    forge: row.get(0)?,
                    name: row.get(1)?,
                    slug: row.get(2)?,
                    aliases: Vec::new(),
                    description: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    topics,
                    license: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    website: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    is_upstream: is_upstream_int != 0,
                    is_mirror: is_mirror_int != 0,
                    open_tickets: row.get(9)?,
                    ci_status: Vec::new(),
                    canonical_url: row.get(10)?,
                    server_host: row.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
    }

    pub fn insert_dispatch(&self, record: &crate::models::DispatchRecord) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO dispatches (id, app, version, channel, status, error_message, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                record.id,
                record.app,
                record.version,
                record.channel,
                record.status,
                record.error_message,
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
                "SELECT id, app, version, channel, status, error_message, created_at, updated_at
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
                    status: row.get(4)?,
                    error_message: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut res = Vec::new();
        for r in rows {
            res.push(r.map_err(|e| e.to_string())?);
        }
        Ok(res)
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

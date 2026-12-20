use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use consuo_core::{Stash, StashEntry, ThreadId};
use directories::ProjectDirs;
use rusqlite::{Connection, params};

pub struct StashStore {
    conn: Connection,
}

impl StashStore {
    pub fn default_db_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("com", "consuo", "Consuo")
            .context("unable to determine application data directory")?;
        let data_dir = dirs.data_dir();
        fs::create_dir_all(data_dir)?;
        Ok(data_dir.join("consuo.db"))
    }

    pub fn autosave_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("com", "consuo", "Consuo")
            .context("unable to determine application data directory")?;
        let data_dir = dirs.data_dir();
        fs::create_dir_all(data_dir)?;
        Ok(data_dir.join("autosave.consuo.svg"))
    }

    pub fn clear_autosave() {
        if let Ok(path) = Self::autosave_path() {
            if path.exists() {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn open_default() -> Result<Self> {
        let path = Self::default_db_path()?;
        Self::open(&path)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open sqlite db at {}", path.display()))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS stash (
                thread_key TEXT PRIMARY KEY,
                full_skeins INTEGER NOT NULL DEFAULT 0,
                has_partial INTEGER NOT NULL DEFAULT 0,
                bobbin_label TEXT NOT NULL DEFAULT '',
                location TEXT NOT NULL DEFAULT '',
                notes TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS recent_projects (
                path TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                last_opened_unix INTEGER NOT NULL
            );",
        )?;
        Ok(())
    }

    pub fn load_recent_projects(&self) -> Result<Vec<(PathBuf, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, title FROM recent_projects ORDER BY last_opened_unix DESC LIMIT 5",
        )?;
        let rows = stmt.query_map([], |row| {
            let p: String = row.get(0)?;
            let t: String = row.get(1)?;
            Ok((PathBuf::from(p), t))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn record_recent_project(&self, path: &Path, title: &str) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let path_str = path.to_string_lossy().to_string();
        self.conn.execute(
            "INSERT INTO recent_projects (path, title, last_opened_unix)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET
                title = excluded.title,
                last_opened_unix = excluded.last_opened_unix",
            params![path_str, title, now],
        )?;
        self.conn.execute(
            "DELETE FROM recent_projects WHERE path NOT IN (
                SELECT path FROM recent_projects ORDER BY last_opened_unix DESC LIMIT 5
            )",
            [],
        )?;
        Ok(())
    }

    pub fn load_stash(&self) -> Result<Stash> {
        let mut stmt = self.conn.prepare(
            "SELECT thread_key, full_skeins, has_partial, bobbin_label, location, notes FROM stash",
        )?;
        let mut stash = Stash::new();
        let rows = stmt.query_map([], |row| {
            let key: String = row.get(0)?;
            let full_skeins: u32 = row.get(1)?;
            let has_partial: i64 = row.get(2)?;
            let bobbin_label: String = row.get(3)?;
            let location: String = row.get(4)?;
            let notes: String = row.get(5)?;
            Ok((key, full_skeins, has_partial != 0, bobbin_label, location, notes))
        })?;
        for r in rows {
            let (key, full_skeins, has_partial, bobbin_label, location, notes) = r?;
            if let Some(thread_id) = ThreadId::parse_storage_key(&key) {
                stash.set_entry(StashEntry {
                    thread_id,
                    full_skeins,
                    has_partial,
                    bobbin_label,
                    location,
                    notes,
                });
            }
        }
        Ok(stash)
    }

    pub fn upsert_entry(&self, entry: &StashEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO stash (thread_key, full_skeins, has_partial, bobbin_label, location, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(thread_key) DO UPDATE SET
                full_skeins = excluded.full_skeins,
                has_partial = excluded.has_partial,
                bobbin_label = excluded.bobbin_label,
                location = excluded.location,
                notes = excluded.notes",
            params![
                entry.thread_id.storage_key(),
                entry.full_skeins,
                if entry.has_partial { 1 } else { 0 },
                entry.bobbin_label,
                entry.location,
                entry.notes
            ],
        )?;
        Ok(())
    }

    pub fn save_stash(&mut self, stash: &Stash) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO stash (thread_key, full_skeins, has_partial, bobbin_label, location, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(thread_key) DO UPDATE SET
                    full_skeins = excluded.full_skeins,
                    has_partial = excluded.has_partial,
                    bobbin_label = excluded.bobbin_label,
                    location = excluded.location,
                    notes = excluded.notes",
            )?;
            for entry in stash.entries.values() {
                stmt.execute(params![
                    entry.thread_id.storage_key(),
                    entry.full_skeins,
                    if entry.has_partial { 1 } else { 0 },
                    entry.bobbin_label,
                    entry.location,
                    entry.notes
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

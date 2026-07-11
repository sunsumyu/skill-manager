use std::path::PathBuf;
use thiserror::Error;
use tracing::debug;

/// SQLite-based local metadata store for skill states and sync status.
pub struct Store {
    db_path: PathBuf,
    conn: Option<rusqlite::Connection>,
}

#[derive(Error, Debug)]
pub enum StoreError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

impl Store {
    /// Open or create the local metadata store.
    pub fn new(db_path: PathBuf) -> Self {
        Self {
            db_path,
            conn: None,
        }
    }

    /// Initialize the database and create tables.
    pub fn init(&mut self) -> Result<(), StoreError> {
        if let Some(parent) = self.db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = rusqlite::Connection::open(&self.db_path)?;

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS skills (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                tool TEXT NOT NULL,
                description TEXT DEFAULT '',
                enabled INTEGER DEFAULT 1,
                sync_status TEXT DEFAULT 'untracked',
                sync_hash TEXT DEFAULT '',
                installed_path TEXT DEFAULT '',
                tags TEXT DEFAULT '',
                category TEXT DEFAULT '',
                risk TEXT DEFAULT '',
                source TEXT DEFAULT '',
                date_added TEXT DEFAULT '',
                last_modified TEXT DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(name, tool)
            );

            CREATE TABLE IF NOT EXISTS sync_metadata (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_state (
                machine_id TEXT PRIMARY KEY,
                last_sync_time TEXT,
                last_sync_hash TEXT
            );
            ",
        )?;

        self.conn = Some(conn);
        debug!("Initialized metadata store at {:?}", self.db_path);
        Ok(())
    }

    /// Upsert a skill's metadata.
    pub fn upsert_skill(
        &mut self,
        name: &str,
        tool: &str,
        enabled: bool,
        tags: &str,
        description: &str,
    ) -> Result<(), StoreError> {
        let conn = self.conn.as_ref().ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("Database not initialized".to_string())
        })?;

        conn.execute(
            "INSERT INTO skills (name, tool, enabled, tags, description, last_modified)
             VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
             ON CONFLICT(name, tool) DO UPDATE SET
                enabled = excluded.enabled,
                tags = excluded.tags,
                description = excluded.description,
                last_modified = datetime('now')",
            rusqlite::params![name, tool, enabled as i32, tags, description],
        )?;

        Ok(())
    }

    /// Mark a skill as synced.
    pub fn mark_synced(&mut self, name: &str, tool: &str, hash: &str) -> Result<(), StoreError> {
        let conn = self.conn.as_ref().ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("Database not initialized".to_string())
        })?;

        conn.execute(
            "UPDATE skills SET sync_status = 'synced', sync_hash = ?1 WHERE name = ?2 AND tool = ?3",
            rusqlite::params![hash, name, tool],
        )?;

        Ok(())
    }

    /// Get last sync hash for a skill.
    pub fn get_sync_hash(&mut self, name: &str, tool: &str) -> Result<Option<String>, StoreError> {
        let conn = self.conn.as_ref().ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("Database not initialized".to_string())
        })?;

        let mut stmt = conn.prepare("SELECT sync_hash FROM skills WHERE name = ?1 AND tool = ?2")?;
        let mut rows = stmt.query(rusqlite::params![name, tool])?;

        match rows.next()? {
            Some(row) => Ok(row.get::<_, Option<String>>(0)?),
            None => Ok(None),
        }
    }

    /// Set machine-specific metadata.
    pub fn set_local_state(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        let conn = self.conn.as_ref().ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("Database not initialized".to_string())
        })?;

        conn.execute(
            "INSERT OR REPLACE INTO sync_metadata (key, value) VALUES (?1, ?2)",
            rusqlite::params![key, value],
        )?;

        Ok(())
    }

    /// Get machine-specific metadata.
    pub fn get_local_state(&mut self, key: &str) -> Result<Option<String>, StoreError> {
        let conn = self.conn.as_ref().ok_or_else(|| {
            rusqlite::Error::InvalidParameterName("Database not initialized".to_string())
        })?;

        let mut stmt = conn.prepare("SELECT value FROM sync_metadata WHERE key = ?1")?;
        let mut rows = stmt.query(rusqlite::params![key])?;

        match rows.next()? {
            Some(row) => Ok(row.get::<_, String>(0).ok()),
            None => Ok(None),
        }
    }
}

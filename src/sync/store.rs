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
}

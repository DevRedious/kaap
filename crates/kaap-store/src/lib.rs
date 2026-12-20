//! Local persistence adapter backed by `SQLite`, `FTS5`, and `SQLCipher`.
//!
//! Role:
//! Implements [`kaap_core::MailStore`] on top of an encrypted `SQLite` database
//! using `rusqlite` with `bundled-sqlcipher-vendored-openssl`, isolating synchronous
//! database calls on `tokio::task::spawn_blocking`.
//!
//! Allowed dependencies:
//! `kaap-core`, `kaap-domain`, `kaap-provider`, `rusqlite`, `thiserror`, `tokio`, `tracing`.
//!
//! Forbidden imports:
//! Must never import UI crates (`kaap-ui`, `dioxus`, `blitz-*`), mail rendering
//! (`kaap-render`), secret keyring backends (`keyring`), or network protocol crates.

use std::path::{Path, PathBuf};

use kaap_core::{CoreError, CoreFuture, MailStore};
use kaap_domain::AccountId;
use kaap_provider::{SyncCursor, SyncDelta};
use rusqlite::Connection;
use thiserror::Error;

/// Errors returned by the `SQLite` + `SQLCipher` storage adapter.
#[derive(Debug, Error)]
pub enum StoreError {
    /// Underlying `SQLite` or `SQLCipher` error.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Blocking database task panicked or was cancelled.
    #[error("database worker join error: {0}")]
    TaskJoin(#[from] tokio::task::JoinError),

    /// Empty encryption key was supplied for `SQLCipher`.
    #[error("database encryption key must not be empty")]
    EmptyEncryptionKey,
}

/// Encrypted local mail store backed by `SQLite` + `FTS5` + `SQLCipher`.
#[derive(Debug, Clone)]
pub struct SqliteStore {
    db_path: PathBuf,
    encryption_key: String,
}

/// Configuration for locating the encrypted profile database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// Filesystem path to the encrypted `SQLCipher` database file.
    pub db_path: PathBuf,
}

impl SqliteStore {
    /// Opens or initializes an encrypted `SQLCipher` database at `db_path`.
    ///
    /// # Errors
    /// Returns [`StoreError::EmptyEncryptionKey`] if `encryption_key` is empty,
    /// or [`StoreError::Sqlite`] if `SQLCipher` initialization or migration fails.
    pub fn open_encrypted(
        db_path: impl AsRef<Path>,
        encryption_key: impl Into<String>,
    ) -> Result<Self, StoreError> {
        let key = encryption_key.into();
        if key.is_empty() {
            return Err(StoreError::EmptyEncryptionKey);
        }

        let path = db_path.as_ref().to_path_buf();
        let conn = Self::open_connection(&path, &key)?;
        Self::init_schema(&conn)?;
        tracing::debug!("initialized encrypted SQLCipher store");

        Ok(Self {
            db_path: path,
            encryption_key: key,
        })
    }

    fn open_connection(path: &Path, key: &str) -> Result<Connection, StoreError> {
        let conn = Connection::open(path)?;
        let escaped_key = key.replace('\'', "''");
        conn.execute_batch(&format!(
            "PRAGMA key = '{escaped_key}';
             PRAGMA cipher_compatibility = 4;
             PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;"
        ))?;
        Ok(conn)
    }

    fn init_schema(conn: &Connection) -> Result<(), StoreError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sync_cursors (
                account_id TEXT PRIMARY KEY,
                token TEXT NOT NULL
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                message_id UNINDEXED,
                subject,
                body_text
            );",
        )?;
        Ok(())
    }
}

impl MailStore for SqliteStore {
    fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>> {
        let path = self.db_path.clone();
        let key = self.encryption_key.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let conn = Self::open_connection(&path, &key)
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let mut stmt = conn
                    .prepare("SELECT token FROM sync_cursors WHERE account_id = ?1")
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let mut rows = stmt
                    .query([account_id.to_string()])
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                if let Some(row) = rows
                    .next()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                {
                    let token: String = row
                        .get(0)
                        .map_err(|err| CoreError::Storage(err.to_string()))?;
                    return Ok(Some(SyncCursor {
                        account_id,
                        folder_id: None,
                        token,
                    }));
                }
                Ok(None)
            })
            .await
            .map_err(|err| CoreError::Storage(err.to_string()))?
        })
    }

    fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()> {
        let path = self.db_path.clone();
        let key = self.encryption_key.clone();
        let account_id = delta.next_cursor.account_id.to_string();
        let token = delta.next_cursor.token.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let mut conn = Self::open_connection(&path, &key)
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let tx = conn
                    .transaction()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                tx.execute(
                    "INSERT INTO sync_cursors (account_id, token) VALUES (?1, ?2)
                     ON CONFLICT(account_id) DO UPDATE SET token = excluded.token",
                    [account_id, token],
                )
                .map_err(|err| CoreError::Storage(err.to_string()))?;
                tx.commit()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(())
            })
            .await
            .map_err(|err| CoreError::Storage(err.to_string()))?
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn sqlcipher_database_rejects_wrong_key() -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-test-{nonce}.db"));

        let _store = SqliteStore::open_encrypted(&db_path, "test-only-random-key")?;

        let raw_conn = Connection::open(&db_path)?;
        let query_res: Result<i64, _> =
            raw_conn.query_row("SELECT count(*) FROM sync_cursors", [], |row| row.get(0));
        assert!(query_res.is_err());

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }
}

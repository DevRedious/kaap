//! Local persistence adapter backed by `SQLite`, `FTS5`, and `SQLCipher`.
//!
//! Role:
//! Implements [`kaap_core::MailStore`] on top of an encrypted `SQLite` database
//! using `rusqlite` with `bundled-sqlcipher-vendored-openssl`, isolating synchronous
//! database calls on `tokio::task::spawn_blocking`.
//!
//! Allowed dependencies:
//! `directories`, `kaap-core`, `kaap-domain`, `kaap-provider`, `rand`,
//! `rusqlite`, `secrecy`, `thiserror`, `tokio`, `tracing`, `uuid`, `zeroize`.
//!
//! Forbidden imports:
//! Must never import UI crates (`kaap-ui`, `dioxus`, `blitz-*`), mail rendering
//! (`kaap-render`), secret keyring backends (`keyring`), or network protocol crates.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use directories::ProjectDirs;
use kaap_core::{CoreError, CoreFuture, ExposeSecret, MailStore, SecretStore, SecretString};
use kaap_domain::{
    Account, AccountId, Folder, FolderId, FolderRole, MailAddress, MessageFlags, MessageId,
    MessageSummary, ProviderKind, ThreadId, Timestamp,
};
use kaap_provider::{
    ImapEndpoint, ImapMessageId, ImapTlsMode, RemoteMessageId, SyncCursor, SyncDelta,
};
use rand::Rng;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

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

    /// Database schema version is newer than supported by this binary.
    #[error("unsupported database schema version {current} (max supported: {max_supported})")]
    UnsupportedSchemaVersion {
        /// Version stored in `PRAGMA user_version`.
        current: u32,
        /// Highest migration version known to this build.
        max_supported: u32,
    },

    /// Operating system data directory could not be resolved.
    #[error("failed to resolve OS application data directory")]
    DataDirUnavailable,

    /// Filesystem I/O failure preparing the local profile directory.
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),

    /// Secret store error while retrieving or storing the `SQLCipher` master key.
    #[error("secret store error: {0}")]
    SecretStore(String),

    /// Encrypted database already exists on disk, while its `SQLCipher` master key is absent
    /// from the OS keyring. Refuses to overwrite the keyring or re-key an existing database.
    #[error(
        "encrypted database already exists at '{}' but its SQLCipher master key is missing from the OS keyring",
        db_path.display()
    )]
    MasterKeyMissing {
        /// Path to the existing database file whose key could not be found.
        db_path: PathBuf,
    },
}

struct Migration {
    version: u32,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: "CREATE TABLE IF NOT EXISTS accounts (
                id TEXT PRIMARY KEY,
                display_name TEXT NOT NULL,
                address TEXT NOT NULL,
                address_display_name TEXT,
                provider TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS folders (
                id TEXT PRIMARY KEY,
                account_id TEXT NOT NULL,
                name TEXT NOT NULL,
                role TEXT NOT NULL,
                unread_count INTEGER NOT NULL,
                total_count INTEGER NOT NULL,
                FOREIGN KEY(account_id) REFERENCES accounts(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                account_id TEXT NOT NULL,
                folder_id TEXT NOT NULL,
                thread_id TEXT,
                from_address TEXT NOT NULL,
                from_display_name TEXT,
                subject TEXT NOT NULL,
                preview TEXT NOT NULL,
                received_at INTEGER NOT NULL,
                flag_seen INTEGER NOT NULL,
                flag_flagged INTEGER NOT NULL,
                flag_answered INTEGER NOT NULL,
                flag_draft INTEGER NOT NULL,
                has_attachments INTEGER NOT NULL,
                FOREIGN KEY(account_id) REFERENCES accounts(id) ON DELETE CASCADE,
                FOREIGN KEY(folder_id) REFERENCES folders(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_messages_folder_received
                ON messages(folder_id, received_at DESC);
            CREATE TABLE IF NOT EXISTS message_recipients (
                message_id TEXT NOT NULL,
                kind TEXT NOT NULL CHECK(kind IN ('to', 'cc')),
                position INTEGER NOT NULL,
                address TEXT NOT NULL,
                display_name TEXT,
                PRIMARY KEY(message_id, kind, position),
                FOREIGN KEY(message_id) REFERENCES messages(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS raw_messages (
                message_id TEXT PRIMARY KEY,
                raw_mime BLOB NOT NULL,
                FOREIGN KEY(message_id) REFERENCES messages(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS sync_cursors (
                account_id TEXT PRIMARY KEY,
                token TEXT NOT NULL,
                FOREIGN KEY(account_id) REFERENCES accounts(id) ON DELETE CASCADE
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                message_id UNINDEXED,
                subject,
                body_text
            );
            CREATE TRIGGER IF NOT EXISTS trg_messages_delete_fts
            AFTER DELETE ON messages
            BEGIN
                DELETE FROM messages_fts WHERE message_id = OLD.id;
            END;",
    },
    Migration {
        version: 2,
        sql: "CREATE TABLE IF NOT EXISTS imap_endpoints (
                account_id TEXT PRIMARY KEY,
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                tls_mode TEXT NOT NULL,
                FOREIGN KEY(account_id) REFERENCES accounts(id) ON DELETE CASCADE
            );
            CREATE TABLE IF NOT EXISTS message_remote_ids (
                message_id TEXT PRIMARY KEY,
                account_id TEXT NOT NULL,
                provider TEXT NOT NULL,
                remote_scope TEXT NOT NULL,
                remote_key TEXT NOT NULL,
                FOREIGN KEY(message_id) REFERENCES messages(id) ON DELETE CASCADE,
                FOREIGN KEY(account_id) REFERENCES accounts(id) ON DELETE CASCADE,
                UNIQUE(account_id, provider, remote_scope, remote_key)
            );
            CREATE INDEX IF NOT EXISTS idx_messages_account_received
                ON messages(account_id, received_at DESC);",
    },
];

const MASTER_KEY_KIND: &str = "sqlcipher_master_key";

/// Resolves the OS-appropriate database file path for the default KAAP profile.
///
/// # Errors
/// Returns [`StoreError::DataDirUnavailable`] if the platform local data directory
/// cannot be determined.
pub fn default_profile_db_path() -> Result<PathBuf, StoreError> {
    let dirs = ProjectDirs::from("fr", "kaap", "kaap").ok_or(StoreError::DataDirUnavailable)?;
    Ok(dirs.data_local_dir().join("kaap.db"))
}

/// Opens or initializes the encrypted profile store in the OS application data directory,
/// generating and persisting a random `SQLCipher` master key on first launch.
///
/// # Errors
/// Returns [`StoreError`] if resolving the data path, accessing `secrets`, or opening/migrating
/// `SQLCipher` fails.
pub async fn open_or_init_profile_store(
    secrets: &dyn SecretStore,
) -> Result<SqliteStore, StoreError> {
    let db_path = default_profile_db_path()?;
    open_or_init_profile_store_at(&db_path, secrets).await
}

/// Opens or initializes an encrypted profile store at an explicit `db_path` using `secrets`.
///
/// Generates and persists a random `SQLCipher` master key only when `db_path` does not exist yet.
/// If `db_path` already exists on disk and no master key is found in `secrets`, returns
/// [`StoreError::MasterKeyMissing`] without modifying `secrets` or the database file.
///
/// # Errors
/// Returns [`StoreError`] if directory creation, keyring read/write, missing master key recovery
/// check, or `SQLCipher` initialization fails.
pub async fn open_or_init_profile_store_at(
    db_path: &Path,
    secrets: &dyn SecretStore,
) -> Result<SqliteStore, StoreError> {
    if let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let db_exists = db_path.try_exists()?;
    let profile_id = AccountId::from_uuid(Uuid::nil());
    let key = if let Some(existing) = secrets
        .get_secret(profile_id, MASTER_KEY_KIND)
        .await
        .map_err(|err| StoreError::SecretStore(err.to_string()))?
    {
        existing
    } else if db_exists {
        return Err(StoreError::MasterKeyMissing {
            db_path: db_path.to_path_buf(),
        });
    } else {
        let mut raw = Zeroizing::new([0_u8; 32]);
        rand::rng().fill(&mut *raw);
        let mut hex = Zeroizing::new(String::with_capacity(64));
        for byte in *raw {
            let _ = write!(&mut *hex, "{byte:02x}");
        }
        let generated = SecretString::from(std::mem::take(&mut *hex));
        secrets
            .set_secret(profile_id, MASTER_KEY_KIND, &generated)
            .await
            .map_err(|err| StoreError::SecretStore(err.to_string()))?;
        generated
    };

    SqliteStore::open_encrypted(db_path, &key)
}

/// Encrypted local mail store backed by `SQLite` + `FTS5` + `SQLCipher`.
#[derive(Debug, Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

/// Configuration for locating the encrypted profile database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// Filesystem path to the encrypted `SQLCipher` database file.
    pub db_path: PathBuf,
}

impl SqliteStore {
    /// Opens and migrates an encrypted `SQLCipher` database once at `db_path`,
    /// sharing a single mutex-guarded connection across async operations.
    ///
    /// # Errors
    /// Returns [`StoreError::EmptyEncryptionKey`] if `encryption_key` is empty,
    /// or [`StoreError::Sqlite`] if `SQLCipher` initialization or migration fails.
    pub fn open_encrypted(
        db_path: impl AsRef<Path>,
        encryption_key: &SecretString,
    ) -> Result<Self, StoreError> {
        if encryption_key.expose_secret().is_empty() {
            return Err(StoreError::EmptyEncryptionKey);
        }

        let mut conn = Self::open_connection(db_path.as_ref(), encryption_key)?;
        Self::migrate(&mut conn)?;
        tracing::debug!("initialized encrypted SQLCipher store with shared connection");

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn open_connection(path: &Path, key: &SecretString) -> Result<Connection, StoreError> {
        let conn = Connection::open(path)?;
        let escaped_key = Zeroizing::new(key.expose_secret().replace('\'', "''"));
        let pragma_sql = Zeroizing::new(format!(
            "PRAGMA key = '{}';
             PRAGMA cipher_compatibility = 4;
             PRAGMA foreign_keys = ON;
             PRAGMA recursive_triggers = ON;
             PRAGMA journal_mode = WAL;",
            *escaped_key
        ));
        conn.execute_batch(&pragma_sql)?;
        Ok(conn)
    }

    fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
        let current_raw: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let max_supported = MIGRATIONS.last().map_or(0, |migration| migration.version);
        let Ok(current) = u32::try_from(current_raw) else {
            return Err(StoreError::UnsupportedSchemaVersion {
                current: u32::MAX,
                max_supported,
            });
        };

        if current > max_supported {
            return Err(StoreError::UnsupportedSchemaVersion {
                current,
                max_supported,
            });
        }

        for migration in MIGRATIONS {
            if migration.version > current {
                let tx = conn.transaction()?;
                tx.execute_batch(migration.sql)?;
                tx.pragma_update(None, "user_version", migration.version)?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    async fn run_blocking<T, F>(&self, op: F) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, CoreError> + Send + 'static,
    {
        let shared = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut conn = shared
                .lock()
                .map_err(|err| CoreError::Storage(format!("database mutex poisoned: {err}")))?;
            op(&mut conn)
        })
        .await
        .map_err(|err| CoreError::Storage(err.to_string()))?
    }
}

fn storage_err(err: impl std::fmt::Display) -> CoreError {
    CoreError::Storage(err.to_string())
}

fn parse_uuid(value: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(value)
        .map_err(|err| CoreError::Storage(format!("invalid UUID '{value}': {err}")))
}

fn encode_provider(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Imap => "imap",
        ProviderKind::Gmail => "gmail",
        ProviderKind::MicrosoftGraph => "microsoft_graph",
    }
}

fn decode_provider(raw: &str) -> Result<ProviderKind, CoreError> {
    match raw {
        "imap" => Ok(ProviderKind::Imap),
        "gmail" => Ok(ProviderKind::Gmail),
        "microsoft_graph" => Ok(ProviderKind::MicrosoftGraph),
        other => Err(CoreError::Storage(format!(
            "unknown provider kind: {other}"
        ))),
    }
}

fn encode_folder_role(role: FolderRole) -> &'static str {
    match role {
        FolderRole::Inbox => "inbox",
        FolderRole::Sent => "sent",
        FolderRole::Drafts => "drafts",
        FolderRole::Archive => "archive",
        FolderRole::Trash => "trash",
        FolderRole::Spam => "spam",
        FolderRole::Custom => "custom",
    }
}

fn decode_folder_role(raw: &str) -> Result<FolderRole, CoreError> {
    match raw {
        "inbox" => Ok(FolderRole::Inbox),
        "sent" => Ok(FolderRole::Sent),
        "drafts" => Ok(FolderRole::Drafts),
        "archive" => Ok(FolderRole::Archive),
        "trash" => Ok(FolderRole::Trash),
        "spam" => Ok(FolderRole::Spam),
        "custom" => Ok(FolderRole::Custom),
        other => Err(CoreError::Storage(format!("unknown folder role: {other}"))),
    }
}

fn upsert_folder_tx(tx: &Transaction<'_>, folder: &Folder) -> Result<(), CoreError> {
    tx.execute(
        "INSERT INTO folders (id, account_id, name, role, unread_count, total_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             account_id = excluded.account_id,
             name = excluded.name,
             role = excluded.role,
             unread_count = excluded.unread_count,
             total_count = excluded.total_count",
        params![
            folder.id().to_string(),
            folder.account_id().to_string(),
            folder.name(),
            encode_folder_role(folder.role()),
            i64::from(folder.unread_count()),
            i64::from(folder.total_count()),
        ],
    )
    .map_err(storage_err)?;
    Ok(())
}

fn upsert_message_summary_tx(
    tx: &Transaction<'_>,
    summary: &MessageSummary,
) -> Result<(), CoreError> {
    let msg_id = summary.id.to_string();
    let thread_id = summary.thread_id.map(|id| id.to_string());
    tx.execute(
        "INSERT INTO messages (
             id, account_id, folder_id, thread_id, from_address, from_display_name,
             subject, preview, received_at, flag_seen, flag_flagged, flag_answered,
             flag_draft, has_attachments
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(id) DO UPDATE SET
             account_id = excluded.account_id,
             folder_id = excluded.folder_id,
             thread_id = excluded.thread_id,
             from_address = excluded.from_address,
             from_display_name = excluded.from_display_name,
             subject = excluded.subject,
             preview = excluded.preview,
             received_at = excluded.received_at,
             flag_seen = excluded.flag_seen,
             flag_flagged = excluded.flag_flagged,
             flag_answered = excluded.flag_answered,
             flag_draft = excluded.flag_draft,
             has_attachments = excluded.has_attachments",
        params![
            msg_id,
            summary.account_id.to_string(),
            summary.folder_id.to_string(),
            thread_id,
            summary.from.as_str(),
            summary.from.display_name(),
            summary.subject,
            summary.preview,
            summary.received_at.as_millis(),
            i64::from(summary.flags.seen),
            i64::from(summary.flags.flagged),
            i64::from(summary.flags.answered),
            i64::from(summary.flags.draft),
            i64::from(summary.has_attachments),
        ],
    )
    .map_err(storage_err)?;

    tx.execute(
        "DELETE FROM message_recipients WHERE message_id = ?1",
        [&msg_id],
    )
    .map_err(storage_err)?;

    for (kind, recipients) in [("to", &summary.to), ("cc", &summary.cc)] {
        for (pos, recipient) in recipients.iter().enumerate() {
            let pos_i64 = i64::try_from(pos).map_err(storage_err)?;
            tx.execute(
                "INSERT INTO message_recipients (message_id, kind, position, address, display_name)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    &msg_id,
                    kind,
                    pos_i64,
                    recipient.as_str(),
                    recipient.display_name(),
                ],
            )
            .map_err(storage_err)?;
        }
    }

    Ok(())
}

fn decode_remote_id(provider: &str, scope: &str, key: &str) -> Result<RemoteMessageId, CoreError> {
    match provider {
        "imap" => {
            let Some((mailbox, validity_str)) = scope.rsplit_once(':') else {
                return Err(CoreError::Storage(format!(
                    "invalid IMAP remote scope: {scope}"
                )));
            };
            let uid_validity: u32 = validity_str.parse().map_err(storage_err)?;
            let uid: u32 = key.parse().map_err(storage_err)?;
            Ok(RemoteMessageId::Imap(ImapMessageId {
                mailbox: mailbox.to_string(),
                uid_validity,
                uid,
            }))
        }
        other => Err(CoreError::Storage(format!(
            "unsupported remote provider slug: {other}"
        ))),
    }
}

fn decode_account_row(row: &rusqlite::Row<'_>) -> Result<Account, CoreError> {
    let id_str: String = row.get(0).map_err(storage_err)?;
    let display_name: String = row.get(1).map_err(storage_err)?;
    let address_str: String = row.get(2).map_err(storage_err)?;
    let address_display_name: Option<String> = row.get(3).map_err(storage_err)?;
    let provider_str: String = row.get(4).map_err(storage_err)?;

    let account_id = AccountId::from_uuid(parse_uuid(&id_str)?);
    let address = MailAddress::parse(&address_str, address_display_name)?;
    let provider = decode_provider(&provider_str)?;
    Ok(Account::new(account_id, display_name, address, provider)?)
}

fn decode_folder_row(row: &rusqlite::Row<'_>) -> Result<Folder, CoreError> {
    let id_str: String = row.get(0).map_err(storage_err)?;
    let account_id_str: String = row.get(1).map_err(storage_err)?;
    let name: String = row.get(2).map_err(storage_err)?;
    let role_str: String = row.get(3).map_err(storage_err)?;
    let unread_raw: i64 = row.get(4).map_err(storage_err)?;
    let total_raw: i64 = row.get(5).map_err(storage_err)?;

    let unread = u32::try_from(unread_raw).map_err(storage_err)?;
    let total = u32::try_from(total_raw).map_err(storage_err)?;
    Ok(Folder::new(
        FolderId::from_uuid(parse_uuid(&id_str)?),
        AccountId::from_uuid(parse_uuid(&account_id_str)?),
        name,
        decode_folder_role(&role_str)?,
        unread,
        total,
    )?)
}

fn load_recipients(
    conn: &Connection,
    message_id: &str,
) -> Result<(Vec<MailAddress>, Vec<MailAddress>), CoreError> {
    let mut stmt = conn
        .prepare(
            "SELECT kind, address, display_name
             FROM message_recipients
             WHERE message_id = ?1
             ORDER BY kind ASC, position ASC",
        )
        .map_err(storage_err)?;
    let mut rows = stmt.query([message_id]).map_err(storage_err)?;
    let mut to = Vec::new();
    let mut cc = Vec::new();
    while let Some(row) = rows.next().map_err(storage_err)? {
        let kind: String = row.get(0).map_err(storage_err)?;
        let addr_str: String = row.get(1).map_err(storage_err)?;
        let display_name: Option<String> = row.get(2).map_err(storage_err)?;
        let addr = MailAddress::parse(&addr_str, display_name)?;
        match kind.as_str() {
            "to" => to.push(addr),
            "cc" => cc.push(addr),
            other => {
                return Err(CoreError::Storage(format!(
                    "unknown recipient kind: {other}"
                )));
            }
        }
    }
    Ok((to, cc))
}

fn decode_message_row(
    conn: &Connection,
    row: &rusqlite::Row<'_>,
) -> Result<MessageSummary, CoreError> {
    let id_str: String = row.get(0).map_err(storage_err)?;
    let account_id_str: String = row.get(1).map_err(storage_err)?;
    let folder_id_str: String = row.get(2).map_err(storage_err)?;
    let thread_id_str: Option<String> = row.get(3).map_err(storage_err)?;
    let from_address: String = row.get(4).map_err(storage_err)?;
    let from_display_name: Option<String> = row.get(5).map_err(storage_err)?;
    let subject: String = row.get(6).map_err(storage_err)?;
    let preview: String = row.get(7).map_err(storage_err)?;
    let received_at_ms: i64 = row.get(8).map_err(storage_err)?;
    let seen: i64 = row.get(9).map_err(storage_err)?;
    let flagged: i64 = row.get(10).map_err(storage_err)?;
    let answered: i64 = row.get(11).map_err(storage_err)?;
    let draft: i64 = row.get(12).map_err(storage_err)?;
    let has_attachments: i64 = row.get(13).map_err(storage_err)?;

    let thread_id = match thread_id_str {
        Some(raw) => Some(ThreadId::from_uuid(parse_uuid(&raw)?)),
        None => None,
    };
    let (to, cc) = load_recipients(conn, &id_str)?;

    Ok(MessageSummary {
        id: MessageId::from_uuid(parse_uuid(&id_str)?),
        account_id: AccountId::from_uuid(parse_uuid(&account_id_str)?),
        folder_id: FolderId::from_uuid(parse_uuid(&folder_id_str)?),
        thread_id,
        from: MailAddress::parse(&from_address, from_display_name)?,
        to,
        cc,
        subject,
        preview,
        received_at: Timestamp::from_unix_millis(received_at_ms)?,
        flags: MessageFlags {
            seen: seen != 0,
            flagged: flagged != 0,
            answered: answered != 0,
            draft: draft != 0,
        },
        has_attachments: has_attachments != 0,
    })
}

impl MailStore for SqliteStore {
    fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let token: Option<String> = conn
                    .query_row(
                        "SELECT token FROM sync_cursors WHERE account_id = ?1",
                        [account_id.to_string()],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(storage_err)?;
                Ok(token.map(|token| SyncCursor {
                    account_id,
                    folder_id: None,
                    token,
                }))
            })
            .await
        })
    }

    fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()> {
        let delta = delta.clone();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let tx = conn.transaction().map_err(storage_err)?;

                for folder in &delta.updated_folders {
                    upsert_folder_tx(&tx, folder)?;
                }

                for reset_folder in &delta.resynced_folders {
                    tx.execute(
                        "DELETE FROM messages WHERE folder_id = ?1",
                        [reset_folder.to_string()],
                    )
                    .map_err(storage_err)?;
                }

                for synced in &delta.updated_messages {
                    let (provider_slug, scope, remote_key) = synced.remote_id.storage_tuple();
                    let existing_id: Option<String> = tx
                        .query_row(
                            "SELECT message_id
                             FROM message_remote_ids
                             WHERE account_id = ?1 AND provider = ?2 AND remote_scope = ?3 AND remote_key = ?4",
                            params![
                                synced.summary.account_id.to_string(),
                                provider_slug,
                                &scope,
                                &remote_key,
                            ],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(storage_err)?;

                    let mut effective_summary = synced.summary.clone();
                    if let Some(existing_str) = existing_id {
                        effective_summary.id = MessageId::from_uuid(parse_uuid(&existing_str)?);
                    }

                    upsert_message_summary_tx(&tx, &effective_summary)?;

                    tx.execute(
                        "INSERT INTO message_remote_ids (
                             message_id, account_id, provider, remote_scope, remote_key
                         ) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(account_id, provider, remote_scope, remote_key) DO NOTHING",
                        params![
                            effective_summary.id.to_string(),
                            effective_summary.account_id.to_string(),
                            provider_slug,
                            scope,
                            remote_key,
                        ],
                    )
                    .map_err(storage_err)?;
                }

                for deleted_id in &delta.deleted_messages {
                    tx.execute(
                        "DELETE FROM messages WHERE id = ?1",
                        [deleted_id.to_string()],
                    )
                    .map_err(storage_err)?;
                }
                for change in &delta.flag_changes {
                    tx.execute(
                        "UPDATE messages
                         SET flag_seen = ?2, flag_flagged = ?3, flag_answered = ?4, flag_draft = ?5
                         WHERE id = ?1",
                        params![
                            change.message_id.to_string(),
                            i64::from(change.flags.seen),
                            i64::from(change.flags.flagged),
                            i64::from(change.flags.answered),
                            i64::from(change.flags.draft),
                        ],
                    )
                    .map_err(storage_err)?;
                }

                tx.execute(
                    "INSERT INTO sync_cursors (account_id, token) VALUES (?1, ?2)
                     ON CONFLICT(account_id) DO UPDATE SET token = excluded.token",
                    [
                        delta.next_cursor.account_id.to_string(),
                        delta.next_cursor.token.clone(),
                    ],
                )
                .map_err(storage_err)?;

                tx.commit().map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn list_accounts(&self) -> CoreFuture<'_, Vec<Account>> {
        Box::pin(async move {
            self.run_blocking(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, display_name, address, address_display_name, provider
                         FROM accounts ORDER BY id ASC",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt.query([]).map_err(storage_err)?;
                let mut out = Vec::new();
                while let Some(row) = rows.next().map_err(storage_err)? {
                    out.push(decode_account_row(row)?);
                }
                Ok(out)
            })
            .await
        })
    }

    fn get_account(&self, account_id: AccountId) -> CoreFuture<'_, Option<Account>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, display_name, address, address_display_name, provider
                         FROM accounts WHERE id = ?1",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt.query([account_id.to_string()]).map_err(storage_err)?;
                rows.next()
                    .map_err(storage_err)?
                    .map(decode_account_row)
                    .transpose()
            })
            .await
        })
    }

    fn upsert_account<'a>(&'a self, account: &'a Account) -> CoreFuture<'a, ()> {
        let account = account.clone();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO accounts (id, display_name, address, address_display_name, provider)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(id) DO UPDATE SET
                         display_name = excluded.display_name,
                         address = excluded.address,
                         address_display_name = excluded.address_display_name,
                         provider = excluded.provider",
                    params![
                        account.id().to_string(),
                        account.display_name(),
                        account.address().as_str(),
                        account.address().display_name(),
                        encode_provider(account.provider()),
                    ],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn delete_account(&self, account_id: AccountId) -> CoreFuture<'_, ()> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                conn.execute(
                    "DELETE FROM accounts WHERE id = ?1",
                    [account_id.to_string()],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn list_folders(&self, account_id: AccountId) -> CoreFuture<'_, Vec<Folder>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, account_id, name, role, unread_count, total_count
                         FROM folders WHERE account_id = ?1 ORDER BY name ASC",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt.query([account_id.to_string()]).map_err(storage_err)?;
                let mut out = Vec::new();
                while let Some(row) = rows.next().map_err(storage_err)? {
                    out.push(decode_folder_row(row)?);
                }
                Ok(out)
            })
            .await
        })
    }

    fn upsert_folders<'a>(
        &'a self,
        _account_id: AccountId,
        folders: &'a [Folder],
    ) -> CoreFuture<'a, ()> {
        let folders = folders.to_vec();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let tx = conn.transaction().map_err(storage_err)?;
                for folder in &folders {
                    upsert_folder_tx(&tx, folder)?;
                }
                tx.commit().map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn upsert_imap_endpoint<'a>(&'a self, endpoint: &'a ImapEndpoint) -> CoreFuture<'a, ()> {
        let endpoint = endpoint.clone();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO imap_endpoints (account_id, host, port, tls_mode)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(account_id) DO UPDATE SET
                         host = excluded.host,
                         port = excluded.port,
                         tls_mode = excluded.tls_mode",
                    params![
                        endpoint.account_id.to_string(),
                        endpoint.host,
                        i64::from(endpoint.port),
                        endpoint.tls_mode.as_str(),
                    ],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn get_imap_endpoint(&self, account_id: AccountId) -> CoreFuture<'_, Option<ImapEndpoint>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let row: Option<(String, i64, String)> = conn
                    .query_row(
                        "SELECT host, port, tls_mode FROM imap_endpoints WHERE account_id = ?1",
                        [account_id.to_string()],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()
                    .map_err(storage_err)?;
                let Some((host, port_raw, tls_str)) = row else {
                    return Ok(None);
                };
                let port = u16::try_from(port_raw).map_err(storage_err)?;
                let tls_mode = ImapTlsMode::parse(&tls_str)?;
                Ok(Some(ImapEndpoint {
                    account_id,
                    host,
                    port,
                    tls_mode,
                }))
            })
            .await
        })
    }

    fn list_messages(
        &self,
        folder_id: FolderId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, account_id, folder_id, thread_id, from_address, from_display_name,
                                subject, preview, received_at, flag_seen, flag_flagged,
                                flag_answered, flag_draft, has_attachments
                         FROM messages
                         WHERE folder_id = ?1
                         ORDER BY received_at DESC
                         LIMIT ?2 OFFSET ?3",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt
                    .query(params![
                        folder_id.to_string(),
                        i64::from(limit),
                        i64::from(offset)
                    ])
                    .map_err(storage_err)?;
                let mut out = Vec::new();
                while let Some(row) = rows.next().map_err(storage_err)? {
                    out.push(decode_message_row(conn, row)?);
                }
                Ok(out)
            })
            .await
        })
    }

    fn list_account_messages(
        &self,
        account_id: AccountId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, account_id, folder_id, thread_id, from_address, from_display_name,
                                subject, preview, received_at, flag_seen, flag_flagged,
                                flag_answered, flag_draft, has_attachments
                         FROM messages
                         WHERE account_id = ?1
                         ORDER BY received_at DESC
                         LIMIT ?2 OFFSET ?3",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt
                    .query(params![
                        account_id.to_string(),
                        i64::from(limit),
                        i64::from(offset)
                    ])
                    .map_err(storage_err)?;
                let mut out = Vec::new();
                while let Some(row) = rows.next().map_err(storage_err)? {
                    out.push(decode_message_row(conn, row)?);
                }
                Ok(out)
            })
            .await
        })
    }

    fn get_message_summary(&self, message_id: MessageId) -> CoreFuture<'_, Option<MessageSummary>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, account_id, folder_id, thread_id, from_address, from_display_name,
                                subject, preview, received_at, flag_seen, flag_flagged,
                                flag_answered, flag_draft, has_attachments
                         FROM messages
                         WHERE id = ?1",
                    )
                    .map_err(storage_err)?;
                let mut rows = stmt.query([message_id.to_string()]).map_err(storage_err)?;
                rows.next()
                    .map_err(storage_err)?
                    .map(|row| decode_message_row(conn, row))
                    .transpose()
            })
            .await
        })
    }

    fn get_remote_id(&self, message_id: MessageId) -> CoreFuture<'_, Option<RemoteMessageId>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let row: Option<(String, String, String)> = conn
                    .query_row(
                        "SELECT provider, remote_scope, remote_key
                         FROM message_remote_ids WHERE message_id = ?1",
                        [message_id.to_string()],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()
                    .map_err(storage_err)?;
                row.map(|(provider, scope, key)| decode_remote_id(&provider, &scope, &key))
                    .transpose()
            })
            .await
        })
    }

    fn upsert_message_summary<'a>(&'a self, summary: &'a MessageSummary) -> CoreFuture<'a, ()> {
        let summary = summary.clone();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                let tx = conn.transaction().map_err(storage_err)?;
                upsert_message_summary_tx(&tx, &summary)?;
                tx.commit().map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn store_raw_message<'a>(
        &'a self,
        message_id: MessageId,
        raw_mime: &'a [u8],
    ) -> CoreFuture<'a, ()> {
        let raw_mime = raw_mime.to_vec();
        Box::pin(async move {
            self.run_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO raw_messages (message_id, raw_mime) VALUES (?1, ?2)
                     ON CONFLICT(message_id) DO UPDATE SET raw_mime = excluded.raw_mime",
                    params![message_id.to_string(), raw_mime],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await
        })
    }

    fn load_raw_message(&self, message_id: MessageId) -> CoreFuture<'_, Option<Vec<u8>>> {
        Box::pin(async move {
            self.run_blocking(move |conn| {
                conn.query_row(
                    "SELECT raw_mime FROM raw_messages WHERE message_id = ?1",
                    [message_id.to_string()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(storage_err)
            })
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kaap_provider::SyncedMessage;
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn sqlcipher_database_rejects_wrong_key() -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-test-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");

        let _store = SqliteStore::open_encrypted(&db_path, &key)?;

        let raw_conn = Connection::open(&db_path)?;
        let query_res: Result<i64, _> =
            raw_conn.query_row("SELECT count(*) FROM sync_cursors", [], |row| row.get(0));
        assert!(query_res.is_err());

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[test]
    fn sqlcipher_rejects_empty_secret_key() -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-empty-key-{nonce}.db"));
        let empty = SecretString::from("");

        let res = SqliteStore::open_encrypted(&db_path, &empty);
        assert!(matches!(res, Err(StoreError::EmptyEncryptionKey)));

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_roundtrips_accounts_folders_messages_and_raw_mime()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-roundtrip-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        let account_id = AccountId::new();
        let account = Account::new(
            account_id,
            "Work",
            MailAddress::parse("work@example.org", Some("Work".to_string()))?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;
        assert_eq!(store.get_account(account_id).await?, Some(account.clone()));
        assert_eq!(store.list_accounts().await?.len(), 1);

        let folder_id = FolderId::new();
        let folder = Folder::new(folder_id, account_id, "Inbox", FolderRole::Inbox, 1, 2)?;
        store
            .upsert_folders(account_id, std::slice::from_ref(&folder))
            .await?;
        assert_eq!(store.list_folders(account_id).await?, vec![folder]);

        let msg_id = MessageId::new();
        let summary = MessageSummary {
            id: msg_id,
            account_id,
            folder_id,
            thread_id: Some(ThreadId::new()),
            from: MailAddress::parse("alice@example.org", None)?,
            to: vec![MailAddress::parse("work@example.org", None)?],
            cc: vec![MailAddress::parse(
                "cc@example.org",
                Some("CC".to_string()),
            )?],
            subject: "Weekly update".to_string(),
            preview: "Summary preview".to_string(),
            received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
            flags: MessageFlags {
                seen: true,
                ..MessageFlags::default()
            },
            has_attachments: true,
        };
        store.upsert_message_summary(&summary).await?;
        store
            .store_raw_message(msg_id, b"Subject: Weekly update\r\n\r\nBody")
            .await?;

        assert_eq!(
            store.get_message_summary(msg_id).await?,
            Some(summary.clone())
        );
        assert_eq!(store.list_messages(folder_id, 10, 0).await?, vec![summary]);
        assert_eq!(
            store.load_raw_message(msg_id).await?.as_deref(),
            Some(b"Subject: Weekly update\r\n\r\nBody".as_slice())
        );

        store.delete_account(account_id).await?;
        assert!(store.get_account(account_id).await?.is_none());

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_reuses_single_shared_connection() -> Result<(), Box<dyn std::error::Error>>
    {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-shared-conn-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        // Connection-scoped TEMP TABLE only persists when subsequent operations share the same SQLite handle.
        store
            .run_blocking(|conn| {
                conn.execute_batch(
                    "CREATE TEMP TABLE conn_probe (marker TEXT NOT NULL);
                     INSERT INTO conn_probe (marker) VALUES ('single-handle');",
                )
                .map_err(storage_err)
            })
            .await?;

        let account = Account::new(
            AccountId::new(),
            "Shared",
            MailAddress::parse("shared@example.org", None)?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;

        let (listed, probed) = tokio::join!(
            store.list_accounts(),
            store.run_blocking(|conn| {
                conn.query_row("SELECT marker FROM conn_probe", [], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(storage_err)
            })
        );
        assert_eq!(listed?.len(), 1);
        assert_eq!(probed?, "single-handle");

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_cleans_fts_via_trigger_on_message_delete()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-fts-trigger-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let msg_id = MessageId::new();

        let account = Account::new(
            account_id,
            "Inbox Account",
            MailAddress::parse("user@example.org", None)?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;
        let folder = Folder::new(folder_id, account_id, "Inbox", FolderRole::Inbox, 0, 1)?;
        store
            .upsert_folders(account_id, std::slice::from_ref(&folder))
            .await?;

        let summary = MessageSummary {
            id: msg_id,
            account_id,
            folder_id,
            thread_id: None,
            from: MailAddress::parse("sender@example.org", None)?,
            to: vec![MailAddress::parse("user@example.org", None)?],
            cc: Vec::new(),
            subject: "Trigger subject".to_string(),
            preview: "Body preview".to_string(),
            received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
            flags: MessageFlags::default(),
            has_attachments: false,
        };
        store.upsert_message_summary(&summary).await?;
        store
            .run_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO messages_fts (message_id, subject, body_text) VALUES (?1, ?2, ?3)",
                    params![msg_id.to_string(), "Trigger subject", "Searchable body"],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await?;

        let delta = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "uid:10".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: Vec::new(),
            deleted_messages: vec![msg_id],
            flag_changes: Vec::new(),
            updated_folders: Vec::new(),
        };
        store.apply_sync_delta(&delta).await?;

        let fts_count = store
            .run_blocking(move |conn| {
                conn.query_row(
                    "SELECT count(*) FROM messages_fts WHERE message_id = ?1",
                    [msg_id.to_string()],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(storage_err)
            })
            .await?;
        assert_eq!(fts_count, 0);

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_cascades_sync_cursors_and_fts_on_account_delete()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-cascade-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let msg_id = MessageId::new();

        let account = Account::new(
            account_id,
            "Cascade Account",
            MailAddress::parse("cascade@example.org", None)?,
            ProviderKind::Gmail,
        )?;
        store.upsert_account(&account).await?;
        let folder = Folder::new(folder_id, account_id, "Inbox", FolderRole::Inbox, 0, 1)?;
        store
            .upsert_folders(account_id, std::slice::from_ref(&folder))
            .await?;
        let summary = MessageSummary {
            id: msg_id,
            account_id,
            folder_id,
            thread_id: None,
            from: MailAddress::parse("sender@example.org", None)?,
            to: vec![MailAddress::parse("cascade@example.org", None)?],
            cc: Vec::new(),
            subject: "Cascade".to_string(),
            preview: "Snippet".to_string(),
            received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
            flags: MessageFlags::default(),
            has_attachments: false,
        };
        store.upsert_message_summary(&summary).await?;
        store
            .run_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO messages_fts (message_id, subject, body_text) VALUES (?1, ?2, ?3)",
                    params![msg_id.to_string(), "Cascade", "Cascade body"],
                )
                .map_err(storage_err)?;
                Ok(())
            })
            .await?;

        let delta = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: None,
                token: "history:123".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: Vec::new(),
            deleted_messages: Vec::new(),
            flag_changes: Vec::new(),
            updated_folders: Vec::new(),
        };
        store.apply_sync_delta(&delta).await?;
        assert!(store.load_cursor(account_id).await?.is_some());

        store.delete_account(account_id).await?;
        assert!(store.load_cursor(account_id).await?.is_none());

        let fts_count = store
            .run_blocking(move |conn| {
                conn.query_row(
                    "SELECT count(*) FROM messages_fts WHERE message_id = ?1",
                    [msg_id.to_string()],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(storage_err)
            })
            .await?;
        assert_eq!(fts_count, 0);

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_applies_numbered_migrations_via_user_version()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-migrations-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");

        {
            let store = SqliteStore::open_encrypted(&db_path, &key)?;
            let version = store
                .run_blocking(|conn| {
                    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
                        .map_err(storage_err)
                })
                .await?;
            assert_eq!(version, 2);
        }

        // Re-opening at the latest version is idempotent and preserves user_version.
        {
            let store = SqliteStore::open_encrypted(&db_path, &key)?;
            let version = store
                .run_blocking(|conn| {
                    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
                        .map_err(storage_err)
                })
                .await?;
            assert_eq!(version, 2);

            store
                .run_blocking(|conn| {
                    conn.pragma_update(None, "user_version", 999_u32)
                        .map_err(storage_err)
                })
                .await?;
        }

        let err = SqliteStore::open_encrypted(&db_path, &key);
        assert!(matches!(
            err,
            Err(StoreError::UnsupportedSchemaVersion {
                current: 999,
                max_supported: 2
            })
        ));

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_apply_sync_delta_is_idempotent() -> Result<(), Box<dyn std::error::Error>>
    {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-idempotent-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let account = Account::new(
            account_id,
            "IMAP Account",
            MailAddress::parse("user@example.org", None)?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;
        let folder = Folder::new(folder_id, account_id, "INBOX", FolderRole::Inbox, 1, 1)?;

        let first_id = MessageId::new();
        let remote = RemoteMessageId::Imap(ImapMessageId {
            mailbox: "INBOX".to_string(),
            uid_validity: 100,
            uid: 55,
        });
        let delta1 = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "imap:v1:100:55".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: vec![SyncedMessage {
                remote_id: remote.clone(),
                summary: MessageSummary {
                    id: first_id,
                    account_id,
                    folder_id,
                    thread_id: None,
                    from: MailAddress::parse("sender@example.org", None)?,
                    to: vec![MailAddress::parse("user@example.org", None)?],
                    cc: Vec::new(),
                    subject: "First pass".to_string(),
                    preview: String::new(),
                    received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
                    flags: MessageFlags::default(),
                    has_attachments: false,
                },
            }],
            deleted_messages: Vec::new(),
            flag_changes: Vec::new(),
            updated_folders: std::slice::from_ref(&folder).to_vec(),
        };
        store.apply_sync_delta(&delta1).await?;

        // Re-running with a new generated MessageId but the same remote identity must not duplicate.
        let delta2 = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "imap:v1:100:55".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: vec![SyncedMessage {
                remote_id: remote.clone(),
                summary: MessageSummary {
                    id: MessageId::new(),
                    account_id,
                    folder_id,
                    thread_id: None,
                    from: MailAddress::parse("sender@example.org", None)?,
                    to: vec![MailAddress::parse("user@example.org", None)?],
                    cc: Vec::new(),
                    subject: "Updated pass".to_string(),
                    preview: String::new(),
                    received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
                    flags: MessageFlags {
                        seen: true,
                        ..MessageFlags::default()
                    },
                    has_attachments: false,
                },
            }],
            deleted_messages: Vec::new(),
            flag_changes: Vec::new(),
            updated_folders: Vec::new(),
        };
        store.apply_sync_delta(&delta2).await?;

        let listed = store.list_account_messages(account_id, 20, 0).await?;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, first_id);
        assert_eq!(listed[0].subject, "Updated pass");
        assert!(listed[0].flags.seen);
        assert_eq!(store.get_remote_id(first_id).await?, Some(remote));

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[tokio::test]
    async fn sqlite_store_resets_folder_on_uidvalidity_resync()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-store-resync-{nonce}.db"));
        let key = SecretString::from("test-only-random-key");
        let store = SqliteStore::open_encrypted(&db_path, &key)?;

        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let account = Account::new(
            account_id,
            "IMAP Account",
            MailAddress::parse("resync@example.org", None)?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;
        let folder = Folder::new(folder_id, account_id, "INBOX", FolderRole::Inbox, 1, 1)?;

        let old_id = MessageId::new();
        let delta_old = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "imap:v1:100:55".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: vec![SyncedMessage {
                remote_id: RemoteMessageId::Imap(ImapMessageId {
                    mailbox: "INBOX".to_string(),
                    uid_validity: 100,
                    uid: 55,
                }),
                summary: MessageSummary {
                    id: old_id,
                    account_id,
                    folder_id,
                    thread_id: None,
                    from: MailAddress::parse("old@example.org", None)?,
                    to: vec![MailAddress::parse("resync@example.org", None)?],
                    cc: Vec::new(),
                    subject: "Old epoch".to_string(),
                    preview: String::new(),
                    received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
                    flags: MessageFlags::default(),
                    has_attachments: false,
                },
            }],
            deleted_messages: Vec::new(),
            flag_changes: Vec::new(),
            updated_folders: std::slice::from_ref(&folder).to_vec(),
        };
        store.apply_sync_delta(&delta_old).await?;

        let new_id = MessageId::new();
        let delta_reset = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "imap:v1:200:1".to_string(),
            },
            resynced_folders: vec![folder_id],
            updated_messages: vec![SyncedMessage {
                remote_id: RemoteMessageId::Imap(ImapMessageId {
                    mailbox: "INBOX".to_string(),
                    uid_validity: 200,
                    uid: 1,
                }),
                summary: MessageSummary {
                    id: new_id,
                    account_id,
                    folder_id,
                    thread_id: None,
                    from: MailAddress::parse("new@example.org", None)?,
                    to: vec![MailAddress::parse("resync@example.org", None)?],
                    cc: Vec::new(),
                    subject: "New epoch".to_string(),
                    preview: String::new(),
                    received_at: Timestamp::from_unix_millis(1_700_000_010_000)?,
                    flags: MessageFlags::default(),
                    has_attachments: false,
                },
            }],
            deleted_messages: Vec::new(),
            flag_changes: Vec::new(),
            updated_folders: Vec::new(),
        };
        store.apply_sync_delta(&delta_reset).await?;

        let after_reset = store.list_messages(folder_id, 20, 0).await?;
        assert_eq!(after_reset.len(), 1);
        assert_eq!(after_reset[0].id, new_id);
        assert!(store.get_message_summary(old_id).await?.is_none());

        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[derive(Default)]
    struct TestSecretStore {
        entries: Mutex<HashMap<(AccountId, String), String>>,
    }

    impl SecretStore for TestSecretStore {
        fn get_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
        ) -> CoreFuture<'a, Option<SecretString>> {
            Box::pin(async move {
                let guard = self
                    .entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?;
                Ok(guard
                    .get(&(account_id, kind.to_string()))
                    .map(|val| SecretString::from(val.as_str())))
            })
        }

        fn set_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
            value: &'a SecretString,
        ) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?
                    .insert(
                        (account_id, kind.to_string()),
                        value.expose_secret().to_string(),
                    );
                Ok(())
            })
        }

        fn delete_secret<'a>(&'a self, account_id: AccountId, kind: &'a str) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?
                    .remove(&(account_id, kind.to_string()));
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn open_or_init_profile_store_at_generates_and_reuses_master_key()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path = std::env::temp_dir().join(format!("kaap-profile-bootstrap-{nonce}/kaap.db"));
        let secrets = TestSecretStore::default();

        {
            let store = open_or_init_profile_store_at(&db_path, &secrets).await?;
            let account = Account::new(
                AccountId::new(),
                "Bootstrap",
                MailAddress::parse("boot@example.org", None)?,
                ProviderKind::Imap,
            )?;
            store.upsert_account(&account).await?;
        }

        // Second open reuses the generated key stored in SecretStore and reads persisted data.
        let reopened = open_or_init_profile_store_at(&db_path, &secrets).await?;
        assert_eq!(reopened.list_accounts().await?.len(), 1);

        if let Some(dir) = db_path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }

    #[tokio::test]
    async fn open_or_init_profile_store_at_errors_without_overwriting_keyring_when_db_exists()
    -> Result<(), Box<dyn std::error::Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let db_path =
            std::env::temp_dir().join(format!("kaap-profile-missing-key-{nonce}/kaap.db"));
        let initial_secrets = TestSecretStore::default();

        {
            let store = open_or_init_profile_store_at(&db_path, &initial_secrets).await?;
            let account = Account::new(
                AccountId::new(),
                "Existing Profile",
                MailAddress::parse("existing@example.org", None)?,
                ProviderKind::Imap,
            )?;
            store.upsert_account(&account).await?;
        }

        // Simulate a cleared/locked/different keyring while the encrypted database file exists.
        let empty_secrets = TestSecretStore::default();
        let err = open_or_init_profile_store_at(&db_path, &empty_secrets)
            .await
            .err()
            .ok_or("expected MasterKeyMissing error when database exists without keyring key")?;

        assert!(
            matches!(err, StoreError::MasterKeyMissing { db_path: ref p } if p == &db_path),
            "unexpected error: {err:?}"
        );
        assert!(
            empty_secrets
                .entries
                .lock()
                .map_err(|lock_err| lock_err.to_string())?
                .is_empty(),
            "keyring must not be written when existing database has no master key"
        );

        // Original keyring still unlocks the untouched database.
        let reopened = open_or_init_profile_store_at(&db_path, &initial_secrets).await?;
        assert_eq!(reopened.list_accounts().await?.len(), 1);

        if let Some(dir) = db_path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }
}

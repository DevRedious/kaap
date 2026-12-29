//! Application use cases and hexagonal ports for KAAP.
//!
//! Role:
//! Orchestrates domain workflows (`SyncService`, `OutboxService`) through abstract
//! outbound ports (`MailStore`, `OutboxStore`, `SearchIndex`, `SecretStore`, `Clock`)
//! and `kaap_provider::ProviderAdapter`.
//!
//! Allowed dependencies:
//! `kaap-domain`, `kaap-provider`, `secrecy`, `thiserror`, and `uuid`.
//!
//! Forbidden imports:
//! Must never import concrete adapters (`kaap-store`, `kaap-secrets`, `kaap-render`,
//! `kaap-ui`), database engines (`rusqlite`), keyring crates (`keyring`),
//! HTTP clients, or UI frameworks (`dioxus`, `blitz-*`).

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use kaap_domain::{
    Account, AccountId, DomainError, Folder, FolderId, MessageId, MessageSummary, Timestamp,
};
use kaap_provider::{
    ImapEndpoint, MailMutation, ProviderAdapter, ProviderError, RemoteMessageId, SyncCursor,
    SyncDelta,
};
pub use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;
use uuid::Uuid;

/// Boxed asynchronous future used by application ports.
pub type CoreFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, CoreError>> + Send + 'a>>;

/// Typed application layer errors.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Local persistence port failure.
    #[error("storage error: {0}")]
    Storage(String),

    /// Secret store port failure.
    #[error("secret store error: {0}")]
    SecretStore(String),

    /// Domain invariant violation.
    #[error("domain error: {0}")]
    Domain(#[from] DomainError),

    /// Remote mail provider error.
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
}

/// Unique time-ordered (`UUIDv7`) identifier for an offline outbox action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PendingActionId(Uuid);

impl PendingActionId {
    /// Generates a new time-ordered pending action identifier (`UUIDv7`).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wraps an existing UUID value.
    #[must_use]
    pub const fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    /// Returns the underlying UUID value.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for PendingActionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for PendingActionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Discriminator for queued outbox actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PendingActionKind {
    /// Outbound message submission.
    Send,
    /// Remote message state mutation replay.
    Mutation,
}

/// Typed payload carried by a [`PendingAction`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingActionPayload {
    /// Raw RFC 5322 / MIME bytes queued for outbound submission.
    SendMime(Vec<u8>),
    /// Provider mutation queued for remote execution.
    Mutation(MailMutation),
}

/// Execution lifecycle status of a queued outbox action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingActionStatus {
    /// Waiting to run at or after `next_attempt_at`.
    Pending,
    /// Paused until the user re-authenticates the account.
    PausedAuth,
    /// Completed remotely and acknowledged.
    Completed,
    /// Failed permanently without blocking remaining actions.
    Failed(String),
}

/// Durable outbound action stored in `pending_actions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAction {
    /// Unique action identifier (`UUIDv7`) guaranteeing idempotent tracking.
    pub id: PendingActionId,
    /// Account on which this action executes.
    pub account_id: AccountId,
    /// Kind of queued operation.
    pub kind: PendingActionKind,
    /// Serialized/typed operation payload.
    pub payload: PendingActionPayload,
    /// Number of failed delivery attempts recorded so far.
    pub attempts: u32,
    /// Earliest UTC timestamp at which the next attempt may run.
    pub next_attempt_at: Timestamp,
    /// Current action status.
    pub status: PendingActionStatus,
}

impl PendingAction {
    /// Creates a new pending outbound send action ready to execute at `next_attempt_at`.
    #[must_use]
    pub fn new_send(account_id: AccountId, raw_mime: Vec<u8>, next_attempt_at: Timestamp) -> Self {
        Self {
            id: PendingActionId::new(),
            account_id,
            kind: PendingActionKind::Send,
            payload: PendingActionPayload::SendMime(raw_mime),
            attempts: 0,
            next_attempt_at,
            status: PendingActionStatus::Pending,
        }
    }

    /// Creates a new pending state mutation action ready to execute at `next_attempt_at`.
    #[must_use]
    pub fn new_mutation(
        account_id: AccountId,
        mutation: MailMutation,
        next_attempt_at: Timestamp,
    ) -> Self {
        Self {
            id: PendingActionId::new(),
            account_id,
            kind: PendingActionKind::Mutation,
            payload: PendingActionPayload::Mutation(mutation),
            attempts: 0,
            next_attempt_at,
            status: PendingActionStatus::Pending,
        }
    }
}

/// Port for transactional local persistence (`SQLite` + `SQLCipher`).
pub trait MailStore: Send + Sync {
    /// Loads the latest synchronization cursor for an account, if present.
    fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>>;

    /// Persists an incremental synchronization delta and its updated cursor atomically.
    fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()>;

    /// Lists all configured local accounts.
    fn list_accounts(&self) -> CoreFuture<'_, Vec<Account>>;

    /// Loads a configured account by identifier, if present.
    fn get_account(&self, account_id: AccountId) -> CoreFuture<'_, Option<Account>>;

    /// Inserts or updates a configured account.
    fn upsert_account<'a>(&'a self, account: &'a Account) -> CoreFuture<'a, ()>;

    /// Deletes a configured account and its associated metadata.
    fn delete_account(&self, account_id: AccountId) -> CoreFuture<'_, ()>;

    /// Lists folders cached locally for an account.
    fn list_folders(&self, account_id: AccountId) -> CoreFuture<'_, Vec<Folder>>;

    /// Inserts or updates folders belonging to an account.
    fn upsert_folders<'a>(
        &'a self,
        account_id: AccountId,
        folders: &'a [Folder],
    ) -> CoreFuture<'a, ()>;

    /// Inserts or updates IMAP endpoint configuration for an account.
    fn upsert_imap_endpoint<'a>(&'a self, endpoint: &'a ImapEndpoint) -> CoreFuture<'a, ()>;

    /// Loads IMAP endpoint configuration for an account, if present.
    fn get_imap_endpoint(&self, account_id: AccountId) -> CoreFuture<'_, Option<ImapEndpoint>>;

    /// Lists paginated message summaries inside `folder_id`.
    fn list_messages(
        &self,
        folder_id: FolderId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>>;

    /// Lists paginated message summaries across an entire account (newest first).
    fn list_account_messages(
        &self,
        account_id: AccountId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>>;

    /// Loads a single message summary by identifier, if present.
    fn get_message_summary(&self, message_id: MessageId) -> CoreFuture<'_, Option<MessageSummary>>;

    /// Resolves the remote provider identity for a stored local message, if recorded.
    fn get_remote_id(&self, message_id: MessageId) -> CoreFuture<'_, Option<RemoteMessageId>>;

    /// Inserts or updates a single message summary.
    fn upsert_message_summary<'a>(&'a self, summary: &'a MessageSummary) -> CoreFuture<'a, ()>;

    /// Stores raw RFC 5322 / MIME bytes for a message.
    fn store_raw_message<'a>(
        &'a self,
        message_id: MessageId,
        raw_mime: &'a [u8],
    ) -> CoreFuture<'a, ()>;

    /// Loads raw RFC 5322 / MIME bytes for a message, if cached locally.
    fn load_raw_message(&self, message_id: MessageId) -> CoreFuture<'_, Option<Vec<u8>>>;
}

/// Port for durable persistence of the `pending_actions` offline outbox queue.
pub trait OutboxStore: Send + Sync {
    /// Enqueues a new pending action.
    fn enqueue(&self, action: PendingAction) -> CoreFuture<'_, ()>;

    /// Returns the oldest pending action whose `next_attempt_at <= now`.
    fn next_due(&self, now: Timestamp) -> CoreFuture<'_, Option<PendingAction>>;

    /// Marks an action as successfully completed.
    fn mark_done(&self, id: PendingActionId) -> CoreFuture<'_, ()>;

    /// Marks an action as permanently failed with an error reason.
    fn mark_failed<'a>(&'a self, id: PendingActionId, reason: &'a str) -> CoreFuture<'a, ()>;

    /// Pauses an action after an authentication failure until re-authentication.
    fn mark_paused_auth(&self, id: PendingActionId) -> CoreFuture<'_, ()>;

    /// Increments the attempt counter and schedules the next retry timestamp.
    fn reschedule(&self, id: PendingActionId, next_attempt_at: Timestamp) -> CoreFuture<'_, ()>;
}

/// Port for local full-text message search (e.g., `SQLite FTS5`).
pub trait SearchIndex: Send + Sync {
    /// Searches indexed messages in `account_id` matching `query` up to `limit` hits.
    fn search<'a>(
        &'a self,
        account_id: AccountId,
        query: &'a str,
        limit: u32,
    ) -> CoreFuture<'a, Vec<MessageId>>;
}

/// Narrows a folder listing to the messages a reader asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum MessageFilter {
    /// Every message of the folder.
    #[default]
    All,
    /// Messages not read yet.
    Unread,
    /// Messages carrying at least one attachment.
    WithAttachments,
}

/// Port for filtered, paginated reads of locally stored messages.
pub trait MessageQuery: Send + Sync {
    /// Lists a page of `folder_id` matching `filter`, newest first.
    fn list_folder_messages(
        &self,
        folder_id: FolderId,
        filter: MessageFilter,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>>;

    /// Counts the messages of `folder_id` matching `filter`.
    fn count_folder_messages(
        &self,
        folder_id: FolderId,
        filter: MessageFilter,
    ) -> CoreFuture<'_, u32>;
}

/// Port providing current UTC timestamps for deterministic time-dependent logic.
pub trait Clock: Send + Sync {
    /// Returns the current Unix UTC timestamp.
    fn now(&self) -> Timestamp;
}

/// Port for reading and storing sensitive credentials in the OS keyring or vault.
pub trait SecretStore: Send + Sync {
    /// Reads a zeroizing secret associated with `account_id` and `kind`.
    fn get_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
    ) -> CoreFuture<'a, Option<SecretString>>;

    /// Stores or updates a secret associated with `account_id` and `kind`.
    fn set_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
        value: &'a SecretString,
    ) -> CoreFuture<'a, ()>;

    /// Removes a secret associated with `account_id` and `kind`.
    fn delete_secret<'a>(&'a self, account_id: AccountId, kind: &'a str) -> CoreFuture<'a, ()>;
}

/// Coordinates incremental synchronization for an account using injected ports.
pub struct SyncService {
    store: Arc<dyn MailStore>,
    provider: Arc<dyn ProviderAdapter>,
}

impl SyncService {
    /// Creates a new synchronization service from abstract store and provider ports.
    #[must_use]
    pub fn new(store: Arc<dyn MailStore>, provider: Arc<dyn ProviderAdapter>) -> Self {
        Self { store, provider }
    }

    /// Runs a single incremental synchronization cycle for `account_id`.
    ///
    /// # Errors
    /// Returns [`CoreError`] if cursor loading, remote sync, or atomic persistence fails.
    pub async fn sync_account(&self, account_id: AccountId) -> Result<SyncDelta, CoreError> {
        let cursor = self.store.load_cursor(account_id).await?;
        let delta = self
            .provider
            .sync_incremental(account_id, cursor.as_ref())
            .await?;
        self.store.apply_sync_delta(&delta).await?;
        Ok(delta)
    }
}

/// Bounded exponential backoff policy used by [`OutboxService`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Initial retry delay in milliseconds before exponential growth.
    pub base_delay_ms: u64,
    /// Upper bound for any single retry delay in milliseconds.
    pub max_delay_ms: u64,
    /// Optional maximum number of failed attempts before permanent failure.
    pub max_attempts: Option<u32>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            base_delay_ms: 5_000,
            max_delay_ms: 3_600_000,
            max_attempts: None,
        }
    }
}

impl RetryPolicy {
    /// Computes the next bounded retry delay in milliseconds for `attempts` failures.
    #[must_use]
    pub fn compute_delay_ms(&self, attempts: u32, retry_after_ms: Option<u64>) -> i64 {
        let factor = 1_u64.checked_shl(attempts.min(62)).unwrap_or(u64::MAX);
        let mut delay = self
            .base_delay_ms
            .saturating_mul(factor)
            .min(self.max_delay_ms);
        if let Some(hint) = retry_after_ms {
            delay = delay.max(hint).min(self.max_delay_ms);
        }
        i64::try_from(delay).unwrap_or(i64::MAX)
    }
}

/// Result produced by a single [`OutboxService::process_next`] execution step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxOutcome {
    /// No pending action was due at the current clock timestamp.
    Idle,
    /// Action executed remotely and was marked completed.
    Completed(PendingActionId),
    /// Action hit a transient error and was rescheduled with backoff.
    Rescheduled {
        /// Identifier of the rescheduled action.
        id: PendingActionId,
        /// Scheduled earliest retry timestamp.
        next_attempt_at: Timestamp,
    },
    /// Action hit an authentication error and was paused for re-authentication.
    PausedForAuth(PendingActionId),
    /// Action hit a permanent error and was marked failed without blocking the queue.
    FailedPermanently {
        /// Identifier of the failed action.
        id: PendingActionId,
        /// Human-readable error reason recorded in the outbox.
        reason: String,
    },
}

/// Executes queued offline sends and mutations with bounded retry, auth pause, and failure handling.
pub struct OutboxService {
    outbox: Arc<dyn OutboxStore>,
    provider: Arc<dyn ProviderAdapter>,
    clock: Arc<dyn Clock>,
    policy: RetryPolicy,
}

impl OutboxService {
    /// Creates an outbox processor with injected ports and retry policy.
    #[must_use]
    pub fn new(
        outbox: Arc<dyn OutboxStore>,
        provider: Arc<dyn ProviderAdapter>,
        clock: Arc<dyn Clock>,
        policy: RetryPolicy,
    ) -> Self {
        Self {
            outbox,
            provider,
            clock,
            policy,
        }
    }

    /// Picks the next due action from the outbox and executes it against the provider.
    ///
    /// - On success: marks the action done.
    /// - On transient errors (`Transport`, `RateLimited`): reschedules with bounded
    ///   exponential backoff unless `policy.max_attempts` was reached.
    /// - On `AuthenticationFailed`: pauses the action until re-authentication.
    /// - On permanent errors (`Protocol`, `NotFound`) or mismatched kind/payload:
    ///   marks the action permanently failed so later actions are not blocked.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Domain`] if reading or updating
    /// the outbox store fails. Provider errors are handled by updating action status.
    pub async fn process_next(&self) -> Result<OutboxOutcome, CoreError> {
        let now = self.clock.now();
        let Some(action) = self.outbox.next_due(now).await? else {
            return Ok(OutboxOutcome::Idle);
        };

        let result = match (action.kind, &action.payload) {
            (PendingActionKind::Send, PendingActionPayload::SendMime(raw_mime)) => {
                self.provider
                    .send_message(action.account_id, raw_mime)
                    .await
            }
            (PendingActionKind::Mutation, PendingActionPayload::Mutation(mutation)) => {
                self.provider
                    .apply_mutation(action.account_id, *mutation)
                    .await
            }
            _ => {
                let reason = "mismatched pending action kind and payload".to_string();
                self.outbox.mark_failed(action.id, &reason).await?;
                return Ok(OutboxOutcome::FailedPermanently {
                    id: action.id,
                    reason,
                });
            }
        };

        match result {
            Ok(()) => {
                self.outbox.mark_done(action.id).await?;
                Ok(OutboxOutcome::Completed(action.id))
            }
            Err(ProviderError::AuthenticationFailed(_)) => {
                self.outbox.mark_paused_auth(action.id).await?;
                Ok(OutboxOutcome::PausedForAuth(action.id))
            }
            Err(ref err @ (ProviderError::Transport(_) | ProviderError::RateLimited { .. })) => {
                let next_attempts = action.attempts.saturating_add(1);
                if self
                    .policy
                    .max_attempts
                    .is_some_and(|max| next_attempts >= max)
                {
                    let reason = err.to_string();
                    self.outbox.mark_failed(action.id, &reason).await?;
                    return Ok(OutboxOutcome::FailedPermanently {
                        id: action.id,
                        reason,
                    });
                }

                let hint = match err {
                    ProviderError::RateLimited { retry_after_ms } => *retry_after_ms,
                    _ => None,
                };
                let delay_ms = self.policy.compute_delay_ms(action.attempts, hint);
                let next_attempt_at = now.checked_add_millis(delay_ms)?;
                self.outbox.reschedule(action.id, next_attempt_at).await?;
                Ok(OutboxOutcome::Rescheduled {
                    id: action.id,
                    next_attempt_at,
                })
            }
            Err(err @ (ProviderError::Protocol(_) | ProviderError::NotFound(_))) => {
                let reason = err.to_string();
                self.outbox.mark_failed(action.id, &reason).await?;
                Ok(OutboxOutcome::FailedPermanently {
                    id: action.id,
                    reason,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, Ordering};

    use kaap_domain::{FolderRole, MailAddress, MessageFlags, ProviderKind};
    use kaap_provider::{
        FlagChange, ImapMessageId, ProviderCapabilities, ProviderFuture, SyncedMessage,
    };

    use super::*;

    struct FakeClock {
        millis: AtomicI64,
    }

    impl FakeClock {
        fn new(millis: i64) -> Self {
            Self {
                millis: AtomicI64::new(millis),
            }
        }

        fn set(&self, millis: i64) {
            self.millis.store(millis, Ordering::SeqCst);
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Timestamp {
            let value = self.millis.load(Ordering::SeqCst).max(0);
            Timestamp::from_unix_millis(value).unwrap_or_else(|_| {
                Timestamp::from_unix_millis(0).unwrap_or_else(|_| unreachable!())
            })
        }
    }

    type RemoteIndexKey = (AccountId, &'static str, String, String);

    #[derive(Default)]
    struct InMemoryMailStore {
        accounts: Mutex<HashMap<AccountId, Account>>,
        imap_endpoints: Mutex<HashMap<AccountId, ImapEndpoint>>,
        folders: Mutex<HashMap<AccountId, Vec<Folder>>>,
        messages: Mutex<HashMap<MessageId, MessageSummary>>,
        remote_ids: Mutex<HashMap<MessageId, RemoteMessageId>>,
        remote_index: Mutex<HashMap<RemoteIndexKey, MessageId>>,
        raw_messages: Mutex<HashMap<MessageId, Vec<u8>>>,
        cursors: Mutex<HashMap<AccountId, SyncCursor>>,
        applied_deltas: Mutex<Vec<SyncDelta>>,
    }

    impl MailStore for InMemoryMailStore {
        fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>> {
            Box::pin(async move {
                let cursors = self
                    .cursors
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(cursors.get(&account_id).cloned())
            })
        }

        fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                {
                    let mut cursors = self
                        .cursors
                        .lock()
                        .map_err(|err| CoreError::Storage(err.to_string()))?;
                    cursors.insert(delta.next_cursor.account_id, delta.next_cursor.clone());
                }
                {
                    let mut folders = self
                        .folders
                        .lock()
                        .map_err(|err| CoreError::Storage(err.to_string()))?;
                    let entry = folders.entry(delta.next_cursor.account_id).or_default();
                    for updated in &delta.updated_folders {
                        if let Some(existing) = entry.iter_mut().find(|f| f.id() == updated.id()) {
                            *existing = updated.clone();
                        } else {
                            entry.push(updated.clone());
                        }
                    }
                }
                {
                    let mut messages = self
                        .messages
                        .lock()
                        .map_err(|err| CoreError::Storage(err.to_string()))?;
                    let mut remote_ids = self
                        .remote_ids
                        .lock()
                        .map_err(|err| CoreError::Storage(err.to_string()))?;
                    let mut remote_index = self
                        .remote_index
                        .lock()
                        .map_err(|err| CoreError::Storage(err.to_string()))?;

                    for reset_folder in &delta.resynced_folders {
                        let to_remove: Vec<MessageId> = messages
                            .values()
                            .filter(|m| m.folder_id == *reset_folder)
                            .map(|m| m.id)
                            .collect();
                        for id in to_remove {
                            messages.remove(&id);
                            if let Some(remote) = remote_ids.remove(&id) {
                                let (prov, scope, key) = remote.storage_tuple();
                                remote_index.remove(&(
                                    delta.next_cursor.account_id,
                                    prov,
                                    scope,
                                    key,
                                ));
                            }
                        }
                    }

                    for synced in &delta.updated_messages {
                        let (prov, scope, key) = synced.remote_id.storage_tuple();
                        let index_key = (synced.summary.account_id, prov, scope, key);
                        let effective_id =
                            *remote_index.entry(index_key).or_insert(synced.summary.id);
                        let mut summary = synced.summary.clone();
                        summary.id = effective_id;
                        messages.insert(effective_id, summary);
                        remote_ids.insert(effective_id, synced.remote_id.clone());
                    }

                    for deleted_id in &delta.deleted_messages {
                        messages.remove(deleted_id);
                        if let Some(remote) = remote_ids.remove(deleted_id) {
                            let (prov, scope, key) = remote.storage_tuple();
                            remote_index.remove(&(delta.next_cursor.account_id, prov, scope, key));
                        }
                    }
                    for change in &delta.flag_changes {
                        if let Some(msg) = messages.get_mut(&change.message_id) {
                            msg.flags = change.flags;
                        }
                    }
                }
                self.applied_deltas
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .push(delta.clone());
                Ok(())
            })
        }

        fn list_accounts(&self) -> CoreFuture<'_, Vec<Account>> {
            Box::pin(async move {
                let accounts = self
                    .accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(accounts.values().cloned().collect())
            })
        }

        fn get_account(&self, account_id: AccountId) -> CoreFuture<'_, Option<Account>> {
            Box::pin(async move {
                let accounts = self
                    .accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(accounts.get(&account_id).cloned())
            })
        }

        fn upsert_account<'a>(&'a self, account: &'a Account) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .insert(account.id(), account.clone());
                Ok(())
            })
        }

        fn delete_account(&self, account_id: AccountId) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                self.accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .remove(&account_id);
                Ok(())
            })
        }

        fn list_folders(&self, account_id: AccountId) -> CoreFuture<'_, Vec<Folder>> {
            Box::pin(async move {
                let folders = self
                    .folders
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(folders.get(&account_id).cloned().unwrap_or_default())
            })
        }

        fn upsert_folders<'a>(
            &'a self,
            account_id: AccountId,
            folders: &'a [Folder],
        ) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.folders
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .insert(account_id, folders.to_vec());
                Ok(())
            })
        }

        fn upsert_imap_endpoint<'a>(&'a self, endpoint: &'a ImapEndpoint) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.imap_endpoints
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .insert(endpoint.account_id, endpoint.clone());
                Ok(())
            })
        }

        fn get_imap_endpoint(&self, account_id: AccountId) -> CoreFuture<'_, Option<ImapEndpoint>> {
            Box::pin(async move {
                let endpoints = self
                    .imap_endpoints
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(endpoints.get(&account_id).cloned())
            })
        }

        fn list_messages(
            &self,
            folder_id: FolderId,
            limit: u32,
            offset: u32,
        ) -> CoreFuture<'_, Vec<MessageSummary>> {
            Box::pin(async move {
                let messages = self
                    .messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let mut filtered: Vec<MessageSummary> = messages
                    .values()
                    .filter(|msg| msg.folder_id == folder_id)
                    .cloned()
                    .collect();
                filtered.sort_by_key(|msg| std::cmp::Reverse(msg.received_at));
                Ok(filtered
                    .into_iter()
                    .skip(offset as usize)
                    .take(limit as usize)
                    .collect())
            })
        }

        fn list_account_messages(
            &self,
            account_id: AccountId,
            limit: u32,
            offset: u32,
        ) -> CoreFuture<'_, Vec<MessageSummary>> {
            Box::pin(async move {
                let messages = self
                    .messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let mut filtered: Vec<MessageSummary> = messages
                    .values()
                    .filter(|msg| msg.account_id == account_id)
                    .cloned()
                    .collect();
                filtered.sort_by_key(|msg| std::cmp::Reverse(msg.received_at));
                Ok(filtered
                    .into_iter()
                    .skip(offset as usize)
                    .take(limit as usize)
                    .collect())
            })
        }

        fn get_message_summary(
            &self,
            message_id: MessageId,
        ) -> CoreFuture<'_, Option<MessageSummary>> {
            Box::pin(async move {
                let messages = self
                    .messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(messages.get(&message_id).cloned())
            })
        }

        fn get_remote_id(&self, message_id: MessageId) -> CoreFuture<'_, Option<RemoteMessageId>> {
            Box::pin(async move {
                let remote_ids = self
                    .remote_ids
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(remote_ids.get(&message_id).cloned())
            })
        }

        fn upsert_message_summary<'a>(&'a self, summary: &'a MessageSummary) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .insert(summary.id, summary.clone());
                Ok(())
            })
        }

        fn store_raw_message<'a>(
            &'a self,
            message_id: MessageId,
            raw_mime: &'a [u8],
        ) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.raw_messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .insert(message_id, raw_mime.to_vec());
                Ok(())
            })
        }

        fn load_raw_message(&self, message_id: MessageId) -> CoreFuture<'_, Option<Vec<u8>>> {
            Box::pin(async move {
                let raw = self
                    .raw_messages
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                Ok(raw.get(&message_id).cloned())
            })
        }
    }

    #[derive(Default)]
    struct InMemoryOutboxStore {
        actions: Mutex<Vec<PendingAction>>,
    }

    impl InMemoryOutboxStore {
        fn get(&self, id: PendingActionId) -> Result<Option<PendingAction>, CoreError> {
            let actions = self
                .actions
                .lock()
                .map_err(|err| CoreError::Storage(err.to_string()))?;
            Ok(actions.iter().find(|a| a.id == id).cloned())
        }
    }

    impl OutboxStore for InMemoryOutboxStore {
        fn enqueue(&self, action: PendingAction) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                self.actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .push(action);
                Ok(())
            })
        }

        fn next_due(&self, now: Timestamp) -> CoreFuture<'_, Option<PendingAction>> {
            Box::pin(async move {
                let actions = self
                    .actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                let next = actions
                    .iter()
                    .filter(|a| {
                        a.status == PendingActionStatus::Pending && a.next_attempt_at <= now
                    })
                    .min_by_key(|a| (a.next_attempt_at, a.id))
                    .cloned();
                Ok(next)
            })
        }

        fn mark_done(&self, id: PendingActionId) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                let mut actions = self
                    .actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                if let Some(action) = actions.iter_mut().find(|a| a.id == id) {
                    action.status = PendingActionStatus::Completed;
                }
                Ok(())
            })
        }

        fn mark_failed<'a>(&'a self, id: PendingActionId, reason: &'a str) -> CoreFuture<'a, ()> {
            let reason = reason.to_string();
            Box::pin(async move {
                let mut actions = self
                    .actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                if let Some(action) = actions.iter_mut().find(|a| a.id == id) {
                    action.status = PendingActionStatus::Failed(reason);
                }
                Ok(())
            })
        }

        fn mark_paused_auth(&self, id: PendingActionId) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                let mut actions = self
                    .actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                if let Some(action) = actions.iter_mut().find(|a| a.id == id) {
                    action.status = PendingActionStatus::PausedAuth;
                }
                Ok(())
            })
        }

        fn reschedule(
            &self,
            id: PendingActionId,
            next_attempt_at: Timestamp,
        ) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                let mut actions = self
                    .actions
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?;
                if let Some(action) = actions.iter_mut().find(|a| a.id == id) {
                    action.attempts = action.attempts.saturating_add(1);
                    action.next_attempt_at = next_attempt_at;
                    action.status = PendingActionStatus::Pending;
                }
                Ok(())
            })
        }
    }

    #[derive(Default)]
    struct MockProvider {
        syncs: Mutex<VecDeque<Result<SyncDelta, ProviderError>>>,
        sends: Mutex<VecDeque<Result<(), ProviderError>>>,
        mutations: Mutex<VecDeque<Result<(), ProviderError>>>,
    }

    impl MockProvider {
        fn push_sync(&self, result: Result<SyncDelta, ProviderError>) {
            if let Ok(mut queue) = self.syncs.lock() {
                queue.push_back(result);
            }
        }

        fn push_send(&self, result: Result<(), ProviderError>) {
            if let Ok(mut queue) = self.sends.lock() {
                queue.push_back(result);
            }
        }

        fn push_mutation(&self, result: Result<(), ProviderError>) {
            if let Ok(mut queue) = self.mutations.lock() {
                queue.push_back(result);
            }
        }
    }

    impl ProviderAdapter for MockProvider {
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                supports_push: true,
                supports_labels: false,
            }
        }

        fn verify_auth(&self, _account_id: AccountId) -> ProviderFuture<'_, ()> {
            Box::pin(async { Ok(()) })
        }

        fn list_folders(&self, _account_id: AccountId) -> ProviderFuture<'_, Vec<Folder>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn sync_incremental<'a>(
            &'a self,
            _account_id: AccountId,
            _cursor: Option<&'a SyncCursor>,
        ) -> ProviderFuture<'a, SyncDelta> {
            Box::pin(async move {
                let next = self
                    .syncs
                    .lock()
                    .map_err(|err| ProviderError::Protocol(err.to_string()))?
                    .pop_front();
                next.unwrap_or_else(|| Err(ProviderError::Protocol("no scripted sync".to_string())))
            })
        }

        fn fetch_message_raw(
            &self,
            _account_id: AccountId,
            _message_id: MessageId,
        ) -> ProviderFuture<'_, Vec<u8>> {
            Box::pin(async { Err(ProviderError::NotFound("not scripted".to_string())) })
        }

        fn send_message<'a>(
            &'a self,
            _account_id: AccountId,
            _raw_mime: &'a [u8],
        ) -> ProviderFuture<'a, ()> {
            Box::pin(async move {
                let next = self
                    .sends
                    .lock()
                    .map_err(|err| ProviderError::Protocol(err.to_string()))?
                    .pop_front();
                next.unwrap_or(Ok(()))
            })
        }

        fn apply_mutation(
            &self,
            _account_id: AccountId,
            _mutation: MailMutation,
        ) -> ProviderFuture<'_, ()> {
            Box::pin(async move {
                let next = self
                    .mutations
                    .lock()
                    .map_err(|err| ProviderError::Protocol(err.to_string()))?
                    .pop_front();
                next.unwrap_or(Ok(()))
            })
        }
    }

    #[tokio::test]
    async fn sync_service_persists_delta_folders_flags_and_cursor()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(InMemoryMailStore::default());
        let provider = Arc::new(MockProvider::default());
        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let msg_id = MessageId::new();

        let account = Account::new(
            account_id,
            "Primary",
            MailAddress::parse("user@example.org", None)?,
            ProviderKind::Imap,
        )?;
        store.upsert_account(&account).await?;

        let folder = Folder::new(folder_id, account_id, "Inbox", FolderRole::Inbox, 1, 2)?;
        let summary = MessageSummary {
            id: msg_id,
            account_id,
            folder_id,
            thread_id: None,
            from: MailAddress::parse("sender@example.org", None)?,
            to: vec![MailAddress::parse("user@example.org", None)?],
            cc: Vec::new(),
            subject: "Status".to_string(),
            preview: "Snippet".to_string(),
            received_at: Timestamp::from_unix_millis(1_700_000_000_000)?,
            flags: MessageFlags::default(),
            has_attachments: false,
        };

        let synced_msg = SyncedMessage {
            remote_id: RemoteMessageId::Imap(ImapMessageId {
                mailbox: "INBOX".to_string(),
                uid_validity: 1,
                uid: 42,
            }),
            summary: summary.clone(),
        };

        let delta = SyncDelta {
            next_cursor: SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: "imap:v1:1:42".to_string(),
            },
            resynced_folders: Vec::new(),
            updated_messages: vec![synced_msg],
            deleted_messages: Vec::new(),
            flag_changes: vec![FlagChange {
                message_id: msg_id,
                flags: MessageFlags {
                    seen: true,
                    ..MessageFlags::default()
                },
            }],
            updated_folders: vec![folder],
        };
        provider.push_sync(Ok(delta.clone()));

        let service = SyncService::new(store.clone(), provider);
        let applied = service.sync_account(account_id).await?;
        assert_eq!(applied, delta);

        let loaded_cursor = store.load_cursor(account_id).await?;
        assert_eq!(
            loaded_cursor.as_ref().map(|c| c.token.as_str()),
            Some("imap:v1:1:42")
        );
        assert_eq!(store.list_folders(account_id).await?.len(), 1);
        assert!(store.get_remote_id(msg_id).await?.is_some());
        assert_eq!(
            store.list_account_messages(account_id, 10, 0).await?.len(),
            1
        );
        let updated_summary = store
            .get_message_summary(msg_id)
            .await?
            .ok_or_else(|| CoreError::Storage("missing summary".to_string()))?;
        assert!(updated_summary.flags.seen);
        Ok(())
    }

    #[tokio::test]
    async fn sync_service_propagates_errors_without_advancing_cursor()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = Arc::new(InMemoryMailStore::default());
        let provider = Arc::new(MockProvider::default());
        let account_id = AccountId::new();
        provider.push_sync(Err(ProviderError::AuthenticationFailed(account_id)));

        let service = SyncService::new(store.clone(), provider);
        let res = service.sync_account(account_id).await;
        assert!(matches!(
            res,
            Err(CoreError::Provider(ProviderError::AuthenticationFailed(id))) if id == account_id
        ));
        assert!(store.load_cursor(account_id).await?.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn outbox_service_completes_due_send_and_mutation_actions()
    -> Result<(), Box<dyn std::error::Error>> {
        let outbox = Arc::new(InMemoryOutboxStore::default());
        let provider = Arc::new(MockProvider::default());
        let clock = Arc::new(FakeClock::new(1_000));
        let account_id = AccountId::new();

        let send_action = PendingAction::new_send(
            account_id,
            b"Subject: Test\r\n\r\nBody".to_vec(),
            Timestamp::from_unix_millis(1_000)?,
        );
        let mutation_action = PendingAction::new_mutation(
            account_id,
            MailMutation::MarkSeen(MessageId::new()),
            Timestamp::from_unix_millis(1_000)?,
        );
        let send_id = send_action.id;
        let mut_id = mutation_action.id;

        outbox.enqueue(send_action).await?;
        outbox.enqueue(mutation_action).await?;
        provider.push_send(Ok(()));
        provider.push_mutation(Ok(()));

        let service = OutboxService::new(outbox.clone(), provider, clock, RetryPolicy::default());
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Completed(send_id)
        );
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Completed(mut_id)
        );
        assert_eq!(service.process_next().await?, OutboxOutcome::Idle);
        assert_eq!(
            outbox.get(send_id)?.map(|a| a.status),
            Some(PendingActionStatus::Completed)
        );
        assert_eq!(
            outbox.get(mut_id)?.map(|a| a.status),
            Some(PendingActionStatus::Completed)
        );
        Ok(())
    }

    #[tokio::test]
    async fn outbox_service_reschedules_with_bounded_exponential_backoff()
    -> Result<(), Box<dyn std::error::Error>> {
        let outbox = Arc::new(InMemoryOutboxStore::default());
        let provider = Arc::new(MockProvider::default());
        let clock = Arc::new(FakeClock::new(10_000));
        let policy = RetryPolicy {
            base_delay_ms: 1_000,
            max_delay_ms: 3_000,
            max_attempts: None,
        };

        let action = PendingAction::new_mutation(
            AccountId::new(),
            MailMutation::Flag(MessageId::new()),
            Timestamp::from_unix_millis(10_000)?,
        );
        let action_id = action.id;
        outbox.enqueue(action).await?;

        provider.push_mutation(Err(ProviderError::Transport("timeout".to_string())));
        provider.push_mutation(Err(ProviderError::Transport("timeout".to_string())));
        provider.push_mutation(Err(ProviderError::RateLimited {
            retry_after_ms: Some(10_000),
        }));
        provider.push_mutation(Ok(()));

        let service = OutboxService::new(outbox.clone(), provider, clock.clone(), policy);

        // Attempt 0 fails -> delay = min(1000 * 2^0, 3000) = 1000 -> due at 11_000.
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Rescheduled {
                id: action_id,
                next_attempt_at: Timestamp::from_unix_millis(11_000)?,
            }
        );
        assert_eq!(service.process_next().await?, OutboxOutcome::Idle);

        // Advance to 11_000 -> Attempt 1 fails -> delay = min(1000 * 2^1, 3000) = 2000 -> due at 13_000.
        clock.set(11_000);
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Rescheduled {
                id: action_id,
                next_attempt_at: Timestamp::from_unix_millis(13_000)?,
            }
        );

        // Advance to 13_000 -> RateLimited with 10_000 hint is bounded to max_delay_ms = 3_000 -> due at 16_000.
        clock.set(13_000);
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Rescheduled {
                id: action_id,
                next_attempt_at: Timestamp::from_unix_millis(16_000)?,
            }
        );

        // Advance to 16_000 -> Succeeds.
        clock.set(16_000);
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Completed(action_id)
        );
        let stored = outbox
            .get(action_id)?
            .ok_or_else(|| CoreError::Storage("missing action".to_string()))?;
        assert_eq!(stored.attempts, 3);
        assert_eq!(stored.status, PendingActionStatus::Completed);
        Ok(())
    }

    #[tokio::test]
    async fn outbox_service_pauses_on_authentication_failed()
    -> Result<(), Box<dyn std::error::Error>> {
        let outbox = Arc::new(InMemoryOutboxStore::default());
        let provider = Arc::new(MockProvider::default());
        let clock = Arc::new(FakeClock::new(1_000));
        let account_id = AccountId::new();

        let action = PendingAction::new_send(
            account_id,
            b"Subject: Hi\r\n\r\nText".to_vec(),
            Timestamp::from_unix_millis(1_000)?,
        );
        let action_id = action.id;
        outbox.enqueue(action).await?;
        provider.push_send(Err(ProviderError::AuthenticationFailed(account_id)));

        let service = OutboxService::new(outbox.clone(), provider, clock, RetryPolicy::default());
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::PausedForAuth(action_id)
        );
        assert_eq!(
            outbox.get(action_id)?.map(|a| a.status),
            Some(PendingActionStatus::PausedAuth)
        );
        assert_eq!(service.process_next().await?, OutboxOutcome::Idle);
        Ok(())
    }

    #[tokio::test]
    async fn outbox_service_marks_permanent_errors_failed_without_blocking_queue()
    -> Result<(), Box<dyn std::error::Error>> {
        let outbox = Arc::new(InMemoryOutboxStore::default());
        let provider = Arc::new(MockProvider::default());
        let clock = Arc::new(FakeClock::new(1_000));
        let account_id = AccountId::new();

        let bad_action = PendingAction::new_mutation(
            account_id,
            MailMutation::Delete(MessageId::new()),
            Timestamp::from_unix_millis(1_000)?,
        );
        let next_action = PendingAction::new_mutation(
            account_id,
            MailMutation::MarkSeen(MessageId::new()),
            Timestamp::from_unix_millis(1_000)?,
        );
        let bad_id = bad_action.id;
        let next_id = next_action.id;

        outbox.enqueue(bad_action).await?;
        outbox.enqueue(next_action).await?;

        provider.push_mutation(Err(ProviderError::NotFound(
            "message deleted remotely".to_string(),
        )));
        provider.push_mutation(Ok(()));

        let service = OutboxService::new(outbox.clone(), provider, clock, RetryPolicy::default());

        let first = service.process_next().await?;
        assert!(matches!(
            first,
            OutboxOutcome::FailedPermanently { id, .. } if id == bad_id
        ));
        assert!(matches!(
            outbox.get(bad_id)?.map(|a| a.status),
            Some(PendingActionStatus::Failed(_))
        ));
        // Second action in queue runs cleanly without being blocked.
        assert_eq!(
            service.process_next().await?,
            OutboxOutcome::Completed(next_id)
        );
        Ok(())
    }

    #[derive(Default)]
    struct InMemorySecretStore {
        entries: Mutex<HashMap<(AccountId, String), String>>,
    }

    impl SecretStore for InMemorySecretStore {
        fn get_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
        ) -> CoreFuture<'a, Option<SecretString>> {
            Box::pin(async move {
                let entries = self
                    .entries
                    .lock()
                    .map_err(|err| CoreError::SecretStore(err.to_string()))?;
                Ok(entries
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

    fn test_secret() -> SecretString {
        SecretString::from(AccountId::new().to_string())
    }

    #[tokio::test]
    async fn secret_store_returns_redacted_zeroizing_secret_string()
    -> Result<(), Box<dyn std::error::Error>> {
        let store = InMemorySecretStore::default();
        let account_id = AccountId::new();
        let secret_input = test_secret();

        store
            .set_secret(account_id, "sqlcipher_key", &secret_input)
            .await?;

        let retrieved = store
            .get_secret(account_id, "sqlcipher_key")
            .await?
            .ok_or_else(|| CoreError::SecretStore("missing secret".to_string()))?;

        let debug_repr = format!("{retrieved:?}");
        assert!(!debug_repr.contains(secret_input.expose_secret()));
        assert_eq!(retrieved.expose_secret(), secret_input.expose_secret());

        store.delete_secret(account_id, "sqlcipher_key").await?;
        assert!(
            store
                .get_secret(account_id, "sqlcipher_key")
                .await?
                .is_none()
        );
        Ok(())
    }
}

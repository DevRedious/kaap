//! Application use cases and hexagonal ports for KAAP.
//!
//! Role:
//! Orchestrates domain workflows (synchronization, offline outbox, search,
//! secret lookup) through abstract traits (`MailStore`, `SecretStore`) and
//! `kaap_provider::ProviderAdapter`.
//!
//! Allowed dependencies:
//! `kaap-domain`, `kaap-provider`, `thiserror`, and `tokio` (async coordination).
//!
//! Forbidden imports:
//! Must never import concrete adapters (`kaap-store`, `kaap-secrets`, `kaap-render`,
//! `kaap-ui`), database engines (`rusqlite`), keyring crates (`keyring`),
//! HTTP clients, or UI frameworks (`dioxus`, `blitz-*`).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use kaap_domain::AccountId;
use kaap_provider::{ProviderAdapter, ProviderError, SyncCursor, SyncDelta};
use thiserror::Error;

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

    /// Remote mail provider error.
    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),
}

/// Port for transactional local persistence (`SQLite` + `FTS5` + `SQLCipher`).
pub trait MailStore: Send + Sync {
    /// Loads the latest synchronization cursor for an account, if present.
    fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>>;

    /// Persists an incremental synchronization delta and its updated cursor atomically.
    fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()>;
}

/// Port for reading and storing sensitive credentials in the OS keyring or vault.
pub trait SecretStore: Send + Sync {
    /// Reads a secret associated with `account_id` and `kind`.
    fn get_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
    ) -> CoreFuture<'a, Option<String>>;

    /// Stores or updates a secret associated with `account_id` and `kind`.
    fn set_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
        value: &'a str,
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

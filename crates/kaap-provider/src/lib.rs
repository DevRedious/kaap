//! Common mail provider traits and synchronization primitives for KAAP.
//!
//! Role:
//! Defines the provider-independent synchronization model (`SyncCursor`,
//! `SyncDelta`, `ProviderCapabilities`, `ProviderAdapter`, `ProviderError`)
//! implemented by protocol adapters (IMAP/SMTP, Gmail API, Microsoft Graph).
//!
//! Allowed dependencies:
//! `kaap-domain` and `thiserror`.
//!
//! Forbidden imports:
//! Must never import concrete protocol crates (`imap`, `reqwest`), storage
//! (`rusqlite`), secret stores (`keyring`), or UI crates (`dioxus`, `blitz-*`).

use std::future::Future;
use std::pin::Pin;

use kaap_domain::{AccountId, FolderId, MessageId};
use thiserror::Error;

/// Boxed asynchronous future used by object-safe provider ports.
pub type ProviderFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Errors returned by mail provider adapters.
#[derive(Debug, Error)]
pub enum ProviderError {
    /// Authentication failed or credentials expired.
    #[error("authentication failed for account {0}")]
    AuthenticationFailed(AccountId),

    /// Network or transport failure while reaching the provider.
    #[error("transport error: {0}")]
    Transport(String),

    /// Remote protocol or payload parsing failure.
    #[error("protocol error: {0}")]
    Protocol(String),
}

/// Capabilities declared by a mail provider adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    /// Whether the provider supports server-push notifications (e.g., IMAP IDLE).
    pub supports_push: bool,
    /// Whether the provider exposes native labels/tags instead of strict folders.
    pub supports_labels: bool,
}

/// Opaque incremental synchronization cursor persisted per account/folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncCursor {
    /// Account associated with this cursor.
    pub account_id: AccountId,
    /// Optional folder scope when synchronization is folder-based.
    pub folder_id: Option<FolderId>,
    /// Provider-specific opaque cursor token (e.g., UID, `historyId`, `deltaLink`).
    pub token: String,
}

/// Incremental changes returned by a provider synchronization pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncDelta {
    /// Updated cursor to persist atomically with the changes.
    pub next_cursor: SyncCursor,
    /// Identifiers of newly fetched or updated messages.
    pub updated_messages: Vec<MessageId>,
    /// Identifiers of messages removed on the server.
    pub deleted_messages: Vec<MessageId>,
}

/// Common trait implemented by all remote mail provider adapters.
pub trait ProviderAdapter: Send + Sync {
    /// Returns the static capabilities of this provider adapter.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Fetches incremental changes starting from the given cursor, if any.
    fn sync_incremental<'a>(
        &'a self,
        account_id: AccountId,
        cursor: Option<&'a SyncCursor>,
    ) -> ProviderFuture<'a, SyncDelta>;
}

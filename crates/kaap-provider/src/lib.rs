//! Common mail provider traits and synchronization primitives for KAAP.
//!
//! Role:
//! Defines the provider-independent synchronization model (`SyncCursor`,
//! `SyncDelta`, `FlagChange`, `MailMutation`, `ProviderCapabilities`,
//! `ProviderAdapter`, `ProviderError`) implemented by protocol adapters
//! (`IMAP/SMTP`, Gmail API, Microsoft Graph).
//!
//! Allowed dependencies:
//! `kaap-domain` and `thiserror`.
//!
//! Forbidden imports:
//! Must never import concrete protocol crates (`imap`, `reqwest`), storage
//! (`rusqlite`), secret stores (`keyring`), or UI crates (`dioxus`, `blitz-*`).

use std::future::Future;
use std::pin::Pin;

use kaap_domain::{AccountId, Folder, FolderId, MessageFlags, MessageId};
use thiserror::Error;

/// Boxed asynchronous future used by object-safe provider ports.
pub type ProviderFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Errors returned by mail provider adapters.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProviderError {
    /// Authentication failed or credentials expired.
    #[error("authentication failed for account {0}")]
    AuthenticationFailed(AccountId),

    /// Provider throttled requests temporarily.
    #[error("rate limited by provider")]
    RateLimited {
        /// Optional server-suggested delay in milliseconds before retrying.
        retry_after_ms: Option<u64>,
    },

    /// Requested folder, message, or cursor no longer exists on the server.
    #[error("resource not found: {0}")]
    NotFound(String),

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

/// Flag update reported for an existing message during incremental sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagChange {
    /// Identifier of the message whose flags changed.
    pub message_id: MessageId,
    /// Updated flag state on the remote server.
    pub flags: MessageFlags,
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
    /// Flag updates observed for existing messages.
    pub flag_changes: Vec<FlagChange>,
    /// Folders created or updated on the provider.
    pub updated_folders: Vec<Folder>,
}

/// Outbound state mutation applied to a remote message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailMutation {
    /// Marks a message as read.
    MarkSeen(MessageId),
    /// Marks a message as unread.
    MarkUnseen(MessageId),
    /// Flags/stars a message.
    Flag(MessageId),
    /// Removes a flag/star from a message.
    Unflag(MessageId),
    /// Moves a message into a destination folder.
    Move {
        /// Identifier of the message to move.
        message_id: MessageId,
        /// Destination folder identifier.
        to: FolderId,
    },
    /// Deletes a message on the provider.
    Delete(MessageId),
}

impl MailMutation {
    /// Returns the target message identifier carried by this mutation.
    #[must_use]
    pub const fn message_id(&self) -> MessageId {
        match self {
            Self::MarkSeen(id)
            | Self::MarkUnseen(id)
            | Self::Flag(id)
            | Self::Unflag(id)
            | Self::Move { message_id: id, .. }
            | Self::Delete(id) => *id,
        }
    }
}

/// Common trait implemented by all remote mail provider adapters.
pub trait ProviderAdapter: Send + Sync {
    /// Returns the static capabilities of this provider adapter.
    fn capabilities(&self) -> ProviderCapabilities;

    /// Verifies that stored credentials grant valid access for `account_id`.
    fn verify_auth(&self, account_id: AccountId) -> ProviderFuture<'_, ()>;

    /// Lists all accessible folders or labels for `account_id`.
    fn list_folders(&self, account_id: AccountId) -> ProviderFuture<'_, Vec<Folder>>;

    /// Fetches incremental changes starting from the given cursor, if any.
    fn sync_incremental<'a>(
        &'a self,
        account_id: AccountId,
        cursor: Option<&'a SyncCursor>,
    ) -> ProviderFuture<'a, SyncDelta>;

    /// Fetches the raw RFC 5322 / MIME bytes for a single message.
    fn fetch_message_raw(
        &self,
        account_id: AccountId,
        message_id: MessageId,
    ) -> ProviderFuture<'_, Vec<u8>>;

    /// Submits a raw RFC 5322 / MIME message for outbound delivery.
    fn send_message<'a>(
        &'a self,
        account_id: AccountId,
        raw_mime: &'a [u8],
    ) -> ProviderFuture<'a, ()>;

    /// Applies a single message state mutation on the remote provider.
    fn apply_mutation(
        &self,
        account_id: AccountId,
        mutation: MailMutation,
    ) -> ProviderFuture<'_, ()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_mutation_exposes_message_id_across_all_variants() {
        let msg_id = MessageId::new();
        let folder_id = FolderId::new();
        let variants = [
            MailMutation::MarkSeen(msg_id),
            MailMutation::MarkUnseen(msg_id),
            MailMutation::Flag(msg_id),
            MailMutation::Unflag(msg_id),
            MailMutation::Move {
                message_id: msg_id,
                to: folder_id,
            },
            MailMutation::Delete(msg_id),
        ];

        for mutation in variants {
            assert_eq!(mutation.message_id(), msg_id);
        }
    }
}

//! Common mail provider traits and synchronization primitives for KAAP.
//!
//! Role:
//! Defines the provider-independent synchronization model (`SyncCursor`,
//! `SyncDelta`, `SyncedMessage`, `RemoteMessageId`, `ImapMessageId`,
//! `ImapCursor`, `ImapEndpoint`, `FlagChange`, `MailMutation`,
//! `ProviderCapabilities`, `ProviderAdapter`, `ProviderError`) implemented by
//! protocol adapters (`IMAP/SMTP`, Gmail API, Microsoft Graph).
//!
//! Allowed dependencies:
//! `kaap-domain` and `thiserror`.
//!
//! Forbidden imports:
//! Must never import concrete protocol crates (`imap`, `reqwest`), storage
//! (`rusqlite`), secret stores (`keyring`), or UI crates (`dioxus`, `blitz-*`).

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use kaap_domain::{AccountId, Folder, FolderId, MessageFlags, MessageId, MessageSummary};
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

/// TLS connection mode required when connecting to an IMAP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImapTlsMode {
    /// Implicit TLS from connection start (standard port 993).
    ImplicitTls,
    /// Explicit TLS upgrade via `STARTTLS` immediately after greeting (port 143).
    StartTls,
}

impl ImapTlsMode {
    /// Picks implicit TLS on port `993` and `STARTTLS` on other ports (e.g. `143`).
    #[must_use]
    pub const fn default_for_port(port: u16) -> Self {
        if port == 993 {
            Self::ImplicitTls
        } else {
            Self::StartTls
        }
    }

    /// Returns the canonical string representation used in local persistence.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ImplicitTls => "implicit_tls",
            Self::StartTls => "starttls",
        }
    }

    /// Parses a persisted TLS mode string.
    ///
    /// # Errors
    /// Returns [`ProviderError::Protocol`] if the value is unknown.
    pub fn parse(raw: &str) -> Result<Self, ProviderError> {
        match raw {
            "implicit_tls" => Ok(Self::ImplicitTls),
            "starttls" => Ok(Self::StartTls),
            other => Err(ProviderError::Protocol(format!(
                "unknown IMAP TLS mode: {other}"
            ))),
        }
    }
}

impl fmt::Display for ImapTlsMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Non-secret IMAP connection settings persisted per account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImapEndpoint {
    /// Configured account identifier.
    pub account_id: AccountId,
    /// Server DNS hostname (used for TCP connection and TLS SNI verification).
    pub host: String,
    /// Server TCP port (`993` for IMAPS, `143` for STARTTLS).
    pub port: u16,
    /// Mandatory encrypted transport negotiation mode.
    pub tls_mode: ImapTlsMode,
}

/// Protocol-level IMAP identity combining mailbox name, `UIDVALIDITY`, and `UID`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImapMessageId {
    /// Mailbox name on the server (e.g., `"INBOX"`).
    pub mailbox: String,
    /// Mailbox `UIDVALIDITY` epoch assigned by the server.
    pub uid_validity: u32,
    /// Unique message identifier within that `UIDVALIDITY` epoch.
    pub uid: u32,
}

/// Provider-scoped remote identity used for idempotent message correlation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RemoteMessageId {
    /// IMAP mailbox identity (`mailbox`, `UIDVALIDITY`, `UID`).
    Imap(ImapMessageId),
}

impl RemoteMessageId {
    /// Returns `(provider_slug, scope, unique_key)` for persistence uniqueness constraints.
    #[must_use]
    pub fn storage_tuple(&self) -> (&'static str, String, String) {
        match self {
            Self::Imap(imap) => (
                "imap",
                format!("{}:{}", imap.mailbox, imap.uid_validity),
                imap.uid.to_string(),
            ),
        }
    }
}

/// Structured cursor payload for incremental IMAP synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImapCursor {
    /// Server `UIDVALIDITY` epoch at the time `last_uid` was synced.
    pub uid_validity: u32,
    /// Highest message `UID` synced so far within `uid_validity` (`0` if mailbox empty).
    pub last_uid: u32,
}

impl ImapCursor {
    const PREFIX: &'static str = "imap:v1:";

    /// Encodes the cursor into an opaque token suitable for [`SyncCursor::token`].
    #[must_use]
    pub fn encode(self) -> String {
        format!("{}{}:{}", Self::PREFIX, self.uid_validity, self.last_uid)
    }

    /// Decodes a cursor token produced by [`Self::encode`].
    ///
    /// # Errors
    /// Returns [`ProviderError::Protocol`] if the token format is invalid or `uid_validity == 0`.
    pub fn decode(token: &str) -> Result<Self, ProviderError> {
        let Some(rest) = token.strip_prefix(Self::PREFIX) else {
            return Err(ProviderError::Protocol(format!(
                "invalid IMAP cursor prefix: {token}"
            )));
        };
        let Some((validity_str, uid_str)) = rest.split_once(':') else {
            return Err(ProviderError::Protocol(format!(
                "malformed IMAP cursor payload: {token}"
            )));
        };
        let uid_validity: u32 = validity_str
            .parse()
            .map_err(|err| ProviderError::Protocol(format!("invalid IMAP uid_validity: {err}")))?;
        if uid_validity == 0 {
            return Err(ProviderError::Protocol(
                "IMAP uid_validity must be non-zero".to_string(),
            ));
        }
        let last_uid: u32 = uid_str
            .parse()
            .map_err(|err| ProviderError::Protocol(format!("invalid IMAP last_uid: {err}")))?;
        Ok(Self {
            uid_validity,
            last_uid,
        })
    }

    /// Returns `true` when the server's `UIDVALIDITY` differs from the stored epoch,
    /// requiring a full folder resynchronization.
    #[must_use]
    pub const fn needs_full_resync(self, server_uid_validity: u32) -> bool {
        self.uid_validity != server_uid_validity
    }
}

/// Opaque incremental synchronization cursor persisted per account/folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncCursor {
    /// Account associated with this cursor.
    pub account_id: AccountId,
    /// Optional folder scope when synchronization is folder-based.
    pub folder_id: Option<FolderId>,
    /// Provider-specific opaque cursor token (e.g., encoded [`ImapCursor`], `historyId`, `deltaLink`).
    pub token: String,
}

/// Newly fetched or updated message summary paired with its remote identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedMessage {
    /// Remote provider identity for idempotent upsert.
    pub remote_id: RemoteMessageId,
    /// Normalized message summary stored locally.
    pub summary: MessageSummary,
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
    /// Folders whose prior cached messages must be cleared before applying `updated_messages`
    /// (for example after an IMAP `UIDVALIDITY` reset).
    pub resynced_folders: Vec<FolderId>,
    /// Newly fetched or updated messages with their remote identity and summary.
    pub updated_messages: Vec<SyncedMessage>,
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

    #[test]
    fn imap_cursor_roundtrips_and_detects_uidvalidity_change() -> Result<(), ProviderError> {
        let cursor = ImapCursor {
            uid_validity: 1_700_000_001,
            last_uid: 420,
        };
        let encoded = cursor.encode();
        let decoded = ImapCursor::decode(&encoded)?;
        assert_eq!(decoded, cursor);
        assert!(!decoded.needs_full_resync(1_700_000_001));
        assert!(decoded.needs_full_resync(1_700_000_002));
        Ok(())
    }

    #[test]
    fn imap_cursor_rejects_malformed_tokens() {
        for bad in [
            "",
            "uid:42",
            "imap:v1:0:10",
            "imap:v1:123",
            "imap:v1:abc:10",
            "imap:v1:123:xyz",
        ] {
            assert!(
                matches!(ImapCursor::decode(bad), Err(ProviderError::Protocol(_))),
                "expected Protocol error for '{bad}'"
            );
        }
    }

    #[test]
    fn imap_tls_mode_defaults_and_parses() -> Result<(), ProviderError> {
        assert_eq!(ImapTlsMode::default_for_port(993), ImapTlsMode::ImplicitTls);
        assert_eq!(ImapTlsMode::default_for_port(143), ImapTlsMode::StartTls);
        assert_eq!(
            ImapTlsMode::parse(ImapTlsMode::ImplicitTls.as_str())?,
            ImapTlsMode::ImplicitTls
        );
        assert_eq!(
            ImapTlsMode::parse(ImapTlsMode::StartTls.as_str())?,
            ImapTlsMode::StartTls
        );
        assert!(ImapTlsMode::parse("plaintext").is_err());
        Ok(())
    }
}

//! Provider adapter contracts and capability descriptions.
//!
//! Provider-specific API models belong in provider crates, not here.

use mail_domain::AccountId;

/// Known provider families. This list may grow as adapters are implemented.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderKind {
    /// Google Gmail API.
    Gmail,
    /// Microsoft Graph mail.
    MicrosoftGraph,
    /// Generic IMAP/SMTP provider.
    ImapSmtp,
    /// Inbound transactional webhook source.
    InboundWebhook,
}

/// Capabilities exposed by a provider adapter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProviderCapabilities {
    /// The provider can fetch incremental changes.
    pub incremental_sync: bool,
    /// The provider supports push/change notifications through a receiver.
    pub push_notifications: bool,
    /// The provider supports creating and sending messages.
    pub send: bool,
    /// The provider supports server-side draft operations.
    pub drafts: bool,
    /// The provider supports archive or move operations.
    pub archive_or_move: bool,
}

/// Opaque provider cursor. Its contents are adapter-owned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncCursor(pub String);

/// Minimal identity passed to a provider adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderAccount {
    /// KAAP-local account identifier.
    pub account_id: AccountId,
    /// Provider family.
    pub provider: ProviderKind,
}

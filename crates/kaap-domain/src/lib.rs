//! Pure domain model and business rules for KAAP.
//!
//! Role:
//! Defines core entities (`Account`, `Folder`, `MessageSummary`,
//! `AttachmentMeta`, identifiers, value objects), state invariants, and typed
//! domain errors (`DomainError`).
//!
//! Allowed dependencies:
//! Pure value/identifier/error crates only (`thiserror`, `uuid`).
//!
//! Forbidden imports:
//! Must never import any I/O, filesystem, network, database, async runtime,
//! secret storage, or UI crate (`std::fs`, `std::net`, `tokio`, `rusqlite`,
//! `keyring`, `dioxus`, `blitz-*`, `reqwest`).

use std::fmt;

use thiserror::Error;
use uuid::Uuid;

/// Errors produced by pure domain invariants and validation rules.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    /// An email address failed structural validation.
    #[error("invalid email address: {0}")]
    InvalidEmailAddress(String),

    /// An account display name was empty or whitespace only.
    #[error("account display name must not be empty")]
    EmptyAccountName,

    /// A mailbox folder name was empty or whitespace only.
    #[error("folder name must not be empty")]
    EmptyFolderName,

    /// A folder reported more unread messages than total messages.
    #[error("unread count ({unread}) exceeds total count ({total})")]
    InvalidUnreadCount {
        /// Reported unread message count.
        unread: u32,
        /// Reported total message count.
        total: u32,
    },

    /// A Unix millisecond UTC timestamp was invalid or overflowed.
    #[error("invalid UTC millisecond timestamp: {0}")]
    InvalidTimestamp(i64),

    /// A MIME media type failed `type/subtype` validation.
    #[error("invalid MIME type: {0}")]
    InvalidMimeType(String),
}

macro_rules! define_uuid_v7_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(Uuid);

        impl $name {
            /// Generates a new time-ordered identifier (`UUIDv7`).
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

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

define_uuid_v7_id!(
    AccountId,
    "Unique time-ordered (`UUIDv7`) identifier for a configured mail account."
);
define_uuid_v7_id!(
    MessageId,
    "Unique time-ordered (`UUIDv7`) identifier for a stored mail message."
);
define_uuid_v7_id!(
    FolderId,
    "Unique time-ordered (`UUIDv7`) identifier for a mailbox folder or label."
);
define_uuid_v7_id!(
    ThreadId,
    "Unique time-ordered (`UUIDv7`) identifier for a conversation thread."
);
define_uuid_v7_id!(
    AttachmentId,
    "Unique time-ordered (`UUIDv7`) identifier for a message attachment."
);

/// Supported mail provider backend kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    /// Generic IMAP / SMTP provider.
    Imap,
    /// Google Gmail REST API provider.
    Gmail,
    /// Microsoft Graph Mail API provider.
    MicrosoftGraph,
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Imap => write!(f, "imap"),
            Self::Gmail => write!(f, "gmail"),
            Self::MicrosoftGraph => write!(f, "microsoft_graph"),
        }
    }
}

/// Validated email address value object.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MailAddress {
    address: String,
    display_name: Option<String>,
}

impl MailAddress {
    /// Parses and validates an email address with an optional display name.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidEmailAddress`] if the address lacks a non-empty
    /// local part and domain part separated by `@`, or contains internal whitespace.
    pub fn parse(address: &str, display_name: Option<String>) -> Result<Self, DomainError> {
        let trimmed = address.trim();
        let Some((local, domain)) = trimmed.split_once('@') else {
            return Err(DomainError::InvalidEmailAddress(trimmed.to_string()));
        };
        let has_whitespace =
            local.chars().any(char::is_whitespace) || domain.chars().any(char::is_whitespace);
        if local.is_empty()
            || domain.is_empty()
            || has_whitespace
            || domain.contains('@')
            || !domain.contains('.')
            || domain.starts_with('.')
            || domain.ends_with('.')
        {
            return Err(DomainError::InvalidEmailAddress(trimmed.to_string()));
        }
        Ok(Self {
            address: trimmed.to_string(),
            display_name,
        })
    }

    /// Returns the normalized email address string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.address
    }

    /// Returns the optional display name associated with this address.
    #[must_use]
    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref()
    }
}

/// Configured mail account entity without any stored secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    id: AccountId,
    display_name: String,
    address: MailAddress,
    provider: ProviderKind,
}

impl Account {
    /// Creates a validated account entity.
    ///
    /// # Errors
    /// Returns [`DomainError::EmptyAccountName`] if `display_name` is empty or whitespace.
    pub fn new(
        id: AccountId,
        display_name: impl Into<String>,
        address: MailAddress,
        provider: ProviderKind,
    ) -> Result<Self, DomainError> {
        let trimmed_name = display_name.into().trim().to_string();
        if trimmed_name.is_empty() {
            return Err(DomainError::EmptyAccountName);
        }
        Ok(Self {
            id,
            display_name: trimmed_name,
            address,
            provider,
        })
    }

    /// Returns the account identifier.
    #[must_use]
    pub const fn id(&self) -> AccountId {
        self.id
    }

    /// Returns the account display name.
    #[must_use]
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    /// Returns the primary email address for this account.
    #[must_use]
    pub const fn address(&self) -> &MailAddress {
        &self.address
    }

    /// Returns the provider backend kind for this account.
    #[must_use]
    pub const fn provider(&self) -> ProviderKind {
        self.provider
    }
}

/// Semantic role of a mailbox folder or label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderRole {
    /// Primary incoming mailbox.
    Inbox,
    /// Sent messages folder.
    Sent,
    /// Draft messages folder.
    Drafts,
    /// Archived messages folder.
    Archive,
    /// Deleted messages / trash folder.
    Trash,
    /// Junk / spam folder.
    Spam,
    /// User-created or custom provider folder.
    Custom,
}

/// Mailbox folder or label metadata for an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    id: FolderId,
    account_id: AccountId,
    name: String,
    role: FolderRole,
    unread_count: u32,
    total_count: u32,
}

impl Folder {
    /// Creates a validated mailbox folder.
    ///
    /// # Errors
    /// Returns [`DomainError::EmptyFolderName`] if `name` is empty or whitespace,
    /// or [`DomainError::InvalidUnreadCount`] if `unread_count` exceeds `total_count`.
    pub fn new(
        id: FolderId,
        account_id: AccountId,
        name: impl Into<String>,
        role: FolderRole,
        unread_count: u32,
        total_count: u32,
    ) -> Result<Self, DomainError> {
        let trimmed_name = name.into().trim().to_string();
        if trimmed_name.is_empty() {
            return Err(DomainError::EmptyFolderName);
        }
        if unread_count > total_count {
            return Err(DomainError::InvalidUnreadCount {
                unread: unread_count,
                total: total_count,
            });
        }
        Ok(Self {
            id,
            account_id,
            name: trimmed_name,
            role,
            unread_count,
            total_count,
        })
    }

    /// Returns the folder identifier.
    #[must_use]
    pub const fn id(&self) -> FolderId {
        self.id
    }

    /// Returns the owning account identifier.
    #[must_use]
    pub const fn account_id(&self) -> AccountId {
        self.account_id
    }

    /// Returns the folder display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the folder semantic role.
    #[must_use]
    pub const fn role(&self) -> FolderRole {
        self.role
    }

    /// Returns the unread message count in this folder.
    #[must_use]
    pub const fn unread_count(&self) -> u32 {
        self.unread_count
    }

    /// Returns the total message count in this folder.
    #[must_use]
    pub const fn total_count(&self) -> u32 {
        self.total_count
    }
}

/// Message status flags stored per message.
#[allow(clippy::struct_excessive_bools)] // Four independent boolean mail flags matching IMAP/provider state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MessageFlags {
    /// Whether the message has been read.
    pub seen: bool,
    /// Whether the message is starred or flagged.
    pub flagged: bool,
    /// Whether the message has been replied to.
    pub answered: bool,
    /// Whether the message is an unsent draft.
    pub draft: bool,
}

/// Timestamp represented as non-negative Unix UTC milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    /// Constructs a validated UTC millisecond timestamp (`>= 0`).
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidTimestamp`] if `millis` is negative.
    pub const fn from_unix_millis(millis: i64) -> Result<Self, DomainError> {
        if millis < 0 {
            return Err(DomainError::InvalidTimestamp(millis));
        }
        Ok(Self(millis))
    }

    /// Returns the raw Unix UTC milliseconds value.
    #[must_use]
    pub const fn as_millis(self) -> i64 {
        self.0
    }

    /// Adds a non-negative millisecond duration with overflow checking.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidTimestamp`] if `delta_ms` is negative or overflows `i64`.
    pub fn checked_add_millis(self, delta_ms: i64) -> Result<Self, DomainError> {
        if delta_ms < 0 {
            return Err(DomainError::InvalidTimestamp(delta_ms));
        }
        let sum = self
            .0
            .checked_add(delta_ms)
            .ok_or(DomainError::InvalidTimestamp(self.0))?;
        Ok(Self(sum))
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Metadata summary of a mail message displayed in folder lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSummary {
    /// Unique message identifier.
    pub id: MessageId,
    /// Owning account identifier.
    pub account_id: AccountId,
    /// Folder containing this message summary.
    pub folder_id: FolderId,
    /// Optional conversation thread identifier.
    pub thread_id: Option<ThreadId>,
    /// Sender address.
    pub from: MailAddress,
    /// Primary recipients.
    pub to: Vec<MailAddress>,
    /// Carbon-copy recipients.
    pub cc: Vec<MailAddress>,
    /// Message subject line.
    pub subject: String,
    /// Short plain-text preview snippet.
    pub preview: String,
    /// Message reception timestamp in UTC milliseconds.
    pub received_at: Timestamp,
    /// Current message status flags.
    pub flags: MessageFlags,
    /// Whether the message contains non-inline attachments.
    pub has_attachments: bool,
}

/// Metadata for a message attachment without raw payload bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentMeta {
    id: AttachmentId,
    message_id: MessageId,
    file_name: String,
    mime_type: String,
    size_bytes: u64,
    content_id: Option<String>,
}

impl AttachmentMeta {
    /// Fallback file name used when sanitization produces an empty string.
    pub const FALLBACK_FILE_NAME: &'static str = "attachment";

    /// Creates attachment metadata with a sanitized file name and validated MIME type.
    ///
    /// Strips control characters, directory traversal sequences (`..`), and path
    /// separators (`/` and `\`), keeping the final non-empty segment or falling back
    /// to [`Self::FALLBACK_FILE_NAME`] if the sanitized name becomes empty.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidMimeType`] if `mime_type` is not formatted as `type/subtype`.
    pub fn new(
        id: AttachmentId,
        message_id: MessageId,
        file_name: impl Into<String>,
        mime_type: impl Into<String>,
        size_bytes: u64,
        content_id: Option<String>,
    ) -> Result<Self, DomainError> {
        let sanitized_name = Self::sanitize_file_name(&file_name.into());

        let mime = mime_type.into().trim().to_string();
        let Some((major, minor)) = mime.split_once('/') else {
            return Err(DomainError::InvalidMimeType(mime));
        };
        let invalid_chars =
            major.chars().any(char::is_whitespace) || minor.chars().any(char::is_whitespace);
        if major.is_empty() || minor.is_empty() || minor.contains('/') || invalid_chars {
            return Err(DomainError::InvalidMimeType(mime));
        }

        Ok(Self {
            id,
            message_id,
            file_name: sanitized_name,
            mime_type: mime,
            size_bytes,
            content_id,
        })
    }

    fn sanitize_file_name(raw: &str) -> String {
        let without_controls: String = raw.chars().filter(|ch| !ch.is_control()).collect();
        let segment = without_controls
            .rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or("");
        let mut cleaned = segment.to_string();
        while cleaned.contains("..") {
            cleaned = cleaned.replace("..", "");
        }
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || trimmed == "." {
            Self::FALLBACK_FILE_NAME.to_string()
        } else {
            trimmed.to_string()
        }
    }

    /// Returns the attachment identifier.
    #[must_use]
    pub const fn id(&self) -> AttachmentId {
        self.id
    }

    /// Returns the owning message identifier.
    #[must_use]
    pub const fn message_id(&self) -> MessageId {
        self.message_id
    }

    /// Returns the sanitized file name.
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// Returns the validated MIME media type (`type/subtype`).
    #[must_use]
    pub fn mime_type(&self) -> &str {
        &self.mime_type
    }

    /// Returns the attachment size in bytes.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Returns the optional MIME `Content-ID` for `cid:` inline references.
    #[must_use]
    pub fn content_id(&self) -> Option<&str> {
        self.content_id.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_domain_ids_use_uuid_v7_and_implement_display() {
        let account = AccountId::new();
        let message = MessageId::new();
        let folder = FolderId::new();
        let thread = ThreadId::new();
        let attachment = AttachmentId::new();

        for (id_ver, text, uuid_str) in [
            (
                account.as_uuid().get_version_num(),
                account.to_string(),
                account.as_uuid().to_string(),
            ),
            (
                message.as_uuid().get_version_num(),
                message.to_string(),
                message.as_uuid().to_string(),
            ),
            (
                folder.as_uuid().get_version_num(),
                folder.to_string(),
                folder.as_uuid().to_string(),
            ),
            (
                thread.as_uuid().get_version_num(),
                thread.to_string(),
                thread.as_uuid().to_string(),
            ),
            (
                attachment.as_uuid().get_version_num(),
                attachment.to_string(),
                attachment.as_uuid().to_string(),
            ),
        ] {
            assert_eq!(id_ver, 7);
            assert_eq!(text, uuid_str);
        }
    }

    #[test]
    fn mail_address_validation_works() -> Result<(), DomainError> {
        let addr = MailAddress::parse("  user@example.org ", Some("Example User".to_string()))?;
        assert_eq!(addr.as_str(), "user@example.org");
        assert_eq!(addr.display_name(), Some("Example User"));

        for invalid in [
            "",
            "invalid",
            "@example.org",
            "user@",
            "user@localhost",
            "user@.example.org",
            "user@example.org.",
            "user@a@b.org",
            "user name@example.org",
        ] {
            assert!(
                matches!(
                    MailAddress::parse(invalid, None),
                    Err(DomainError::InvalidEmailAddress(_))
                ),
                "expected InvalidEmailAddress for '{invalid}'"
            );
        }
        Ok(())
    }

    #[test]
    fn account_rejects_empty_display_name() -> Result<(), DomainError> {
        let addr = MailAddress::parse("person@example.net", None)?;
        let err = Account::new(AccountId::new(), "   ", addr.clone(), ProviderKind::Imap);
        assert_eq!(err, Err(DomainError::EmptyAccountName));

        let account = Account::new(
            AccountId::new(),
            " Work Mailbox ",
            addr,
            ProviderKind::MicrosoftGraph,
        )?;
        assert_eq!(account.display_name(), "Work Mailbox");
        assert_eq!(account.provider(), ProviderKind::MicrosoftGraph);
        Ok(())
    }

    #[test]
    fn folder_validates_name_and_unread_count() -> Result<(), DomainError> {
        let account_id = AccountId::new();
        let empty_err = Folder::new(FolderId::new(), account_id, "   ", FolderRole::Inbox, 0, 0);
        assert_eq!(empty_err, Err(DomainError::EmptyFolderName));

        let count_err = Folder::new(
            FolderId::new(),
            account_id,
            "Inbox",
            FolderRole::Inbox,
            5,
            3,
        );
        assert_eq!(
            count_err,
            Err(DomainError::InvalidUnreadCount {
                unread: 5,
                total: 3,
            })
        );

        let folder = Folder::new(
            FolderId::new(),
            account_id,
            " Inbox ",
            FolderRole::Inbox,
            2,
            10,
        )?;
        assert_eq!(folder.name(), "Inbox");
        assert_eq!(folder.role(), FolderRole::Inbox);
        assert_eq!(folder.unread_count(), 2);
        assert_eq!(folder.total_count(), 10);
        Ok(())
    }

    #[test]
    fn timestamp_validates_non_negative_and_overflow() -> Result<(), DomainError> {
        assert_eq!(
            Timestamp::from_unix_millis(-1),
            Err(DomainError::InvalidTimestamp(-1))
        );

        let ts = Timestamp::from_unix_millis(1_700_000_000_000)?;
        assert_eq!(ts.as_millis(), 1_700_000_000_000);
        assert_eq!(ts.to_string(), "1700000000000");

        let later = ts.checked_add_millis(5_000)?;
        assert_eq!(later.as_millis(), 1_700_000_005_000);

        assert_eq!(
            ts.checked_add_millis(-10),
            Err(DomainError::InvalidTimestamp(-10))
        );
        let max = Timestamp::from_unix_millis(i64::MAX)?;
        assert!(matches!(
            max.checked_add_millis(1),
            Err(DomainError::InvalidTimestamp(_))
        ));
        Ok(())
    }

    #[test]
    fn attachment_meta_sanitizes_file_name_and_validates_mime_type() -> Result<(), DomainError> {
        let msg_id = MessageId::new();

        for fallback_input in [
            "",
            "   ",
            "..",
            "../..",
            "....",
            ".",
            "\0\r\n\t",
            "/etc/..",
            "C:\\fakepath\\..",
        ] {
            let meta = AttachmentMeta::new(
                AttachmentId::new(),
                msg_id,
                fallback_input,
                "application/octet-stream",
                128,
                None,
            )?;
            assert_eq!(
                meta.file_name(),
                AttachmentMeta::FALLBACK_FILE_NAME,
                "expected fallback name for '{fallback_input}'"
            );
        }

        let traversal = AttachmentMeta::new(
            AttachmentId::new(),
            msg_id,
            "../../etc/\0report\r\n..v1.pdf",
            "application/pdf",
            2048,
            None,
        )?;
        assert_eq!(traversal.file_name(), "reportv1.pdf");

        let windows_path = AttachmentMeta::new(
            AttachmentId::new(),
            msg_id,
            "C:\\Users\\alice\\invoice.pdf",
            "application/pdf",
            512,
            None,
        )?;
        assert_eq!(windows_path.file_name(), "invoice.pdf");

        for bad_mime in [
            "",
            "application",
            "application/",
            "/pdf",
            "a/b/c",
            "text /plain",
        ] {
            assert!(
                matches!(
                    AttachmentMeta::new(
                        AttachmentId::new(),
                        msg_id,
                        "report.pdf",
                        bad_mime,
                        1024,
                        None
                    ),
                    Err(DomainError::InvalidMimeType(_))
                ),
                "expected InvalidMimeType for '{bad_mime}'"
            );
        }

        let meta = AttachmentMeta::new(
            AttachmentId::new(),
            msg_id,
            " logo.png ",
            "image/png",
            4096,
            Some("logo@kaap".to_string()),
        )?;
        assert_eq!(meta.file_name(), "logo.png");
        assert_eq!(meta.mime_type(), "image/png");
        assert_eq!(meta.size_bytes(), 4096);
        assert_eq!(meta.content_id(), Some("logo@kaap"));
        Ok(())
    }

    #[test]
    fn message_flags_defaults_to_all_false() {
        let flags = MessageFlags::default();
        assert!(!flags.seen);
        assert!(!flags.flagged);
        assert!(!flags.answered);
        assert!(!flags.draft);
    }
}

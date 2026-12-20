//! Pure domain model and business rules for KAAP.
//!
//! Role:
//! Defines core entities (`AccountId`, `MessageId`, `FolderId`, `MailAddress`),
//! state invariants, and typed domain errors (`DomainError`).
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
    /// An email address failed basic structural validation.
    #[error("invalid email address: {0}")]
    InvalidEmailAddress(String),
}

/// Unique time-ordered (`UUIDv7`) identifier for a configured mail account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccountId(Uuid);

impl AccountId {
    /// Generates a new time-ordered account identifier (`UUIDv7`).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Returns the underlying UUID value.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for AccountId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Unique time-ordered (`UUIDv7`) identifier for a stored mail message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MessageId(Uuid);

impl MessageId {
    /// Generates a new time-ordered message identifier (`UUIDv7`).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Returns the underlying UUID value.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for MessageId {
    fn default() -> Self {
        Self::new()
    }
}

/// Unique time-ordered (`UUIDv7`) identifier for a mailbox folder or label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FolderId(Uuid);

impl FolderId {
    /// Generates a new time-ordered folder identifier (`UUIDv7`).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Returns the underlying UUID value.
    #[must_use]
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl Default for FolderId {
    fn default() -> Self {
        Self::new()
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
    /// local part and domain part separated by `@`.
    pub fn parse(address: &str, display_name: Option<String>) -> Result<Self, DomainError> {
        let trimmed = address.trim();
        let Some((local, domain)) = trimmed.split_once('@') else {
            return Err(DomainError::InvalidEmailAddress(trimmed.to_string()));
        };
        if local.is_empty() || domain.is_empty() || domain.contains('@') || !domain.contains('.') {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_id_uses_uuid_v7() {
        let id = AccountId::new();
        assert_eq!(id.as_uuid().get_version_num(), 7);
    }

    #[test]
    fn mail_address_validation_works() -> Result<(), DomainError> {
        let addr = MailAddress::parse("user@example.org", Some("Example User".to_string()))?;
        assert_eq!(addr.as_str(), "user@example.org");
        assert_eq!(addr.display_name(), Some("Example User"));
        assert!(MailAddress::parse("invalid", None).is_err());
        Ok(())
    }
}

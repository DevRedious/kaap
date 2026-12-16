//! Provider-neutral domain types for KAAP.
//!
//! This crate must remain independent from UI frameworks, network clients,
//! persistence engines, and provider SDKs.

/// Stable identifier for an account inside a local KAAP installation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct AccountId(pub String);

/// Stable identifier for a message inside a local KAAP installation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MessageId(pub String);

/// A normalized email address.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmailAddress(pub String);

#[cfg(test)]
mod tests {
    use super::{AccountId, MessageId};

    #[test]
    fn identifiers_are_value_types() {
        assert_eq!(AccountId("account-1".into()), AccountId("account-1".into()));
        assert_ne!(MessageId("message-1".into()), MessageId("message-2".into()));
    }
}

//! OS keyring adapter implementing [`kaap_core::SecretStore`].
//!
//! Role:
//! Stores and retrieves sensitive credentials (IMAP/SMTP passwords, OAuth tokens,
//! and the local `SQLCipher` key) via the operating system's native secret service
//! (`keyring`).
//!
//! Allowed dependencies:
//! `kaap-core`, `kaap-domain`, `keyring`, and `thiserror`.
//!
//! Forbidden imports:
//! Must never import SQLite/storage crates (`kaap-store`, `rusqlite`), UI crates
//! (`kaap-ui`, `dioxus`, `blitz-*`), or network clients.

use kaap_core::{CoreError, CoreFuture, ExposeSecret, SecretStore, SecretString};
use kaap_domain::AccountId;
use keyring::Entry;
use thiserror::Error;

/// Errors returned by the OS keyring secret store.
#[derive(Debug, Error)]
pub enum SecretError {
    /// Failed to access or mutate the platform keyring.
    #[error("keyring error: {0}")]
    Keyring(#[from] keyring::Error),
}

/// OS keyring adapter using `keyring::Entry`.
#[derive(Debug, Clone)]
pub struct KeyringSecretStore {
    service_name: String,
}

impl KeyringSecretStore {
    /// Creates a new keyring store scoped to `service_name`.
    #[must_use]
    pub fn new(service_name: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
        }
    }

    fn entry_for(&self, account_id: AccountId, kind: &str) -> Result<Entry, SecretError> {
        let user_key = format!("{account_id}:{kind}");
        Ok(Entry::new(&self.service_name, &user_key)?)
    }
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::new("fr.kaap.mail")
    }
}

impl SecretStore for KeyringSecretStore {
    fn get_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
    ) -> CoreFuture<'a, Option<SecretString>> {
        let result =
            self.entry_for(account_id, kind)
                .and_then(|entry| match entry.get_password() {
                    Ok(secret) => Ok(Some(SecretString::from(secret))),
                    Err(keyring::Error::NoEntry) => Ok(None),
                    Err(err) => Err(SecretError::Keyring(err)),
                });
        Box::pin(async move { result.map_err(|err| CoreError::SecretStore(err.to_string())) })
    }

    fn set_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
        value: &'a SecretString,
    ) -> CoreFuture<'a, ()> {
        let result = self.entry_for(account_id, kind).and_then(|entry| {
            entry
                .set_password(value.expose_secret())
                .map_err(SecretError::Keyring)
        });
        Box::pin(async move { result.map_err(|err| CoreError::SecretStore(err.to_string())) })
    }

    fn delete_secret<'a>(&'a self, account_id: AccountId, kind: &'a str) -> CoreFuture<'a, ()> {
        let result =
            self.entry_for(account_id, kind)
                .and_then(|entry| match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(err) => Err(SecretError::Keyring(err)),
                });
        Box::pin(async move { result.map_err(|err| CoreError::SecretStore(err.to_string())) })
    }
}

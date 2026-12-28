//! In-memory [`SecretStore`] shared by the unit tests of this crate.

use std::collections::HashMap;
use std::sync::Mutex;

use kaap_core::{CoreError, CoreFuture, ExposeSecret, SecretStore, SecretString};
use kaap_domain::AccountId;

#[derive(Default)]
pub(crate) struct TestSecretStore {
    pub(crate) entries: Mutex<HashMap<(AccountId, String), String>>,
}

impl SecretStore for TestSecretStore {
    fn get_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
    ) -> CoreFuture<'a, Option<SecretString>> {
        Box::pin(async move {
            let guard = self
                .entries
                .lock()
                .map_err(|err| CoreError::SecretStore(err.to_string()))?;
            Ok(guard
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

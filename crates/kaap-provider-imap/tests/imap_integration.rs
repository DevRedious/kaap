//! Integration test against a real local IMAP server container (`GreenMail` or Dovecot).
//!
//! Run manually with Docker/Podman, for example using `GreenMail` with a trusted local CA/cert:
//! ```bash
//! docker run --rm -d --name kaap-greenmail -p 3993:3993 -p 3143:3143 \
//!   -e GREENMAIL_OPTS='-Dgreenmail.setup.test.all -Dgreenmail.hostname=0.0.0.0 -Dgreenmail.users=test@localhost:test' \
//!   greenmail/standalone:2.1.2
//! KAAP_TEST_IMAP_HOST=localhost KAAP_TEST_IMAP_PORT=3143 \
//!   KAAP_TEST_IMAP_EMAIL=test@localhost KAAP_TEST_IMAP_PASSWORD=test \
//!   cargo test -p kaap-provider-imap --test imap_integration -- --ignored --nocapture
//! ```

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use kaap_core::{
    CoreError, CoreFuture, ExposeSecret, MailStore, SecretStore, SecretString, SyncService,
};
use kaap_domain::{Account, AccountId, MailAddress, ProviderKind};
use kaap_provider::{ImapEndpoint, ImapTlsMode, ProviderAdapter};
use kaap_provider_imap::ImapProvider;
use kaap_store::SqliteStore;

#[derive(Default)]
struct MemorySecrets {
    entries: Mutex<HashMap<(AccountId, String), String>>,
}

impl SecretStore for MemorySecrets {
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
                .map(|v| SecretString::from(v.as_str())))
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

fn test_secret() -> SecretString {
    SecretString::from(AccountId::new().to_string())
}

#[tokio::test]
#[ignore = "requires a real local IMAP server container (GreenMail or Dovecot)"]
async fn syncs_real_imap_container_inbox() -> Result<(), Box<dyn std::error::Error>> {
    let host = std::env::var("KAAP_TEST_IMAP_HOST")?;
    let port: u16 = std::env::var("KAAP_TEST_IMAP_PORT")?.parse()?;
    let email = std::env::var("KAAP_TEST_IMAP_EMAIL")?;
    let password = SecretString::from(std::env::var("KAAP_TEST_IMAP_PASSWORD")?);

    let db_path = std::env::temp_dir().join("kaap-imap-integration.db");
    let _ = std::fs::remove_file(&db_path);
    let key = test_secret();
    let store = Arc::new(SqliteStore::open_encrypted(&db_path, &key)?);
    let secrets = Arc::new(MemorySecrets::default());

    let account_id = AccountId::new();
    let account = Account::new(
        account_id,
        email.clone(),
        MailAddress::parse(&email, None)?,
        ProviderKind::Imap,
    )?;
    store.upsert_account(&account).await?;
    store
        .upsert_imap_endpoint(&ImapEndpoint {
            account_id,
            host,
            port,
            tls_mode: ImapTlsMode::default_for_port(port),
        })
        .await?;
    secrets
        .set_secret(account_id, "imap_password", &password)
        .await?;

    let provider = Arc::new(ImapProvider::new(store.clone(), secrets));
    provider.verify_auth(account_id).await?;

    let folders = provider.list_folders(account_id).await?;
    assert_ne!(folders, Vec::new());

    let sync_service = SyncService::new(store.clone(), provider);
    let delta = sync_service.sync_account(account_id).await?;
    assert_ne!(delta.next_cursor.token, "");

    let _ = std::fs::remove_file(&db_path);
    Ok(())
}

//! Developer CLI (`kaap-cli`) for configuring IMAP accounts, triggering
//! local-first synchronization, listing locally stored message summaries, and
//! managing the offline recovery code of the local profile.
//!
//! Role:
//! Thin binary composition root assembling `kaap-store`, `kaap-secrets`,
//! `kaap-provider-imap`, and `kaap-core` services without UI dependencies.
//!
//! Allowed dependencies:
//! `anyhow`, `chrono`, `clap`, `kaap-core`, `kaap-domain`, `kaap-provider`,
//! `kaap-provider-imap`, `kaap-secrets`, `kaap-store`, `rpassword`, `secrecy`,
//! `tokio`, `tracing`, `tracing-subscriber`.

mod recovery;

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use chrono::DateTime;
use clap::{Args, Parser, Subcommand};
use kaap_core::{
    CoreError, CoreFuture, ExposeSecret, MailStore, SecretStore, SecretString, SyncService,
};
use kaap_domain::{
    Account, AccountId, Folder, FolderId, MailAddress, MessageId, MessageSummary, ProviderKind,
};
use kaap_provider::{
    ImapEndpoint, ImapTlsMode, ProviderAdapter, RemoteMessageId, SyncCursor, SyncDelta,
};
use kaap_provider_imap::ImapProvider;
use kaap_secrets::KeyringSecretStore;
use kaap_store::{SqliteStore, StoreError, default_profile_db_path, open_or_init_profile_store_at};

use crate::recovery::{
    CreationOutcome, RecoveryTerminal, StdTerminal, offer_recovery_after_first_account,
    run_recovery_creation, run_recovery_restore,
};

const IMAP_PASSWORD_SECRET_KIND: &str = "imap_password";

#[derive(Debug, Parser)]
#[command(name = "kaap-cli", version, about = "KAAP IMAP sync developer CLI")]
struct Cli {
    #[command(subcommand)]
    command: TopCommand,
}

#[derive(Debug, Subcommand)]
enum TopCommand {
    /// Manage local mail accounts.
    Account {
        #[command(subcommand)]
        command: AccountCommand,
    },
    /// Synchronize configured IMAP accounts into the encrypted local store.
    Sync,
    /// List locally stored messages (offline only, zero network calls).
    List(ListArgs),
    /// Manage the offline recovery code of the local profile.
    Recovery {
        #[command(subcommand)]
        command: RecoveryCommand,
    },
}

#[derive(Debug, Subcommand)]
enum RecoveryCommand {
    /// Show a new recovery code once and write the recovery file after confirmation.
    Create(RecoveryCreateArgs),
    /// Restore the master key in the OS keyring from the recovery code (typed hidden).
    Restore,
}

#[derive(Debug, Args)]
struct RecoveryCreateArgs {
    /// Replace an existing recovery file with one sealed by a new code.
    #[arg(long)]
    replace: bool,
}

#[derive(Debug, Subcommand)]
enum AccountCommand {
    /// Verify IMAP credentials and add or update an IMAP account.
    Add(AccountAddArgs),
}

#[derive(Debug, Args)]
struct AccountAddArgs {
    /// Email address used for login and sender identity.
    #[arg(long)]
    email: String,
    /// IMAP server hostname (e.g. imap.example.org).
    #[arg(long)]
    host: String,
    /// IMAP server TCP port (993 for implicit IMAPS, 143 for mandatory STARTTLS).
    #[arg(long, default_value_t = 993)]
    port: u16,
}

#[derive(Debug, Args)]
struct ListArgs {
    /// Maximum number of recent messages displayed per account.
    #[arg(long, default_value_t = 20)]
    limit: u32,
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();

    match cli.command {
        TopCommand::Account { command } => match command {
            AccountCommand::Add(args) => cmd_account_add(args).await,
        },
        TopCommand::Sync => cmd_sync().await,
        TopCommand::List(args) => cmd_list(args).await,
        TopCommand::Recovery { command } => match command {
            RecoveryCommand::Create(args) => cmd_recovery_create(args).await,
            RecoveryCommand::Restore => cmd_recovery_restore().await,
        },
    }
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .try_init();
}

async fn cmd_account_add(args: AccountAddArgs) -> Result<()> {
    let address = MailAddress::parse(&args.email, None)
        .with_context(|| format!("invalid email address '{}'", args.email))?;
    let host = args.host.trim().to_string();
    if host.is_empty() {
        bail!("IMAP host cannot be empty");
    }

    let prompt = format!("IMAP password for {} (input hidden): ", address.as_str());
    let raw_password =
        rpassword::prompt_password(prompt).context("failed to read IMAP password from terminal")?;
    let password = SecretString::from(raw_password);
    if password.expose_secret().is_empty() {
        bail!("IMAP password cannot be empty");
    }

    let db_path = default_profile_db_path().context("failed to resolve profile DB path")?;
    let secrets = Arc::new(KeyringSecretStore::default());
    let store = Arc::new(open_profile_store(&db_path, secrets.as_ref()).await?);

    let existing_accounts = store
        .list_accounts()
        .await
        .context("failed to inspect existing local accounts")?;
    let existing_account = existing_accounts.iter().find(|existing| {
        existing.provider() == ProviderKind::Imap
            && existing
                .address()
                .as_str()
                .eq_ignore_ascii_case(address.as_str())
    });
    let is_new_account = existing_account.is_none();
    let is_first_account = existing_accounts.is_empty();
    let account_id = existing_account.map_or_else(AccountId::new, Account::id);

    let account = Account::new(
        account_id,
        address.as_str(),
        address.clone(),
        ProviderKind::Imap,
    )
    .context("failed to construct account domain model")?;
    let endpoint = ImapEndpoint {
        account_id,
        host: host.clone(),
        port: args.port,
        tls_mode: ImapTlsMode::default_for_port(args.port),
    };

    let verifier_provider =
        build_staged_imap_provider(store.clone(), &account, &endpoint, &password);
    verify_and_persist_account(
        store.as_ref(),
        secrets.as_ref(),
        &verifier_provider,
        &account,
        &endpoint,
        &password,
        is_new_account,
    )
    .await?;

    println!(
        "Account verified and saved: {} ({}) via {}:{} (TLS: {:?})",
        account.address().as_str(),
        account.id(),
        host,
        args.port,
        endpoint.tls_mode
    );
    println!("Encrypted store: {}", db_path.display());

    if is_first_account {
        offer_recovery_after_first_account(&db_path, secrets.as_ref(), &mut StdTerminal).await?;
    }
    Ok(())
}

async fn cmd_recovery_create(args: RecoveryCreateArgs) -> Result<()> {
    let db_path = default_profile_db_path().context("failed to resolve profile DB path")?;
    let secrets = KeyringSecretStore::default();
    match run_recovery_creation(&db_path, &secrets, args.replace, &mut StdTerminal).await? {
        CreationOutcome::Created(_) => Ok(()),
        CreationOutcome::Abandoned => bail!("recovery code not confirmed: nothing was written"),
    }
}

async fn cmd_recovery_restore() -> Result<()> {
    let db_path = default_profile_db_path().context("failed to resolve profile DB path")?;
    let secrets = KeyringSecretStore::default();
    let mut terminal = StdTerminal;
    if !terminal.is_interactive() {
        bail!("the recovery code must be typed in a terminal (no pipe, no redirection)");
    }
    run_recovery_restore(&db_path, &secrets, &mut terminal).await
}

fn build_staged_imap_provider(
    backing_store: Arc<SqliteStore>,
    account: &Account,
    endpoint: &ImapEndpoint,
    password: &SecretString,
) -> ImapProvider {
    let staged_store = Arc::new(StagedAccountMailStore {
        inner: backing_store,
        staged_account: account.clone(),
        staged_endpoint: endpoint.clone(),
    });
    let staged_secrets = Arc::new(StagedSecretStore {
        account_id: account.id(),
        secret: SecretString::from(password.expose_secret()),
    });
    ImapProvider::new(staged_store, staged_secrets)
}

async fn verify_and_persist_account(
    store: &dyn MailStore,
    secrets: &dyn SecretStore,
    provider: &dyn ProviderAdapter,
    account: &Account,
    endpoint: &ImapEndpoint,
    password: &SecretString,
    is_new_account: bool,
) -> Result<()> {
    provider.verify_auth(account.id()).await.with_context(|| {
        format!(
            "IMAP authentication failed for {} on {}:{}",
            account.address().as_str(),
            endpoint.host,
            endpoint.port
        )
    })?;

    store
        .upsert_account(account)
        .await
        .context("failed to save verified account in SQLCipher store")?;

    if let Err(err) = store.upsert_imap_endpoint(endpoint).await {
        rollback_new_account(store, account.id(), is_new_account).await;
        return Err(err).context("failed to save IMAP endpoint in SQLCipher store");
    }

    if let Err(err) = secrets
        .set_secret(account.id(), IMAP_PASSWORD_SECRET_KIND, password)
        .await
    {
        rollback_new_account(store, account.id(), is_new_account).await;
        return Err(err).context("failed to store IMAP password in OS keyring");
    }

    Ok(())
}

async fn rollback_new_account(store: &dyn MailStore, account_id: AccountId, is_new_account: bool) {
    if is_new_account && let Err(rollback_err) = store.delete_account(account_id).await {
        tracing::warn!(%account_id, error = %rollback_err, "failed to roll back new account after keyring/endpoint error");
    }
}

async fn open_profile_store(db_path: &Path, secrets: &dyn SecretStore) -> Result<SqliteStore> {
    open_or_init_profile_store_at(db_path, secrets)
        .await
        .map_err(|err| anyhow::anyhow!(format_store_open_error(&err)))
}

fn format_store_open_error(err: &StoreError) -> String {
    match err {
        StoreError::MasterKeyMissing { db_path } => format!(
            "cannot unlock existing encrypted database at '{}': its SQLCipher master key is missing \
             from the OS keyring. Unlock the keyring and retry, or run `kaap-cli recovery restore` with \
             your offline recovery code. To start fresh without recovering local data, move that \
             database file to another folder first, together with its 'recovery.key' file: they \
             only work as a pair. Prefer moving them over deleting them, since a deleted database \
             cannot be recovered.",
            db_path.display()
        ),
        other => format!("failed to open encrypted local profile store: {other}"),
    }
}

async fn cmd_sync() -> Result<()> {
    let db_path = default_profile_db_path().context("failed to resolve profile DB path")?;
    let secrets = Arc::new(KeyringSecretStore::default());
    let store = Arc::new(open_profile_store(&db_path, secrets.as_ref()).await?);
    let accounts: Vec<Account> = store
        .list_accounts()
        .await
        .context("failed to list local accounts")?
        .into_iter()
        .filter(|account| account.provider() == ProviderKind::Imap)
        .collect();

    if accounts.is_empty() {
        bail!("no IMAP account configured; run `kaap-cli account add` first");
    }

    let provider = Arc::new(ImapProvider::new(store.clone(), secrets));
    let sync_service = SyncService::new(store.clone(), provider);

    for account in accounts {
        let delta = sync_service
            .sync_account(account.id())
            .await
            .with_context(|| format!("IMAP sync failed for {}", account.address().as_str()))?;
        println!(
            "Synced {} ({}): {} message(s) updated, {} folder(s) reset, cursor={}",
            account.address().as_str(),
            account.id(),
            delta.updated_messages.len(),
            delta.resynced_folders.len(),
            delta.next_cursor.token
        );
    }

    Ok(())
}

async fn cmd_list(args: ListArgs) -> Result<()> {
    let db_path = default_profile_db_path().context("failed to resolve profile DB path")?;
    let secrets = Arc::new(KeyringSecretStore::default());
    let store = open_profile_store(&db_path, secrets.as_ref()).await?;

    let accounts = store
        .list_accounts()
        .await
        .context("failed to list local accounts")?;
    if accounts.is_empty() {
        println!("No local accounts stored.");
        return Ok(());
    }

    for account in accounts {
        let messages = store
            .list_account_messages(account.id(), args.limit, 0)
            .await
            .with_context(|| {
                format!(
                    "failed to query messages for {}",
                    account.address().as_str()
                )
            })?;

        println!(
            "Account: {} ({}) - {} message(s)",
            account.address().as_str(),
            account.id(),
            messages.len()
        );
        for message in &messages {
            println!("  {}", format_message_line(message));
        }
    }

    Ok(())
}

fn format_message_line(message: &MessageSummary) -> String {
    let date = DateTime::from_timestamp_millis(message.received_at.as_millis()).map_or_else(
        || message.received_at.as_millis().to_string(),
        |dt| dt.format("%Y-%m-%d %H:%M UTC").to_string(),
    );
    let mut tags = Vec::new();
    if !message.flags.seen {
        tags.push("UNREAD");
    }
    if message.flags.flagged {
        tags.push("STAR");
    }
    if message.flags.answered {
        tags.push("REPLIED");
    }
    if message.has_attachments {
        tags.push("ATT");
    }
    let tag_str = if tags.is_empty() {
        String::from("READ")
    } else {
        tags.join(",")
    };
    let sender = message.from.display_name().map_or_else(
        || message.from.as_str().to_string(),
        |name| format!("{name} <{}>", message.from.as_str()),
    );
    let subject = if message.subject.is_empty() {
        "(no subject)"
    } else {
        message.subject.as_str()
    };

    format!("{date} | [{tag_str}] | {sender} | {subject}")
}

struct StagedAccountMailStore {
    inner: Arc<SqliteStore>,
    staged_account: Account,
    staged_endpoint: ImapEndpoint,
}

impl MailStore for StagedAccountMailStore {
    fn load_cursor(&self, account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>> {
        self.inner.load_cursor(account_id)
    }

    fn apply_sync_delta<'a>(&'a self, delta: &'a SyncDelta) -> CoreFuture<'a, ()> {
        self.inner.apply_sync_delta(delta)
    }

    fn list_accounts(&self) -> CoreFuture<'_, Vec<Account>> {
        self.inner.list_accounts()
    }

    fn get_account(&self, id: AccountId) -> CoreFuture<'_, Option<Account>> {
        Box::pin(async move {
            if id == self.staged_account.id() {
                return Ok(Some(self.staged_account.clone()));
            }
            self.inner.get_account(id).await
        })
    }

    fn upsert_account<'a>(&'a self, _account: &'a Account) -> CoreFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn delete_account(&self, account_id: AccountId) -> CoreFuture<'_, ()> {
        self.inner.delete_account(account_id)
    }

    fn list_folders(&self, account_id: AccountId) -> CoreFuture<'_, Vec<Folder>> {
        self.inner.list_folders(account_id)
    }

    fn upsert_folders<'a>(
        &'a self,
        account_id: AccountId,
        folders: &'a [Folder],
    ) -> CoreFuture<'a, ()> {
        self.inner.upsert_folders(account_id, folders)
    }

    fn upsert_imap_endpoint<'a>(&'a self, _endpoint: &'a ImapEndpoint) -> CoreFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn get_imap_endpoint(&self, account_id: AccountId) -> CoreFuture<'_, Option<ImapEndpoint>> {
        Box::pin(async move {
            if account_id == self.staged_endpoint.account_id {
                return Ok(Some(self.staged_endpoint.clone()));
            }
            self.inner.get_imap_endpoint(account_id).await
        })
    }

    fn list_messages(
        &self,
        folder_id: FolderId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>> {
        self.inner.list_messages(folder_id, limit, offset)
    }

    fn list_account_messages(
        &self,
        account_id: AccountId,
        limit: u32,
        offset: u32,
    ) -> CoreFuture<'_, Vec<MessageSummary>> {
        self.inner.list_account_messages(account_id, limit, offset)
    }

    fn get_message_summary(&self, message_id: MessageId) -> CoreFuture<'_, Option<MessageSummary>> {
        self.inner.get_message_summary(message_id)
    }

    fn get_remote_id(&self, message_id: MessageId) -> CoreFuture<'_, Option<RemoteMessageId>> {
        self.inner.get_remote_id(message_id)
    }

    fn upsert_message_summary<'a>(&'a self, summary: &'a MessageSummary) -> CoreFuture<'a, ()> {
        self.inner.upsert_message_summary(summary)
    }

    fn store_raw_message<'a>(
        &'a self,
        message_id: MessageId,
        raw_mime: &'a [u8],
    ) -> CoreFuture<'a, ()> {
        self.inner.store_raw_message(message_id, raw_mime)
    }

    fn load_raw_message(&self, message_id: MessageId) -> CoreFuture<'_, Option<Vec<u8>>> {
        self.inner.load_raw_message(message_id)
    }
}

struct StagedSecretStore {
    account_id: AccountId,
    secret: SecretString,
}

impl SecretStore for StagedSecretStore {
    fn get_secret<'a>(
        &'a self,
        account_id: AccountId,
        kind: &'a str,
    ) -> CoreFuture<'a, Option<SecretString>> {
        Box::pin(async move {
            if account_id == self.account_id && kind == IMAP_PASSWORD_SECRET_KIND {
                return Ok(Some(SecretString::from(self.secret.expose_secret())));
            }
            Ok(None)
        })
    }

    fn set_secret<'a>(
        &'a self,
        _account_id: AccountId,
        _kind: &'a str,
        _value: &'a SecretString,
    ) -> CoreFuture<'a, ()> {
        Box::pin(async {
            Err(CoreError::SecretStore(
                "staged secret store is read-only".to_string(),
            ))
        })
    }

    fn delete_secret<'a>(&'a self, _account_id: AccountId, _kind: &'a str) -> CoreFuture<'a, ()> {
        Box::pin(async {
            Err(CoreError::SecretStore(
                "staged secret store is read-only".to_string(),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use kaap_domain::{MessageFlags, Timestamp};
    use kaap_provider::{ProviderCapabilities, ProviderError, ProviderFuture};

    use super::*;

    #[derive(Default)]
    struct MockStore {
        accounts: Mutex<Vec<Account>>,
        endpoints: Mutex<Vec<ImapEndpoint>>,
    }

    impl MailStore for MockStore {
        fn load_cursor(&self, _account_id: AccountId) -> CoreFuture<'_, Option<SyncCursor>> {
            Box::pin(async { Ok(None) })
        }
        fn apply_sync_delta<'a>(&'a self, _delta: &'a SyncDelta) -> CoreFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn list_accounts(&self) -> CoreFuture<'_, Vec<Account>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn get_account(&self, _id: AccountId) -> CoreFuture<'_, Option<Account>> {
            Box::pin(async { Ok(None) })
        }
        fn upsert_account<'a>(&'a self, account: &'a Account) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .push(account.clone());
                Ok(())
            })
        }
        fn delete_account(&self, account_id: AccountId) -> CoreFuture<'_, ()> {
            Box::pin(async move {
                self.accounts
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .retain(|acc| acc.id() != account_id);
                self.endpoints
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .retain(|ep| ep.account_id != account_id);
                Ok(())
            })
        }
        fn list_folders(&self, _account_id: AccountId) -> CoreFuture<'_, Vec<Folder>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn upsert_folders<'a>(
            &'a self,
            _account_id: AccountId,
            _folders: &'a [Folder],
        ) -> CoreFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn upsert_imap_endpoint<'a>(&'a self, endpoint: &'a ImapEndpoint) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                self.endpoints
                    .lock()
                    .map_err(|err| CoreError::Storage(err.to_string()))?
                    .push(endpoint.clone());
                Ok(())
            })
        }
        fn get_imap_endpoint(
            &self,
            _account_id: AccountId,
        ) -> CoreFuture<'_, Option<ImapEndpoint>> {
            Box::pin(async { Ok(None) })
        }
        fn list_messages(
            &self,
            _folder_id: FolderId,
            _limit: u32,
            _offset: u32,
        ) -> CoreFuture<'_, Vec<MessageSummary>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn list_account_messages(
            &self,
            _account_id: AccountId,
            _limit: u32,
            _offset: u32,
        ) -> CoreFuture<'_, Vec<MessageSummary>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn get_message_summary(
            &self,
            _message_id: MessageId,
        ) -> CoreFuture<'_, Option<MessageSummary>> {
            Box::pin(async { Ok(None) })
        }
        fn get_remote_id(&self, _message_id: MessageId) -> CoreFuture<'_, Option<RemoteMessageId>> {
            Box::pin(async { Ok(None) })
        }
        fn upsert_message_summary<'a>(
            &'a self,
            _summary: &'a MessageSummary,
        ) -> CoreFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn store_raw_message<'a>(
            &'a self,
            _message_id: MessageId,
            _raw_mime: &'a [u8],
        ) -> CoreFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn load_raw_message(&self, _message_id: MessageId) -> CoreFuture<'_, Option<Vec<u8>>> {
            Box::pin(async { Ok(None) })
        }
    }

    #[derive(Default)]
    struct MockSecrets {
        entries: Mutex<HashMap<(AccountId, String), String>>,
        fail_set: bool,
    }

    impl SecretStore for MockSecrets {
        fn get_secret<'a>(
            &'a self,
            _account_id: AccountId,
            _kind: &'a str,
        ) -> CoreFuture<'a, Option<SecretString>> {
            Box::pin(async { Ok(None) })
        }
        fn set_secret<'a>(
            &'a self,
            account_id: AccountId,
            kind: &'a str,
            value: &'a SecretString,
        ) -> CoreFuture<'a, ()> {
            Box::pin(async move {
                if self.fail_set {
                    return Err(CoreError::SecretStore(
                        "mock keyring unavailable".to_string(),
                    ));
                }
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
        fn delete_secret<'a>(
            &'a self,
            _account_id: AccountId,
            _kind: &'a str,
        ) -> CoreFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }

    struct StubAuthProvider {
        succeed: bool,
    }

    impl ProviderAdapter for StubAuthProvider {
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                supports_push: false,
                supports_labels: false,
            }
        }
        fn verify_auth(&self, account_id: AccountId) -> ProviderFuture<'_, ()> {
            Box::pin(async move {
                if self.succeed {
                    Ok(())
                } else {
                    Err(ProviderError::AuthenticationFailed(account_id))
                }
            })
        }
        fn list_folders(&self, _account_id: AccountId) -> ProviderFuture<'_, Vec<Folder>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn sync_incremental<'a>(
            &'a self,
            _account_id: AccountId,
            _cursor: Option<&'a SyncCursor>,
        ) -> ProviderFuture<'a, SyncDelta> {
            Box::pin(async { Err(ProviderError::Protocol("unused".to_string())) })
        }
        fn fetch_message_raw(
            &self,
            _account_id: AccountId,
            _message_id: MessageId,
        ) -> ProviderFuture<'_, Vec<u8>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn send_message<'a>(
            &'a self,
            _account_id: AccountId,
            _raw_mime: &'a [u8],
        ) -> ProviderFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
        fn apply_mutation(
            &self,
            _account_id: AccountId,
            _mutation: kaap_provider::MailMutation,
        ) -> ProviderFuture<'_, ()> {
            Box::pin(async { Ok(()) })
        }
    }

    fn test_secret() -> SecretString {
        SecretString::from(AccountId::new().to_string())
    }

    #[tokio::test]
    async fn failed_verify_auth_does_not_persist_account_or_password() -> Result<()> {
        let store = MockStore::default();
        let secrets = MockSecrets::default();
        let account_id = AccountId::new();
        let address = MailAddress::parse("user@example.org", None)?;
        let account = Account::new(account_id, "user@example.org", address, ProviderKind::Imap)?;
        let endpoint = ImapEndpoint {
            account_id,
            host: "imap.example.org".to_string(),
            port: 993,
            tls_mode: ImapTlsMode::ImplicitTls,
        };
        let password = test_secret();
        let provider = StubAuthProvider { succeed: false };

        let res = verify_and_persist_account(
            &store, &secrets, &provider, &account, &endpoint, &password, true,
        )
        .await;
        assert!(res.is_err());
        assert!(
            store
                .accounts
                .lock()
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .is_empty()
        );
        assert!(
            store
                .endpoints
                .lock()
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .is_empty()
        );
        assert!(
            secrets
                .entries
                .lock()
                .map_err(|e| anyhow::anyhow!("{e}"))?
                .is_empty()
        );
        Ok(())
    }

    #[tokio::test]
    async fn keyring_failure_deletes_newly_created_account_from_sqlite_store() -> Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kaap-cli-rollback-{nonce}"));
        std::fs::create_dir_all(&dir)?;
        let db_path = dir.join("kaap.db");
        let db_key = test_secret();
        let store = SqliteStore::open_encrypted(&db_path, &db_key)?;

        let secrets = MockSecrets {
            fail_set: true,
            ..Default::default()
        };
        let account_id = AccountId::new();
        let address = MailAddress::parse("user@example.org", None)?;
        let account = Account::new(account_id, "user@example.org", address, ProviderKind::Imap)?;
        let endpoint = ImapEndpoint {
            account_id,
            host: "imap.example.org".to_string(),
            port: 993,
            tls_mode: ImapTlsMode::ImplicitTls,
        };
        let password = test_secret();
        let provider = StubAuthProvider { succeed: true };

        let res = verify_and_persist_account(
            &store, &secrets, &provider, &account, &endpoint, &password, true,
        )
        .await;
        assert!(res.is_err());
        assert_eq!(store.list_accounts().await?, Vec::new());
        assert!(store.get_imap_endpoint(account_id).await?.is_none());

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn cli_subcommands_parse_cleanly() -> Result<()> {
        let add = Cli::try_parse_from([
            "kaap-cli",
            "account",
            "add",
            "--email",
            "test@example.org",
            "--host",
            "imap.example.org",
        ])?;
        assert!(matches!(
            add.command,
            TopCommand::Account {
                command: AccountCommand::Add(AccountAddArgs { port: 993, .. })
            }
        ));

        let create = Cli::try_parse_from(["kaap-cli", "recovery", "create", "--replace"])?;
        assert!(matches!(
            create.command,
            TopCommand::Recovery {
                command: RecoveryCommand::Create(RecoveryCreateArgs { replace: true })
            }
        ));
        let restore = Cli::try_parse_from(["kaap-cli", "recovery", "restore"])?;
        assert!(matches!(
            restore.command,
            TopCommand::Recovery {
                command: RecoveryCommand::Restore
            }
        ));
        // The recovery code is never accepted as a command-line argument.
        assert!(Cli::try_parse_from(["kaap-cli", "recovery", "restore", "ABCD"]).is_err());

        let list = Cli::try_parse_from(["kaap-cli", "list", "--limit", "10"])?;
        assert!(matches!(
            list.command,
            TopCommand::List(ListArgs { limit: 10 })
        ));
        Ok(())
    }

    #[test]
    fn formats_local_message_summary_cleanly() -> Result<()> {
        let summary = MessageSummary {
            id: MessageId::new(),
            account_id: AccountId::new(),
            folder_id: FolderId::new(),
            thread_id: None,
            from: MailAddress::parse("alice@example.org", Some("Alice".to_string()))?,
            to: vec![],
            cc: vec![],
            subject: "Quarterly report".to_string(),
            preview: String::new(),
            received_at: Timestamp::from_unix_millis(1_766_300_400_000)?,
            flags: MessageFlags {
                seen: false,
                flagged: true,
                answered: false,
                draft: false,
            },
            has_attachments: true,
        };

        let line = format_message_line(&summary);
        assert!(line.contains("[UNREAD,STAR,ATT]"));
        assert!(line.contains("Alice <alice@example.org>"));
        assert!(line.contains("Quarterly report"));
        Ok(())
    }

    #[test]
    fn formats_master_key_missing_error_clearly() {
        let err = StoreError::MasterKeyMissing {
            db_path: std::path::PathBuf::from("/tmp/kaap-profile/kaap.db"),
        };
        let rendered = format_store_open_error(&err);
        assert!(rendered.contains("/tmp/kaap-profile/kaap.db"));
        assert!(rendered.contains("keyring"));
        assert!(rendered.contains("kaap-cli recovery restore"));
        assert!(rendered.contains("recovery.key"));
        assert!(rendered.contains("together"));
        assert!(rendered.contains("Prefer moving them over deleting them"));
    }
}

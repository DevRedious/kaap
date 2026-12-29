//! Test doubles shared by the integration tests and the benchmark example.
//!
//! Profiles live in temporary folders and secrets stay in memory: nothing here
//! can reach the real profile or the system keyring.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of the helpers"
)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use kaap_core::{CoreError, CoreFuture, ExposeSecret, SecretStore, SecretString};
use kaap_desktop::backend::LinkOpener;
use kaap_domain::{
    Account, AccountId, Folder, FolderId, FolderRole, MailAddress, MessageFlags, MessageId,
    MessageSummary, ProviderKind, Timestamp,
};
use kaap_provider::{
    ImapCursor, ImapMessageId, MailMutation, ProviderAdapter, ProviderCapabilities, ProviderError,
    ProviderFuture, RemoteMessageId, SyncCursor, SyncDelta, SyncedMessage,
};

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Reception time of the newest generated message (2026-12-29 10:00 UTC).
pub const NEWEST_MILLIS: i64 = 1_798_538_400_000;

/// In-memory [`SecretStore`].
#[derive(Default)]
pub struct MemorySecrets {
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
                .map(|value| SecretString::from(value.as_str())))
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

/// Temporary profile folder, removed when dropped.
pub struct TempProfile {
    dir: PathBuf,
}

impl TempProfile {
    pub fn new(tag: &str) -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("kaap-desktop-{tag}-{}", MessageId::new()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn db_path(&self) -> PathBuf {
        self.dir.join("kaap.db")
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// [`LinkOpener`] that records addresses instead of opening them.
#[derive(Default)]
pub struct RecordingOpener {
    pub opened: Mutex<Vec<String>>,
}

impl LinkOpener for RecordingOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        self.opened
            .lock()
            .map_err(|err| err.to_string())?
            .push(url.to_string());
        Ok(())
    }
}

/// Provider scripted by the tests. It never opens a socket.
pub struct ScriptedProvider {
    pub account: AccountId,
    pub inbox: FolderId,
    pub online: AtomicBool,
    pub pending: Mutex<Vec<SyncedMessage>>,
    pub raw: Mutex<HashMap<MessageId, Vec<u8>>>,
    pub fetches: AtomicUsize,
    pub syncs: AtomicUsize,
    next_uid: AtomicUsize,
}

impl ScriptedProvider {
    pub fn new(account: AccountId, inbox: FolderId) -> Self {
        Self {
            account,
            inbox,
            online: AtomicBool::new(true),
            pending: Mutex::new(Vec::new()),
            raw: Mutex::new(HashMap::new()),
            fetches: AtomicUsize::new(0),
            syncs: AtomicUsize::new(0),
            next_uid: AtomicUsize::new(1),
        }
    }

    /// Queues `summary` for the next synchronization and serves `raw` as its body.
    pub fn deliver(&self, summary: MessageSummary, raw: &str) {
        let uid = self.next_uid.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut bodies) = self.raw.lock() {
            bodies.insert(summary.id, raw.as_bytes().to_vec());
        }
        if let Ok(mut pending) = self.pending.lock() {
            pending.push(SyncedMessage {
                remote_id: RemoteMessageId::Imap(ImapMessageId {
                    mailbox: "INBOX".to_string(),
                    uid_validity: 1,
                    uid: u32::try_from(uid).unwrap_or(u32::MAX),
                }),
                summary,
            });
        }
    }

    fn offline_error() -> ProviderError {
        ProviderError::Transport("connection refused (scripted)".to_string())
    }
}

impl ProviderAdapter for ScriptedProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_push: false,
            supports_labels: false,
        }
    }

    fn verify_auth(&self, _account_id: AccountId) -> ProviderFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn list_folders(&self, _account_id: AccountId) -> ProviderFuture<'_, Vec<Folder>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn sync_incremental<'a>(
        &'a self,
        account_id: AccountId,
        _cursor: Option<&'a SyncCursor>,
    ) -> ProviderFuture<'a, SyncDelta> {
        Box::pin(async move {
            self.syncs.fetch_add(1, Ordering::SeqCst);
            if !self.online.load(Ordering::SeqCst) {
                return Err(Self::offline_error());
            }
            let updated_messages = self
                .pending
                .lock()
                .map_or_default(|mut pending| std::mem::take(&mut *pending));
            let last_uid = u32::try_from(self.next_uid.load(Ordering::SeqCst)).unwrap_or(u32::MAX);
            let inbox = Folder::new(self.inbox, account_id, "INBOX", FolderRole::Inbox, 0, 0)
                .map_err(|err| ProviderError::Protocol(err.to_string()))?;
            Ok(SyncDelta {
                next_cursor: SyncCursor {
                    account_id,
                    folder_id: Some(self.inbox),
                    token: ImapCursor {
                        uid_validity: 1,
                        last_uid,
                    }
                    .encode(),
                },
                resynced_folders: Vec::new(),
                updated_messages,
                deleted_messages: Vec::new(),
                flag_changes: Vec::new(),
                updated_folders: vec![inbox],
            })
        })
    }

    fn fetch_message_raw(
        &self,
        _account_id: AccountId,
        message_id: MessageId,
    ) -> ProviderFuture<'_, Vec<u8>> {
        Box::pin(async move {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            if !self.online.load(Ordering::SeqCst) {
                return Err(Self::offline_error());
            }
            self.raw
                .lock()
                .ok()
                .and_then(|bodies| bodies.get(&message_id).cloned())
                .ok_or_else(|| ProviderError::NotFound(message_id.to_string()))
        })
    }

    fn send_message<'a>(
        &'a self,
        _account_id: AccountId,
        _raw_mime: &'a [u8],
    ) -> ProviderFuture<'a, ()> {
        Box::pin(async { Err(ProviderError::Protocol("not scripted".to_string())) })
    }

    fn apply_mutation(
        &self,
        _account_id: AccountId,
        _mutation: MailMutation,
    ) -> ProviderFuture<'_, ()> {
        Box::pin(async { Err(ProviderError::Protocol("not scripted".to_string())) })
    }
}

/// Account used by every test profile.
pub fn test_account(id: AccountId) -> Result<Account, Box<dyn std::error::Error>> {
    Ok(Account::new(
        id,
        "Morgan",
        MailAddress::parse("morgan@example.org", Some("Morgan".to_string()))?,
        ProviderKind::Imap,
    )?)
}

const SENDERS: [&str; 5] = [
    "Camille Roux",
    "Forge CI",
    "Atelier Nord",
    "Lea Martin",
    "Nora Petit",
];
const TOPICS: [&str; 4] = ["Planning", "Invoice", "Build report", "Mockups"];

/// Generated message number `index` (0 is the newest), one minute apart.
pub fn generated_summary(
    account: AccountId,
    folder: FolderId,
    index: u32,
) -> Result<MessageSummary, Box<dyn std::error::Error>> {
    let sender = SENDERS[index as usize % SENDERS.len()];
    let topic = TOPICS[index as usize % TOPICS.len()];
    let local_part = sender.to_lowercase().replace(' ', ".");
    Ok(MessageSummary {
        id: MessageId::new(),
        account_id: account,
        folder_id: folder,
        thread_id: None,
        from: MailAddress::parse(
            &format!("{local_part}@example.org"),
            Some(sender.to_string()),
        )?,
        to: vec![MailAddress::parse(
            "morgan@example.org",
            Some("Morgan".to_string()),
        )?],
        cc: Vec::new(),
        subject: format!("{topic} {index}"),
        preview: String::new(),
        received_at: Timestamp::from_unix_millis(NEWEST_MILLIS - i64::from(index) * 60_000)?,
        flags: MessageFlags {
            seen: !index.is_multiple_of(4),
            flagged: index.is_multiple_of(9),
            ..MessageFlags::default()
        },
        has_attachments: index.is_multiple_of(5),
    })
}

/// Raw message with a formatted body, a remote image and a link.
pub fn html_mail(subject: &str) -> String {
    format!(
        "From: Camille Roux <camille.roux@example.org>\r\n\
         To: Morgan <morgan@example.org>\r\n\
         Subject: {subject}\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body><p>Hello Morgan</p>\
         <img src=\"https://tracker.example.org/open.gif\" alt=\"\">\
         <a href=\"https://example.org/real-target\">https://bank.example.org</a>\
         </body></html>\r\n"
    )
}

/// Raw message with a plain-text body.
pub fn text_mail(subject: &str) -> String {
    format!(
        "From: Forge CI <forge.ci@example.org>\r\n\
         To: Morgan <morgan@example.org>\r\n\
         Subject: {subject}\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n\
         All checks passed.\r\n"
    )
}

//! Work done away from the interface thread: local reads, synchronization,
//! message loading and link opening.
//!
//! The interface describes what it needs as a [`Job`], the backend runs it on
//! the async runtime and answers with a [`JobResult`]. Nothing here touches a
//! view model, and no job is ever awaited on the interface thread.

use std::path::Path;
use std::sync::Arc;

use kaap_core::{
    CoreError, MailStore, MessageFilter, MessageQuery, SearchIndex, SecretStore, SyncService,
};
use kaap_domain::{Account, AccountId, Folder, FolderId, FolderRole, MessageId, MessageSummary};
use kaap_domain::{ProviderKind, Timestamp};
use kaap_provider::{ProviderAdapter, ProviderError};
use kaap_render::{EmbeddedMail, prepare_eml_embedded};
use kaap_store::{SqliteStore, StoreError, open_or_init_profile_store_at};
use kaap_ui::inbox::{Notice, PAGE_SIZE};

/// Most search hits read from the local index for one query.
pub const SEARCH_LIMIT: u32 = 500;

/// Opens an address outside the application.
pub trait LinkOpener: Send + Sync {
    /// Opens `url` in the system browser or mail handler.
    ///
    /// # Errors
    /// Returns the reason the system refused to open it.
    fn open(&self, url: &str) -> Result<(), String>;
}

/// [`LinkOpener`] backed by the default browser of the system.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemBrowser;

impl LinkOpener for SystemBrowser {
    fn open(&self, url: &str) -> Result<(), String> {
        webbrowser::open(url).map_err(|err| err.to_string())
    }
}

/// A folder with the number of unread messages it holds locally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    /// The stored folder.
    pub folder: Folder,
    /// Unread messages counted in the local store.
    pub unread: u32,
}

/// What the list column asks the local store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRequest {
    /// Request number; an answer to an older request is dropped.
    pub generation: u64,
    /// Account whose messages are listed.
    pub account: AccountId,
    /// Folder to list, or `None` to pick the inbox.
    pub folder: Option<FolderId>,
    /// Filter applied to the rows.
    pub filter: MessageFilter,
    /// Search text; empty lists the folder.
    pub query: String,
    /// Rank of the first row wanted, starting at 0.
    pub offset: u32,
}

/// One page of the list, with what surrounds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPage {
    /// Folders of the account with their unread counts.
    pub folders: Vec<FolderEntry>,
    /// Folder actually listed.
    pub folder: Option<FolderId>,
    /// Rows of the page, newest first.
    pub rows: Vec<MessageSummary>,
    /// Size of the whole result.
    pub total: u32,
    /// Rank of the first row, after clamping to the result.
    pub offset: u32,
}

/// Account found when the profile opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The configured account.
    pub account: Account,
    /// Host name of its mail server, when known.
    pub host: Option<String>,
}

/// A message body ready for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedMessage {
    /// Message it belongs to.
    pub id: MessageId,
    /// Raw bytes, kept to prepare the body again with remote content.
    pub raw: Arc<[u8]>,
    /// Body prepared by `kaap-render`.
    pub mail: EmbeddedMail,
    /// Whether `mail` was prepared with remote content allowed.
    pub allow_remote: bool,
}

/// Why a message body could not be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageFailure {
    /// The body is not on this device and the server could not be reached.
    Offline(String),
    /// The server refused the stored credentials.
    Authentication,
    /// The message no longer exists on the server.
    Gone,
    /// The message could not be parsed.
    Unreadable,
    /// Anything else.
    Other(String),
}

/// Why a synchronization failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncFailure {
    /// The server could not be reached.
    Unreachable(String),
    /// The server refused the stored credentials.
    Authentication(String),
    /// Anything else.
    Other(String),
}

/// Work the interface asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// Find the configured account.
    Start,
    /// Read a page of the message list.
    LoadList(ListRequest),
    /// Load and prepare the body of a message, fetching it once if needed.
    LoadMessage {
        /// Request number.
        generation: u64,
        /// Account of the message.
        account: AccountId,
        /// Message to load.
        id: MessageId,
    },
    /// Prepare an already loaded body again.
    Prepare {
        /// Request number.
        generation: u64,
        /// Message the bytes belong to.
        id: MessageId,
        /// Raw message bytes.
        raw: Arc<[u8]>,
        /// Whether remote content is allowed.
        allow_remote: bool,
    },
    /// Synchronize the account with its server.
    Sync(AccountId),
    /// Open a confirmed link outside the application.
    OpenLink(String),
}

/// Answer to a [`Job`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobResult {
    /// Answer to [`Job::Start`]: the account, or `None` when none is configured.
    Started(Result<Option<Started>, String>),
    /// Answer to [`Job::LoadList`].
    List {
        /// Request number of the job.
        generation: u64,
        /// The page, or the storage error text.
        outcome: Result<ListPage, String>,
    },
    /// Answer to [`Job::LoadMessage`] and [`Job::Prepare`].
    Message {
        /// Request number of the job.
        generation: u64,
        /// The prepared body, or why it is missing.
        outcome: Result<LoadedMessage, MessageFailure>,
    },
    /// Answer to [`Job::Sync`]: the completion time, or the failure.
    Synced(Result<Timestamp, SyncFailure>),
    /// Answer to [`Job::OpenLink`].
    LinkOpened(Result<(), String>),
}

/// Services behind the inbox, shared with the async runtime.
#[derive(Clone)]
pub struct Backend {
    store: Arc<dyn MailStore>,
    query: Arc<dyn MessageQuery>,
    search: Arc<dyn SearchIndex>,
    provider: Arc<dyn ProviderAdapter>,
    opener: Arc<dyn LinkOpener>,
}

impl Backend {
    /// Assembles the backend from an opened store, a provider and a link opener.
    #[must_use]
    pub fn new(
        store: Arc<SqliteStore>,
        provider: Arc<dyn ProviderAdapter>,
        opener: Arc<dyn LinkOpener>,
    ) -> Self {
        Self {
            store: store.clone(),
            query: store.clone(),
            search: store,
            provider,
            opener,
        }
    }

    /// Opens the encrypted profile at `db_path` and assembles the backend.
    ///
    /// `provider` builds the mail provider once the store is open.
    ///
    /// # Errors
    /// Returns a [`Notice`] explaining, in the reader's words, why the profile
    /// cannot be opened.
    pub async fn open(
        db_path: &Path,
        secrets: &dyn SecretStore,
        opener: Arc<dyn LinkOpener>,
        provider: impl FnOnce(Arc<SqliteStore>) -> Arc<dyn ProviderAdapter>,
    ) -> Result<Self, Notice> {
        match open_or_init_profile_store_at(db_path, secrets).await {
            Ok(store) => {
                let store = Arc::new(store);
                let provider = provider(Arc::clone(&store));
                Ok(Self::new(store, provider, opener))
            }
            Err(StoreError::MasterKeyMissing { db_path }) => Err(Notice {
                title: "Base locale verrouillée".to_string(),
                text: "La clé de la base chiffrée est absente du trousseau du système. \
                       Déverrouille le trousseau puis relance KAAP, ou restaure la clé avec ton \
                       code de récupération. La restauration depuis l'application arrive avec \
                       l'écran d'accueil ; en attendant, elle se fait en ligne de commande."
                    .to_string(),
                detail: Some(format!("kaap-cli recovery restore\n{}", db_path.display())),
            }),
            Err(other) => Err(Notice {
                title: "Profil local inaccessible".to_string(),
                text: "KAAP n'a pas pu ouvrir sa base chiffrée. Rien n'a été modifié.".to_string(),
                detail: Some(other.to_string()),
            }),
        }
    }

    /// Runs one job to completion.
    pub async fn run(&self, job: Job) -> JobResult {
        match job {
            Job::Start => JobResult::Started(self.start().await.map_err(|err| err.to_string())),
            Job::LoadList(request) => JobResult::List {
                generation: request.generation,
                outcome: self.list(&request).await.map_err(|err| err.to_string()),
            },
            Job::LoadMessage {
                generation,
                account,
                id,
            } => JobResult::Message {
                generation,
                outcome: self.load_message(account, id).await,
            },
            Job::Prepare {
                generation,
                id,
                raw,
                allow_remote,
            } => JobResult::Message {
                generation,
                outcome: prepare(id, raw, allow_remote).await,
            },
            Job::Sync(account) => JobResult::Synced(self.sync(account).await),
            Job::OpenLink(url) => {
                let opener = Arc::clone(&self.opener);
                let outcome = tokio::task::spawn_blocking(move || opener.open(&url))
                    .await
                    .unwrap_or_else(|err| Err(err.to_string()));
                JobResult::LinkOpened(outcome)
            }
        }
    }

    async fn start(&self) -> Result<Option<Started>, CoreError> {
        let accounts = self.store.list_accounts().await?;
        let Some(account) = accounts
            .into_iter()
            .find(|account| account.provider() == ProviderKind::Imap)
        else {
            return Ok(None);
        };
        let host = self
            .store
            .get_imap_endpoint(account.id())
            .await?
            .map(|endpoint| endpoint.host);
        Ok(Some(Started { account, host }))
    }

    async fn list(&self, request: &ListRequest) -> Result<ListPage, CoreError> {
        let mut folders = Vec::new();
        for folder in self.store.list_folders(request.account).await? {
            let unread = self
                .query
                .count_folder_messages(folder.id(), MessageFilter::Unread)
                .await?;
            folders.push(FolderEntry { folder, unread });
        }
        let folder = request
            .folder
            .filter(|id| folders.iter().any(|entry| entry.folder.id() == *id))
            .or_else(|| {
                folders
                    .iter()
                    .find(|entry| entry.folder.role() == FolderRole::Inbox)
                    .or_else(|| folders.first())
                    .map(|entry| entry.folder.id())
            });

        let query = request.query.trim();
        if !query.is_empty() {
            let ids = self
                .search
                .search(request.account, query, SEARCH_LIMIT)
                .await?;
            let mut hits = Vec::with_capacity(ids.len());
            for id in ids {
                if let Some(summary) = self.store.get_message_summary(id).await?
                    && matches_filter(&summary, request.filter)
                {
                    hits.push(summary);
                }
            }
            let total = u32::try_from(hits.len()).unwrap_or(u32::MAX);
            let offset = clamp_offset(request.offset, total);
            let rows = hits
                .into_iter()
                .skip(offset as usize)
                .take(PAGE_SIZE as usize)
                .collect();
            return Ok(ListPage {
                folders,
                folder,
                rows,
                total,
                offset,
            });
        }

        let Some(folder_id) = folder else {
            return Ok(ListPage {
                folders,
                folder: None,
                rows: Vec::new(),
                total: 0,
                offset: 0,
            });
        };
        let total = self
            .query
            .count_folder_messages(folder_id, request.filter)
            .await?;
        let offset = clamp_offset(request.offset, total);
        let rows = self
            .query
            .list_folder_messages(folder_id, request.filter, PAGE_SIZE, offset)
            .await?;
        Ok(ListPage {
            folders,
            folder,
            rows,
            total,
            offset,
        })
    }

    async fn load_message(
        &self,
        account: AccountId,
        id: MessageId,
    ) -> Result<LoadedMessage, MessageFailure> {
        let stored = self
            .store
            .load_raw_message(id)
            .await
            .map_err(|err| MessageFailure::Other(err.to_string()))?;
        let raw =
            if let Some(raw) = stored {
                raw
            } else {
                let fetched = self.provider.fetch_message_raw(account, id).await.map_err(
                    |err| match err {
                        ProviderError::Transport(detail) => MessageFailure::Offline(detail),
                        ProviderError::AuthenticationFailed(_) => MessageFailure::Authentication,
                        ProviderError::NotFound(_) => MessageFailure::Gone,
                        other => MessageFailure::Other(other.to_string()),
                    },
                )?;
                self.store
                    .store_raw_message(id, &fetched)
                    .await
                    .map_err(|err| MessageFailure::Other(err.to_string()))?;
                fetched
            };
        prepare(id, Arc::from(raw), false).await
    }

    async fn sync(&self, account: AccountId) -> Result<Timestamp, SyncFailure> {
        let service = SyncService::new(Arc::clone(&self.store), Arc::clone(&self.provider));
        match service.sync_account(account).await {
            Ok(_) => Timestamp::from_unix_millis(chrono::Utc::now().timestamp_millis())
                .map_err(|err| SyncFailure::Other(err.to_string())),
            Err(CoreError::Provider(ProviderError::Transport(detail))) => {
                Err(SyncFailure::Unreachable(detail))
            }
            Err(CoreError::Provider(err @ ProviderError::AuthenticationFailed(_))) => {
                Err(SyncFailure::Authentication(err.to_string()))
            }
            Err(other) => Err(SyncFailure::Other(other.to_string())),
        }
    }
}

/// Parses and sanitizes a message off the interface thread.
async fn prepare(
    id: MessageId,
    raw: Arc<[u8]>,
    allow_remote: bool,
) -> Result<LoadedMessage, MessageFailure> {
    let bytes = Arc::clone(&raw);
    let mail = tokio::task::spawn_blocking(move || prepare_eml_embedded(&bytes, allow_remote))
        .await
        .map_err(|err| MessageFailure::Other(err.to_string()))?
        .map_err(|_| MessageFailure::Unreadable)?;
    Ok(LoadedMessage {
        id,
        raw,
        mail,
        allow_remote,
    })
}

const fn matches_filter(summary: &MessageSummary, filter: MessageFilter) -> bool {
    match filter {
        MessageFilter::All => true,
        MessageFilter::Unread => !summary.flags.seen,
        MessageFilter::WithAttachments => summary.has_attachments,
    }
}

/// Brings an offset back inside a result of `total` rows, on a page boundary.
const fn clamp_offset(offset: u32, total: u32) -> u32 {
    if total == 0 {
        0
    } else if offset >= total {
        ((total - 1) / PAGE_SIZE) * PAGE_SIZE
    } else {
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_stay_inside_the_result() {
        assert_eq!(clamp_offset(0, 0), 0);
        assert_eq!(clamp_offset(50, 0), 0);
        assert_eq!(clamp_offset(50, 120), 50);
        assert_eq!(clamp_offset(150, 120), 100);
        assert_eq!(clamp_offset(100, 100), 50);
        assert_eq!(clamp_offset(5000, 5000), 4950);
    }
}

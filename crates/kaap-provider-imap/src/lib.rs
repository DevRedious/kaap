//! `IMAP` provider adapter for KAAP over `IMAPS` and `STARTTLS` using `rustls`.
//!
//! Role:
//! Implements [`kaap_provider::ProviderAdapter`] using `async-imap`, `tokio-rustls`,
//! and `rustls-platform-verifier` (zero OpenSSL, zero plaintext sessions), reading
//! credentials from [`kaap_core::SecretStore`] and endpoint metadata from
//! [`kaap_core::MailStore`].
//!
//! Allowed dependencies:
//! `async-imap`, `base64`, `chrono`, `futures-util`, `imap-proto`, `kaap-core`,
//! `kaap-domain`, `kaap-provider`, `rustls`, `rustls-pki-types`,
//! `rustls-platform-verifier`, `thiserror`, `tokio`, `tokio-rustls`, `tracing`.
//!
//! Forbidden imports:
//! Must never import storage crates (`kaap-store`, `rusqlite`), OS keyring
//! implementations (`kaap-secrets`, `keyring`), OpenSSL, or UI crates (`kaap-ui`, `dioxus`, `blitz-*`).

pub mod mapping;

use std::fmt;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use async_imap::error::Error as ImapLibError;
use async_imap::types::Flag;
use async_imap::{Client, Session};
use futures_util::TryStreamExt;
use kaap_core::{ExposeSecret, MailStore, SecretStore};
use kaap_domain::{AccountId, Folder, FolderId, MessageId};
use kaap_provider::{
    ImapCursor, ImapEndpoint, ImapTlsMode, MailMutation, ProviderAdapter, ProviderCapabilities,
    ProviderError, ProviderFuture, RemoteMessageId, SyncCursor, SyncDelta, SyncedMessage,
};
use rustls::ClientConfig;
use rustls_pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::mapping::{FetchedMessageParts, map_fetch_parts_to_summary, map_special_use_role};
use kaap_domain::MessageFlags;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const INITIAL_SYNC_LIMIT: u32 = 200;
const IMAP_PASSWORD_KIND: &str = "imap_password";
const FETCH_SUMMARY_QUERY: &str = "(UID FLAGS INTERNALDATE ENVELOPE BODYSTRUCTURE)";

/// Wrapper around either a raw TCP socket (pre-`STARTTLS` upgrade only) or a verified `TLS` stream.
enum ImapStreamTransport {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl fmt::Debug for ImapStreamTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(_) => f.write_str("ImapStreamTransport::Plain"),
            Self::Tls(_) => f.write_str("ImapStreamTransport::Tls"),
        }
    }
}

impl AsyncRead for ImapStreamTransport {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ImapStreamTransport {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_shutdown(cx),
        }
    }
}

/// Real `IMAP` adapter over `rustls` (`IMAPS` / mandatory `STARTTLS`).
pub struct ImapProvider {
    store: Arc<dyn MailStore>,
    secrets: Arc<dyn SecretStore>,
    timeout: Duration,
}

struct InboxFetchParams<'a> {
    account_id: AccountId,
    folder_id: FolderId,
    mailbox: &'a async_imap::types::Mailbox,
    uid_validity: u32,
    is_full_resync: bool,
    previous_last_uid: u32,
}

impl ImapProvider {
    /// Creates an IMAP provider backed by `store` (accounts/endpoints) and `secrets` (app passwords).
    #[must_use]
    pub fn new(store: Arc<dyn MailStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            store,
            secrets,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Overrides the per-operation network timeout (defaults to 30 seconds).
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn with_timeout_fut<T, F>(&self, op_name: &str, fut: F) -> Result<T, ProviderError>
    where
        F: std::future::Future<Output = Result<T, ProviderError>>,
    {
        tokio::time::timeout(self.timeout, fut)
            .await
            .map_err(|_| ProviderError::Transport(format!("IMAP operation timed out: {op_name}")))?
    }

    async fn connect_authenticated(
        &self,
        account_id: AccountId,
    ) -> Result<Session<ImapStreamTransport>, ProviderError> {
        let account = self
            .store
            .get_account(account_id)
            .await
            .map_err(|err| ProviderError::Transport(err.to_string()))?
            .ok_or_else(|| ProviderError::NotFound(format!("account {account_id}")))?;
        let endpoint = self
            .store
            .get_imap_endpoint(account_id)
            .await
            .map_err(|err| ProviderError::Transport(err.to_string()))?
            .ok_or_else(|| {
                ProviderError::NotFound(format!("IMAP endpoint for account {account_id}"))
            })?;
        let password = self
            .secrets
            .get_secret(account_id, IMAP_PASSWORD_KIND)
            .await
            .map_err(|err| ProviderError::Transport(err.to_string()))?
            .ok_or(ProviderError::AuthenticationFailed(account_id))?;

        let tls_config = build_rustls_config()?;
        let connector = TlsConnector::from(Arc::new(tls_config));
        let server_name = ServerName::try_from(endpoint.host.clone()).map_err(|err| {
            ProviderError::Protocol(format!("invalid IMAP hostname '{}': {err}", endpoint.host))
        })?;

        let client = self
            .negotiate_tls_client(&endpoint, connector, server_name)
            .await?;

        let username = account.address().as_str();
        tracing::debug!(
            host = %endpoint.host,
            port = endpoint.port,
            tls = %endpoint.tls_mode,
            "authenticating IMAP session"
        );

        let login_result = self
            .with_timeout_fut("login", async {
                match client.login(username, password.expose_secret()).await {
                    Ok(session) => Ok(session),
                    Err((err, _client)) => Err(map_login_error(account_id, &err)),
                }
            })
            .await?;

        Ok(login_result)
    }

    async fn negotiate_tls_client(
        &self,
        endpoint: &ImapEndpoint,
        connector: TlsConnector,
        server_name: ServerName<'static>,
    ) -> Result<Client<ImapStreamTransport>, ProviderError> {
        let tcp = self
            .with_timeout_fut("tcp_connect", async {
                TcpStream::connect((endpoint.host.as_str(), endpoint.port))
                    .await
                    .map_err(|err| {
                        ProviderError::Transport(format!(
                            "failed to connect to {}:{}: {err}",
                            endpoint.host, endpoint.port
                        ))
                    })
            })
            .await?;

        match endpoint.tls_mode {
            ImapTlsMode::ImplicitTls => {
                let tls_stream = self
                    .with_timeout_fut("tls_handshake", async {
                        connector.connect(server_name, tcp).await.map_err(|err| {
                            ProviderError::Transport(format!("TLS handshake failed: {err}"))
                        })
                    })
                    .await?;
                let mut client = Client::new(ImapStreamTransport::Tls(Box::new(tls_stream)));
                self.read_greeting(&mut client).await?;
                Ok(client)
            }
            ImapTlsMode::StartTls => {
                let mut client = Client::new(ImapStreamTransport::Plain(tcp));
                self.read_greeting(&mut client).await?;

                self.with_timeout_fut("starttls", async {
                    client
                        .run_command_and_check_ok("STARTTLS", None)
                        .await
                        .map_err(|err| map_imap_error("STARTTLS rejected", &err))
                })
                .await?;

                let ImapStreamTransport::Plain(plain_tcp) = client.into_inner() else {
                    return Err(ProviderError::Protocol(
                        "internal transport error during STARTTLS upgrade".to_string(),
                    ));
                };

                let tls_stream = self
                    .with_timeout_fut("starttls_handshake", async {
                        connector
                            .connect(server_name, plain_tcp)
                            .await
                            .map_err(|err| {
                                ProviderError::Transport(format!(
                                    "STARTTLS handshake failed: {err}"
                                ))
                            })
                    })
                    .await?;
                Ok(Client::new(ImapStreamTransport::Tls(Box::new(tls_stream))))
            }
        }
    }

    async fn read_greeting(
        &self,
        client: &mut Client<ImapStreamTransport>,
    ) -> Result<(), ProviderError> {
        self.with_timeout_fut("server_greeting", async {
            let greeting = client.read_response().await.map_err(|err| {
                ProviderError::Transport(format!("failed reading server greeting: {err}"))
            })?;
            if greeting.is_none() {
                return Err(ProviderError::Transport(
                    "IMAP server closed connection before greeting".to_string(),
                ));
            }
            Ok(())
        })
        .await
    }

    async fn fetch_inbox_delta_entries(
        &self,
        session: &mut Session<ImapStreamTransport>,
        params: &InboxFetchParams<'_>,
    ) -> Result<(Vec<SyncedMessage>, u32), ProviderError> {
        let mut fetched_messages = Vec::new();
        let mut max_uid = params.previous_last_uid;

        if params.mailbox.exists == 0 {
            return Ok((fetched_messages, max_uid));
        }

        let fetches: Vec<async_imap::types::Fetch> = if params.is_full_resync {
            let start_seq = params
                .mailbox
                .exists
                .saturating_sub(INITIAL_SYNC_LIMIT - 1)
                .max(1);
            let seq_set = format!("{start_seq}:*");
            self.with_timeout_fut("fetch_initial", async {
                let stream = session
                    .fetch(&seq_set, FETCH_SUMMARY_QUERY)
                    .await
                    .map_err(|err| map_imap_error("IMAP FETCH failed", &err))?;
                stream
                    .try_collect()
                    .await
                    .map_err(|err| map_imap_error("IMAP FETCH stream failed", &err))
            })
            .await?
        } else {
            let min_uid = params.previous_last_uid.saturating_add(1);
            let has_new = params.mailbox.uid_next.is_none_or(|next| next > min_uid);
            if has_new {
                let uid_set = format!("{min_uid}:*");
                self.with_timeout_fut("uid_fetch", async {
                    let stream = session
                        .uid_fetch(&uid_set, FETCH_SUMMARY_QUERY)
                        .await
                        .map_err(|err| map_imap_error("IMAP UID FETCH failed", &err))?;
                    stream
                        .try_collect()
                        .await
                        .map_err(|err| map_imap_error("IMAP UID FETCH stream failed", &err))
                })
                .await?
            } else {
                Vec::new()
            }
        };

        for fetch in fetches {
            let Some(uid) = fetch.uid else {
                continue;
            };
            if !params.is_full_resync && uid <= params.previous_last_uid {
                continue;
            }
            let Some(envelope) = fetch.envelope() else {
                let _ = session.logout().await;
                return Err(ProviderError::Protocol(
                    "FETCH response missing ENVELOPE".to_string(),
                ));
            };
            let flags = map_async_imap_flags(fetch.flags());
            let internal_date_unix_millis =
                fetch.internal_date().map(|dt| dt.timestamp_millis().max(0));
            let mapped = map_fetch_parts_to_summary(&FetchedMessageParts {
                account_id: params.account_id,
                folder_id: params.folder_id,
                mailbox_name: "INBOX",
                uid_validity: params.uid_validity,
                uid,
                flags,
                internal_date_unix_millis,
                envelope,
                body_structure: fetch.bodystructure(),
            })?;
            max_uid = max_uid.max(uid);
            fetched_messages.push(mapped);
        }

        Ok((fetched_messages, max_uid))
    }

    async fn resolve_inbox_folder(&self, account_id: AccountId) -> Result<FolderId, ProviderError> {
        let existing = self
            .store
            .list_folders(account_id)
            .await
            .map_err(|err| ProviderError::Transport(err.to_string()))?;
        if let Some(inbox) = existing
            .iter()
            .find(|folder| folder.name().eq_ignore_ascii_case("INBOX"))
        {
            return Ok(inbox.id());
        }
        Ok(FolderId::new())
    }
}

fn build_rustls_config() -> Result<ClientConfig, ProviderError> {
    // Use ring intentionally so KAAP avoids C/CMake build requirements from aws-lc-rs while
    // keeping a pure-Rust/minimal TLS stack without OpenSSL.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| ProviderError::Protocol(format!("TLS protocol setup failed: {err}")))?
        .with_platform_verifier()
        .map_err(|err| ProviderError::Protocol(format!("platform TLS verifier failed: {err}")))?
        .with_no_client_auth()
        .pipe(Ok)
}

trait PipeExt: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> PipeExt for T {}

fn map_login_error(account_id: AccountId, err: &ImapLibError) -> ProviderError {
    match err {
        ImapLibError::No(_) => ProviderError::AuthenticationFailed(account_id),
        _ => map_imap_error("IMAP login failed", err),
    }
}

fn map_imap_error(context: &str, err: &ImapLibError) -> ProviderError {
    match err {
        ImapLibError::Io(_) | ImapLibError::ConnectionLost => {
            ProviderError::Transport(format!("{context}: {err}"))
        }
        ImapLibError::No(_) | ImapLibError::Bad(_) | ImapLibError::Parse(_) => {
            ProviderError::Protocol(format!("{context}: {err}"))
        }
        _ => ProviderError::Protocol(format!("{context}: {err}")),
    }
}

impl ProviderAdapter for ImapProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_push: true,
            supports_labels: false,
        }
    }

    fn verify_auth(&self, account_id: AccountId) -> ProviderFuture<'_, ()> {
        Box::pin(async move {
            let mut session = self.connect_authenticated(account_id).await?;
            let _ = self
                .with_timeout_fut("logout", async {
                    session
                        .logout()
                        .await
                        .map_err(|err| map_imap_error("IMAP logout failed", &err))
                })
                .await;
            Ok(())
        })
    }

    fn list_folders(&self, account_id: AccountId) -> ProviderFuture<'_, Vec<Folder>> {
        Box::pin(async move {
            let mut session = self.connect_authenticated(account_id).await?;
            let names: Vec<async_imap::types::Name> = self
                .with_timeout_fut("list_folders", async {
                    let stream = session
                        .list(Some(""), Some("*"))
                        .await
                        .map_err(|err| map_imap_error("IMAP LIST failed", &err))?;
                    stream
                        .try_collect()
                        .await
                        .map_err(|err| map_imap_error("IMAP LIST stream failed", &err))
                })
                .await?;

            let _ = self
                .with_timeout_fut("logout", async {
                    session
                        .logout()
                        .await
                        .map_err(|err| map_imap_error("IMAP logout failed", &err))
                })
                .await;

            let mut out = Vec::with_capacity(names.len());
            for entry in names {
                let role = map_special_use_role(entry.attributes(), entry.name());
                let folder = Folder::new(FolderId::new(), account_id, entry.name(), role, 0, 0)
                    .map_err(|err| ProviderError::Protocol(err.to_string()))?;
                out.push(folder);
            }
            Ok(out)
        })
    }

    fn sync_incremental<'a>(
        &'a self,
        account_id: AccountId,
        cursor: Option<&'a SyncCursor>,
    ) -> ProviderFuture<'a, SyncDelta> {
        Box::pin(async move {
            let folder_id = match cursor.and_then(|c| c.folder_id) {
                Some(id) => id,
                None => self.resolve_inbox_folder(account_id).await?,
            };
            let decoded_cursor = match cursor {
                Some(c) => Some(ImapCursor::decode(&c.token)?),
                None => None,
            };

            let mut session = self.connect_authenticated(account_id).await?;
            let mailbox = self
                .with_timeout_fut("select_inbox", async {
                    session
                        .select("INBOX")
                        .await
                        .map_err(|err| map_imap_error("IMAP SELECT INBOX failed", &err))
                })
                .await?;

            let uid_validity = mailbox.uid_validity.ok_or_else(|| {
                ProviderError::Protocol(
                    "IMAP server did not report UIDVALIDITY for INBOX".to_string(),
                )
            })?;

            let is_full_resync =
                decoded_cursor.is_none_or(|prev| prev.needs_full_resync(uid_validity));
            let previous_last_uid = if is_full_resync {
                0
            } else {
                decoded_cursor.map_or(0, |c| c.last_uid)
            };

            let fetch_params = InboxFetchParams {
                account_id,
                folder_id,
                mailbox: &mailbox,
                uid_validity,
                is_full_resync,
                previous_last_uid,
            };
            let (fetched_messages, max_uid) = self
                .fetch_inbox_delta_entries(&mut session, &fetch_params)
                .await?;

            let _ = self
                .with_timeout_fut("logout", async {
                    session
                        .logout()
                        .await
                        .map_err(|err| map_imap_error("IMAP logout failed", &err))
                })
                .await;

            let inbox_folder = Folder::new(
                folder_id,
                account_id,
                "INBOX",
                kaap_domain::FolderRole::Inbox,
                0,
                mailbox.exists,
            )
            .map_err(|err| ProviderError::Protocol(err.to_string()))?;

            let next_cursor = SyncCursor {
                account_id,
                folder_id: Some(folder_id),
                token: ImapCursor {
                    uid_validity,
                    last_uid: max_uid,
                }
                .encode(),
            };

            let resynced_folders = if is_full_resync && decoded_cursor.is_some() {
                vec![folder_id]
            } else {
                Vec::new()
            };

            Ok(SyncDelta {
                next_cursor,
                resynced_folders,
                updated_messages: fetched_messages,
                deleted_messages: Vec::new(),
                flag_changes: Vec::new(),
                updated_folders: vec![inbox_folder],
            })
        })
    }

    fn fetch_message_raw(
        &self,
        account_id: AccountId,
        message_id: MessageId,
    ) -> ProviderFuture<'_, Vec<u8>> {
        Box::pin(async move {
            let Some(RemoteMessageId::Imap(imap_id)) =
                self.store
                    .get_remote_id(message_id)
                    .await
                    .map_err(|err| ProviderError::Transport(err.to_string()))?
            else {
                return Err(ProviderError::NotFound(format!(
                    "no IMAP identity stored for message {message_id}"
                )));
            };

            let mut session = self.connect_authenticated(account_id).await?;
            let mailbox = self
                .with_timeout_fut("select_mailbox", async {
                    session
                        .select(&imap_id.mailbox)
                        .await
                        .map_err(|err| map_imap_error("IMAP SELECT failed", &err))
                })
                .await?;
            if mailbox.uid_validity != Some(imap_id.uid_validity) {
                let _ = session.logout().await;
                return Err(ProviderError::NotFound(format!(
                    "mailbox {} UIDVALIDITY changed",
                    imap_id.mailbox
                )));
            }

            let uid_arg = imap_id.uid.to_string();
            let fetches: Vec<async_imap::types::Fetch> = self
                .with_timeout_fut("uid_fetch_raw", async {
                    let stream = session
                        .uid_fetch(&uid_arg, "BODY.PEEK[]")
                        .await
                        .map_err(|err| map_imap_error("IMAP UID FETCH raw failed", &err))?;
                    stream
                        .try_collect()
                        .await
                        .map_err(|err| map_imap_error("IMAP UID FETCH raw stream failed", &err))
                })
                .await?;

            let _ = self
                .with_timeout_fut("logout", async {
                    session
                        .logout()
                        .await
                        .map_err(|err| map_imap_error("IMAP logout failed", &err))
                })
                .await;

            fetches
                .first()
                .and_then(async_imap::types::Fetch::body)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| {
                    ProviderError::NotFound(format!("message UID {} missing body", imap_id.uid))
                })
        })
    }

    fn send_message<'a>(
        &'a self,
        _account_id: AccountId,
        _raw_mime: &'a [u8],
    ) -> ProviderFuture<'a, ()> {
        Box::pin(async {
            Err(ProviderError::Protocol(
                "outbound sending requires an SMTP adapter".to_string(),
            ))
        })
    }

    fn apply_mutation(
        &self,
        account_id: AccountId,
        mutation: MailMutation,
    ) -> ProviderFuture<'_, ()> {
        Box::pin(async move {
            let msg_id = mutation.message_id();
            let Some(RemoteMessageId::Imap(imap_id)) = self
                .store
                .get_remote_id(msg_id)
                .await
                .map_err(|err| ProviderError::Transport(err.to_string()))?
            else {
                return Err(ProviderError::NotFound(format!(
                    "no IMAP identity stored for message {msg_id}"
                )));
            };

            let mut session = self.connect_authenticated(account_id).await?;
            let mailbox = self
                .with_timeout_fut("select_mailbox", async {
                    session
                        .select(&imap_id.mailbox)
                        .await
                        .map_err(|err| map_imap_error("IMAP SELECT failed", &err))
                })
                .await?;
            if mailbox.uid_validity != Some(imap_id.uid_validity) {
                let _ = session.logout().await;
                return Err(ProviderError::NotFound(format!(
                    "mailbox {} UIDVALIDITY changed",
                    imap_id.mailbox
                )));
            }

            let uid_arg = imap_id.uid.to_string();
            execute_uid_mutation(
                self.store.as_ref(),
                &mut session,
                account_id,
                &uid_arg,
                mutation,
                self.timeout,
            )
            .await?;

            let _ = self
                .with_timeout_fut("logout", async {
                    session
                        .logout()
                        .await
                        .map_err(|err| map_imap_error("IMAP logout failed", &err))
                })
                .await;
            Ok(())
        })
    }
}

async fn execute_uid_mutation(
    store: &dyn MailStore,
    session: &mut Session<ImapStreamTransport>,
    account_id: AccountId,
    uid_arg: &str,
    mutation: MailMutation,
    timeout: Duration,
) -> Result<(), ProviderError> {
    match mutation {
        MailMutation::MarkSeen(_) => {
            run_uid_store(session, uid_arg, "+FLAGS.SILENT (\\Seen)", timeout).await
        }
        MailMutation::MarkUnseen(_) => {
            run_uid_store(session, uid_arg, "-FLAGS.SILENT (\\Seen)", timeout).await
        }
        MailMutation::Flag(_) => {
            run_uid_store(session, uid_arg, "+FLAGS.SILENT (\\Flagged)", timeout).await
        }
        MailMutation::Unflag(_) => {
            run_uid_store(session, uid_arg, "-FLAGS.SILENT (\\Flagged)", timeout).await
        }
        MailMutation::Move { to, .. } => {
            let folders = store
                .list_folders(account_id)
                .await
                .map_err(|err| ProviderError::Transport(err.to_string()))?;
            let target = folders
                .iter()
                .find(|f| f.id() == to)
                .ok_or_else(|| ProviderError::NotFound(format!("destination folder {to}")))?;
            tokio::time::timeout(timeout, session.uid_mv(uid_arg, target.name()))
                .await
                .map_err(|_| ProviderError::Transport("IMAP UID MOVE timed out".to_string()))?
                .map_err(|err| map_imap_error("IMAP UID MOVE failed", &err))?;
            Ok(())
        }
        MailMutation::Delete(_) => {
            run_uid_store(session, uid_arg, "+FLAGS.SILENT (\\Deleted)", timeout).await?;
            tokio::time::timeout(timeout, async {
                let stream = session
                    .expunge()
                    .await
                    .map_err(|err| map_imap_error("IMAP EXPUNGE failed", &err))?;
                let _: Vec<u32> = stream
                    .try_collect()
                    .await
                    .map_err(|err| map_imap_error("IMAP EXPUNGE stream failed", &err))?;
                Ok::<(), ProviderError>(())
            })
            .await
            .map_err(|_| ProviderError::Transport("IMAP EXPUNGE timed out".to_string()))?
        }
    }
}

async fn run_uid_store(
    session: &mut Session<ImapStreamTransport>,
    uid_set: &str,
    query: &str,
    timeout: Duration,
) -> Result<(), ProviderError> {
    tokio::time::timeout(timeout, async {
        let stream = session
            .uid_store(uid_set, query)
            .await
            .map_err(|err| map_imap_error("IMAP UID STORE failed", &err))?;
        let _: Vec<_> = stream
            .try_collect()
            .await
            .map_err(|err| map_imap_error("IMAP UID STORE stream failed", &err))?;
        Ok(())
    })
    .await
    .map_err(|_| ProviderError::Transport("IMAP UID STORE timed out".to_string()))?
}

fn map_async_imap_flags<'a>(flags: impl Iterator<Item = Flag<'a>>) -> MessageFlags {
    let mut out = MessageFlags::default();
    for flag in flags {
        match flag {
            Flag::Seen => out.seen = true,
            Flag::Answered => out.answered = true,
            Flag::Flagged => out.flagged = true,
            Flag::Draft => out.draft = true,
            Flag::Deleted | Flag::Recent | Flag::MayCreate | Flag::Custom(_) => {}
        }
    }
    out
}

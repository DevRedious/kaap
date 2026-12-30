//! Desktop binary entry point for KAAP using Dioxus Native.
//!
//! Role:
//! Initializes tracing, builds the async runtime, wires the OS keyring, the
//! encrypted profile and the IMAP provider into `kaap_desktop`, then opens the
//! window. Everything else lives in the library of this crate.
//!
//! Allowed dependencies:
//! `anyhow`, `kaap-core`, `kaap-desktop`, `kaap-provider`, `kaap-provider-imap`,
//! `kaap-secrets`, `kaap-store`, `tokio`, `tracing`, `tracing-subscriber`.
//!
//! Forbidden imports:
//! Must not contain business domain rules or direct SQLite/MIME logic; those
//! belong in `kaap-domain`, `kaap-core`, `kaap-store`, and `kaap-render`.

use std::sync::{Arc, Mutex};

use anyhow::Context as _;
use kaap_core::SecretStore;
use kaap_desktop::app::{AppContext, Opening};
use kaap_desktop::backend::{Backend, SystemBrowser};
use kaap_desktop::logging;
use kaap_desktop::net::RemoteGate;
use kaap_desktop::shell;
use kaap_provider::ProviderAdapter;
use kaap_provider_imap::ImapProvider;
use kaap_secrets::KeyringSecretStore;
use kaap_store::default_profile_db_path;
use tracing::info;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(logging::filter(std::env::var("RUST_LOG").ok().as_deref()))
        .try_init()
        .map_err(|err| anyhow::anyhow!("failed to initialize tracing subscriber: {err}"))?;
    info!("Starting KAAP desktop shell");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to start the async runtime")?;
    let _guard = runtime.enter();

    let db_path = default_profile_db_path().context("failed to resolve the profile path")?;
    let secrets: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::default());
    let opening: Opening = Box::pin(async move {
        let provider_secrets = Arc::clone(&secrets);
        Backend::open(
            &db_path,
            secrets.as_ref(),
            Arc::new(SystemBrowser),
            move |store| {
                Arc::new(ImapProvider::new(store, provider_secrets)) as Arc<dyn ProviderAdapter>
            },
        )
        .await
    });

    let (link_sender, link_receiver) = tokio::sync::mpsc::unbounded_channel();
    let context = AppContext {
        runtime: runtime.handle().clone(),
        gate: Arc::new(RemoteGate::default()),
        opening: Arc::new(Mutex::new(Some(opening))),
        links: Arc::new(Mutex::new(Some(link_receiver))),
    };

    shell::launch(context, link_sender)
}

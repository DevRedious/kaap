//! Desktop binary entry point for KAAP using Dioxus Native.
//!
//! Role:
//! Initializes tracing, configures the native desktop window titled `"KAAP"`,
//! and launches the `kaap_ui::KaapRoot` Dioxus Native application without any
//! fake mailbox data.
//!
//! Allowed dependencies:
//! `anyhow`, `dioxus`, `dioxus-native`, `kaap-core`, `kaap-render`,
//! `kaap-secrets`, `kaap-store`, `kaap-ui`, `tokio`, `tracing`,
//! `tracing-subscriber`.
//!
//! Forbidden imports:
//! Must not contain business domain rules or direct SQLite/MIME logic; those
//! belong in `kaap-domain`, `kaap-core`, `kaap-store`, and `kaap-render`.

use std::any::Any;
use std::sync::Arc;

use dioxus_native::{Config, WindowAttributes};
use kaap_core::SecretStore;
use kaap_secrets::KeyringSecretStore;
use kaap_store::{StoreConfig, default_profile_db_path};
use kaap_ui::KaapRoot;
use tracing::info;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .try_init()
        .map_err(|err| anyhow::anyhow!("failed to initialize tracing subscriber: {err}"))?;
    info!("Starting KAAP desktop shell");

    let secret_store: Arc<dyn SecretStore> = Arc::new(KeyringSecretStore::default());
    let store_config = StoreConfig {
        db_path: default_profile_db_path()?,
    };

    let contexts: Vec<Box<dyn Fn() -> Box<dyn Any> + Send + Sync>> = vec![
        Box::new(move || Box::new(Arc::clone(&secret_store)) as Box<dyn Any>),
        Box::new(move || Box::new(store_config.clone()) as Box<dyn Any>),
    ];

    let window_attributes = WindowAttributes::default().with_title("KAAP");
    let config = Config::new().with_window_attributes(window_attributes);

    dioxus_native::launch_cfg(KaapRoot, contexts, vec![Box::new(config)]);
    Ok(())
}

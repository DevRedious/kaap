//! Composition root of the KAAP desktop application.
//!
//! Role:
//! Links the presentational screens of `kaap-ui` to the services: it opens the
//! encrypted profile, runs synchronization and local reads on the async
//! runtime, turns their results into view models, and applies the actions the
//! screens emit. It also owns the application document's network and
//! navigation gates.
//!
//! Allowed dependencies:
//! `anyhow`, `blitz-dom`, `blitz-html`, `blitz-shell`,
//! `blitz-traits`, `chrono`, `dioxus`, `dioxus-native`, `kaap-core`,
//! `kaap-domain`, `kaap-provider`, `kaap-provider-imap`, `kaap-render`,
//! `kaap-secrets`, `kaap-store`, `kaap-ui`, `reqwest`, `tokio`, `tracing`,
//! `tracing-subscriber`, `webbrowser`.
//!
//! Forbidden imports:
//! Must not contain business domain rules or direct SQLite/MIME logic; those
//! belong in `kaap-domain`, `kaap-core`, `kaap-store`, and `kaap-render`.

pub mod app;
pub mod backend;
pub mod format;
pub mod link;
pub mod logging;
pub mod net;
pub mod shell;
pub mod state;

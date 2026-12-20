//! Shared Dioxus Native UI components and theme definitions for KAAP.
//!
//! Role:
//! Provides the cross-platform Dioxus Native component shell (`KaapRoot`) and
//! design tokens shared by `apps/kaap-desktop` and future mobile entry points.
//!
//! Allowed dependencies:
//! `dioxus`, `kaap-domain`, and `kaap-render`.
//!
//! Forbidden imports:
//! Must never import direct storage (`kaap-store`, `rusqlite`), secret stores
//! (`kaap-secrets`, `keyring`), or network protocol crates.

use dioxus::prelude::*;
use kaap_render::PreparedMail;

/// Placeholder view model for a prepared message rendered inside the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailViewState {
    /// Sanitized and normalized message payload prepared by `kaap-render`.
    pub prepared: PreparedMail,
}

/// Minimal root component rendering the empty KAAP workspace shell.
#[component]
pub fn KaapRoot() -> Element {
    rsx! {
        document::Title { "KAAP" }
        main {
            style: "display: flex; align-items: center; justify-content: center; width: 100%; height: 100%; margin: 0; font-family: sans-serif;",
            h1 { "KAAP" }
        }
    }
}

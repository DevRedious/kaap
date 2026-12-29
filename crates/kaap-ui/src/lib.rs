//! Shared Dioxus Native UI components and theme definitions for KAAP.
//!
//! Role:
//! Provides the typed design tokens, the application stylesheet, the embedded
//! icons, and the presentational components shared by `apps/kaap-desktop` and
//! future mobile entry points. Components receive plain values and emit
//! callbacks: the composition root wires them to the services.
//!
//! Allowed dependencies:
//! `base64`, `dioxus`, `kaap-domain`, and `kaap-render`.
//!
//! Forbidden imports:
//! Must never import direct storage (`kaap-store`, `rusqlite`), secret stores
//! (`kaap-secrets`, `keyring`), or network protocol crates.

pub mod components;
pub mod icons;
pub mod inbox;
pub mod style;
pub mod theme;

use dioxus::prelude::*;
use kaap_render::PreparedMail;

use crate::theme::ThemeChoice;

/// Placeholder view model for a prepared message rendered inside the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailViewState {
    /// Sanitized and normalized message payload prepared by `kaap-render`.
    pub prepared: PreparedMail,
}

/// Root of every KAAP screen: installs the stylesheet and applies the theme.
///
/// All components must be rendered inside a `ThemeRoot`, since they only use the
/// custom properties it defines.
#[component]
pub fn ThemeRoot(
    /// Theme chosen by the user.
    #[props(default)]
    theme: ThemeChoice,
    /// Screen content.
    children: Element,
) -> Element {
    rsx! {
        link { rel: "stylesheet", href: style::font_stylesheet_href() }
        style { {style::stylesheet()} }
        div { class: "kaap-root", "data-theme": theme.id(), {children} }
    }
}

/// Minimal root component rendering the empty KAAP workspace shell.
#[component]
pub fn KaapRoot() -> Element {
    rsx! {
        document::Title { "KAAP" }
        ThemeRoot { theme: ThemeChoice::System,
            main {
                style: "display: flex; align-items: center; justify-content: center; width: 100%; height: 100vh;",
                h1 { "KAAP" }
            }
        }
    }
}

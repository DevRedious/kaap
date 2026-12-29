//! Account and setting rows of the settings screens.

use dioxus::prelude::*;

use super::{Avatar, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Synchronization state shown in an [`AccountRow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountStatus {
    /// Last synchronization succeeded. The text says when.
    Synced(String),
    /// Last synchronization failed. The text says why.
    Failed(String),
    /// No synchronization happened yet. The text says so.
    Idle(String),
}

/// Connected account row, 82 pixels high. Its action goes in the children.
#[component]
pub fn AccountRow(
    /// Initials shown in the avatar.
    initials: String,
    /// Account display name.
    name: String,
    /// Mail address.
    address: String,
    /// Technical line, such as protocol and server.
    meta: String,
    /// Synchronization state.
    status: AccountStatus,
    /// Action for this account, usually a danger button.
    #[props(default)]
    children: Element,
) -> Element {
    let (icon, color, text, failed) = match status {
        AccountStatus::Synced(text) => {
            (IconName::CheckCircleFill, Token::AccentDefault, text, false)
        }
        AccountStatus::Failed(text) => {
            (IconName::WarningCircleFill, Token::StatusDanger, text, true)
        }
        AccountStatus::Idle(text) => (
            IconName::ClockCounterClockwise,
            Token::TextMuted,
            text,
            false,
        ),
    };
    let status_class = classes(&[
        "k-account__status",
        flag(failed, "k-account__status--danger"),
    ]);
    rsx! {
        div { class: "k-account",
            Avatar { initials: initials, name: name.clone() }
            div { class: "k-account__main",
                div { class: "k-account__line",
                    span { class: "k-account__name", "{name}" }
                    span { class: "k-account__address", "{address}" }
                }
                div { class: "k-account__meta", "{meta}" }
            }
            div { class: "{status_class}", role: "status",
                Icon { name: icon, color: color, size: 16 }
                span { "{text}" }
            }
            div { class: "k-account__action", {children} }
        }
    }
}

/// Setting row: icon, title, description, and a control as children.
#[component]
pub fn SettingRow(
    /// Icon of the setting.
    icon: IconName,
    /// Setting name.
    title: String,
    /// What the setting does.
    text: String,
    /// Control of the setting: a button or a switch.
    #[props(default)]
    children: Element,
) -> Element {
    rsx! {
        div { class: "k-setting",
            span { class: "k-setting__icon",
                Icon { name: icon, color: Token::TextSecondary, size: 18 }
            }
            div { class: "k-setting__main",
                span { class: "k-setting__title", "{title}" }
                span { class: "k-setting__text", "{text}" }
            }
            div { class: "k-setting__action", {children} }
        }
    }
}

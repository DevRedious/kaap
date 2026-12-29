//! Sidebar navigation.

use dioxus::prelude::*;

use super::{ForcedState, activates, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Folder entry of the sidebar, 34 pixels high.
#[component]
pub fn FolderItem(
    /// Folder icon.
    icon: IconName,
    /// Folder name.
    label: String,
    /// Unread or pending count. Hidden when absent or zero.
    #[props(default)]
    count: Option<u32>,
    /// Marks the folder as the one being shown.
    #[props(default)]
    selected: bool,
    /// Icon-only form used by the collapsed sidebar.
    #[props(default)]
    collapsed: bool,
    /// Disables the entry.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
) -> Element {
    let class = classes(&[
        "k-folder k-focusable",
        flag(selected, "is-selected"),
        flag(collapsed, "k-folder--collapsed"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let icon_color = if disabled {
        Token::TextMuted
    } else if selected {
        Token::AccentDefault
    } else {
        Token::TextSecondary
    };
    let count = count.filter(|value| *value > 0);
    let name = match count {
        Some(value) => format!("{label} ({value})"),
        None => label.clone(),
    };
    let current = if selected { "page" } else { "false" };
    let inner = rsx! {
        Icon { name: icon, color: icon_color, size: 20 }
        if collapsed {
            span { class: "k-sr-only", "{name}" }
        } else {
            span { class: "k-folder__label", "{label}" }
            if let Some(value) = count {
                span { class: "k-folder__count", "{value}" }
            }
        }
    };
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "button",
                aria_disabled: "true",
                aria_label: "{name}",
                title: if collapsed { "{name}" },
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                aria_disabled: "false",
                aria_label: "{name}",
                aria_current: "{current}",
                title: if collapsed { "{name}" },
                onclick: move |_| onpress.call(()),
                onkeydown: move |event| {
                    if activates(&event) {
                        onpress.call(());
                    }
                },
                {inner}
            }
        }
    }
}

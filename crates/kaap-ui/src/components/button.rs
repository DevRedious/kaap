//! Buttons, icon buttons, link actions, and keyboard key capsules.

use dioxus::prelude::*;

use super::{ForcedState, activates, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Visual role of a [`Button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// The single main action of a screen.
    #[default]
    Primary,
    /// Any other action.
    Secondary,
    /// Destructive action.
    Danger,
}

impl ButtonVariant {
    const fn class(self) -> &'static str {
        match self {
            Self::Primary => "k-btn--primary",
            Self::Secondary => "k-btn--secondary",
            Self::Danger => "k-btn--danger",
        }
    }

    const fn content_token(self, disabled: bool) -> Token {
        if disabled {
            return Token::TextMuted;
        }
        match self {
            Self::Primary => Token::TextOnAccent,
            Self::Secondary => Token::TextPrimary,
            Self::Danger => Token::StatusDanger,
        }
    }
}

/// Text button, 44 pixels high.
#[component]
pub fn Button(
    /// Visible label.
    label: String,
    /// Visual role.
    #[props(default)]
    variant: ButtonVariant,
    /// Optional leading icon.
    #[props(default)]
    icon: Option<IconName>,
    /// Optional keyboard shortcut shown after the label.
    #[props(default)]
    shortcut: Option<String>,
    /// Disables the button. Give the reason in `title` so the user knows why.
    #[props(default)]
    disabled: bool,
    /// Tooltip, used to explain a disabled button.
    #[props(default)]
    title: Option<String>,
    /// Stretches the button to the width of its container.
    #[props(default)]
    block: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
) -> Element {
    let class = classes(&[
        "k-btn k-focusable",
        variant.class(),
        flag(block, "k-btn--block"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let content = variant.content_token(disabled);
    let inner = rsx! {
        if let Some(icon) = icon {
            Icon { name: icon, color: content, size: 18 }
        }
        span { "{label}" }
        if let Some(shortcut) = shortcut {
            Kbd { label: shortcut, on_accent: variant == ButtonVariant::Primary && !disabled }
        }
    };
    // A disabled button is a `span`: Blitz decides focusability from the tag name
    // alone, so a `button` would stay in the Tab order whatever its attributes.
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "button",
                aria_disabled: "true",
                title: title,
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                aria_disabled: "false",
                title: title,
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

/// Square icon-only button, 34 pixels. `label` is its accessible name.
#[component]
pub fn IconButton(
    /// Icon to draw.
    icon: IconName,
    /// Accessible name, also shown as a tooltip.
    label: String,
    /// Marks the button as the active one of its group.
    #[props(default)]
    selected: bool,
    /// Disables the button.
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
        "k-icon-btn k-focusable",
        flag(selected, "is-selected"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let color = if disabled {
        Token::TextMuted
    } else if selected {
        Token::TextPrimary
    } else {
        Token::TextSecondary
    };
    let inner = rsx! {
        Icon { name: icon, color: color, size: 20 }
        span { class: "k-sr-only", "{label}" }
    };
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "button",
                aria_disabled: "true",
                aria_label: "{label}",
                title: "{label}",
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                aria_disabled: "false",
                aria_label: "{label}",
                aria_pressed: "{selected}",
                title: "{label}",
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

/// Color of a [`LinkButton`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkTone {
    /// Accent color.
    #[default]
    Accent,
    /// Danger color, inside an error banner.
    Danger,
    /// Secondary text color, for the less important action.
    Quiet,
}

/// Inline text action, used inside banners and callouts.
#[component]
pub fn LinkButton(
    /// Visible label.
    label: String,
    /// Color of the label.
    #[props(default)]
    tone: LinkTone,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
) -> Element {
    let tone_class = match tone {
        LinkTone::Accent => "",
        LinkTone::Danger => "k-link--danger",
        LinkTone::Quiet => "k-link--quiet",
    };
    let class = classes(&["k-link k-focusable", tone_class, forced.class()]);
    rsx! {
        button {
            class: "{class}",
            r#type: "button",
            onclick: move |_| onpress.call(()),
            onkeydown: move |event| {
                if activates(&event) {
                    onpress.call(());
                }
            },
            "{label}"
        }
    }
}

/// Keyboard key capsule.
#[component]
pub fn Kbd(
    /// Key name, such as `/` or `R`.
    label: String,
    /// Variant drawn on an accent fill.
    #[props(default)]
    on_accent: bool,
) -> Element {
    let class = classes(&["k-kbd", flag(on_accent, "k-kbd--on-accent")]);
    rsx! {
        kbd { class: "{class}", "{label}" }
    }
}

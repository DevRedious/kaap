//! Onboarding card and its selectable tiles.

use dioxus::prelude::*;

use super::{ForcedState, activates, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::{ThemeChoice, ThemeMode, Token};

/// Centered card of an onboarding step, 560 pixels wide.
#[component]
pub fn OnboardingCard(
    /// Step title.
    title: String,
    /// Step explanation.
    text: String,
    /// Optional icon shown above the title.
    #[props(default)]
    icon: Option<IconName>,
    /// Step content, then its footer.
    #[props(default)]
    children: Element,
) -> Element {
    rsx! {
        section { class: "k-card", aria_label: "{title}",
            if let Some(icon) = icon {
                span { class: "k-card__icon",
                    Icon { name: icon, color: Token::AccentDefault, size: 22 }
                }
            }
            header { class: "k-card__head",
                h1 { class: "k-card__title", "{title}" }
                p { class: "k-card__text", "{text}" }
            }
            {children}
        }
    }
}

/// Selectable row of an onboarding step: a language, a provider, and so on.
///
/// A disabled tile stays visible: say why in `text` or in its trailing badge.
#[component]
pub fn SelectTile(
    /// Main label.
    title: String,
    /// Secondary line.
    text: String,
    /// Optional leading icon.
    #[props(default)]
    icon: Option<IconName>,
    /// Marks the tile as the current choice.
    #[props(default)]
    selected: bool,
    /// Disables the tile.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
    /// Trailing content, such as a badge.
    #[props(default)]
    children: Element,
) -> Element {
    let class = classes(&[
        "k-tile k-focusable",
        flag(selected, "is-selected"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let icon_color = if disabled {
        Token::TextMuted
    } else {
        Token::TextPrimary
    };
    let inner = rsx! {
        if let Some(icon) = icon {
            span { class: "k-tile__icon",
                Icon { name: icon, color: icon_color, size: 20 }
            }
        }
        span { class: "k-tile__main",
            span { class: "k-tile__title", "{title}" }
            span { class: "k-tile__text", "{text}" }
        }
        span { class: "k-tile__trailing",
            {children}
            if selected {
                Icon { name: IconName::CheckCircleFill, color: Token::AccentDefault, size: 20 }
            }
        }
    };
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "radio",
                aria_disabled: "true",
                aria_checked: "false",
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                role: "radio",
                aria_disabled: "false",
                aria_checked: "{selected}",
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

/// Miniature of the three-pane layout, painted with the real palette of `mode`.
#[component]
fn ThemeMiniature(mode: ThemeMode) -> Element {
    let sidebar = mode.color(Token::BgSidebar).hex();
    let list = mode.color(Token::BgApp).hex();
    let border = mode.color(Token::BorderDefault).hex();
    let accent = mode.color(Token::AccentDefault).hex();
    let strong = mode.color(Token::TextPrimary).hex();
    let soft = mode.color(Token::BorderStrong).hex();
    rsx! {
        span { class: "k-appearance__half", style: "background: {list};",
            span {
                class: "k-appearance__pane",
                style: "width: 28%; background: {sidebar};",
                span { class: "k-appearance__line", style: "width: 100%; height: 5px; background: {accent};" }
                span { class: "k-appearance__line", style: "width: 90%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 90%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 90%; background: {soft};" }
            }
            span {
                class: "k-appearance__pane",
                style: "width: 36%; border-right: 1px solid {border};",
                span { class: "k-appearance__line", style: "width: 80%; background: {strong};" }
                span { class: "k-appearance__line", style: "width: 100%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 80%; background: {strong};" }
                span { class: "k-appearance__line", style: "width: 100%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 70%; background: {soft};" }
            }
            span { class: "k-appearance__pane", style: "width: 36%;",
                span { class: "k-appearance__line", style: "width: 85%; height: 5px; background: {strong};" }
                span { class: "k-appearance__line", style: "width: 100%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 100%; background: {soft};" }
                span { class: "k-appearance__line", style: "width: 60%; background: {soft};" }
            }
        }
    }
}

/// Appearance choice: a preview of the theme and a radio mark.
#[component]
pub fn AppearanceTile(
    /// Theme this tile stands for.
    choice: ThemeChoice,
    /// Visible label.
    label: String,
    /// Marks the tile as the current choice.
    #[props(default)]
    selected: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
) -> Element {
    let class = classes(&[
        "k-appearance k-focusable",
        flag(selected, "is-selected"),
        forced.class(),
    ]);
    let radio = classes(&["k-radio", flag(selected, "is-on")]);
    rsx! {
        button {
            class: "{class}",
            r#type: "button",
            role: "radio",
            aria_checked: "{selected}",
            onclick: move |_| onpress.call(()),
            onkeydown: move |event| {
                if activates(&event) {
                    onpress.call(());
                }
            },
            span { class: "k-appearance__preview", aria_hidden: "true",
                match choice.fixed_mode() {
                    Some(mode) => rsx! {
                        ThemeMiniature { mode: mode }
                    },
                    None => rsx! {
                        ThemeMiniature { mode: ThemeMode::Dark }
                        ThemeMiniature { mode: ThemeMode::Light }
                    },
                }
            }
            span { class: "k-appearance__radio-row",
                span { class: "{radio}" }
                span { "{label}" }
            }
        }
    }
}

//! Fields, search, filter chips, switches, and checkboxes.

use dioxus::prelude::*;

use super::{ForcedState, Kbd, activates, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Left edge of the text inside a field, in pixels (border and padding).
const SECRET_TEXT_LEFT: usize = 15;
/// Extra left offset of the text when the field has a leading icon.
const SECRET_ICON_SHIFT: usize = 30;
/// Width of a secret dot plus the gap that follows it.
const SECRET_DOT_ADVANCE: usize = 10;

/// Tells whether a key press would copy or cut the selection.
///
/// Blitz copies from any input, `type="password"` included, so a secret field
/// cancels these two shortcuts. Pasting stays possible.
fn copies_or_cuts(event: &KeyboardEvent) -> bool {
    let modifiers = event.modifiers();
    // Blitz uses Control, or Super on macOS. Meta is covered as well, since some
    // platforms report the Command key that way.
    let command = modifiers.intersects(Modifiers::CONTROL | Modifiers::SUPER | Modifiers::META);
    command
        && matches!(
            event.key(),
            Key::Character(text) if matches!(text.to_lowercase().as_str(), "c" | "x")
        )
}

/// Labelled text field, 44 pixels high.
///
/// With `secret`, the typed text is never painted, never placed in a text node,
/// and cannot be copied: the field shows one dot per character.
#[component]
pub fn TextField(
    /// Label shown above the field. Also its accessible name.
    label: String,
    /// Current value.
    value: String,
    /// Placeholder shown while the value is empty.
    #[props(default)]
    placeholder: String,
    /// Optional leading icon.
    #[props(default)]
    icon: Option<IconName>,
    /// Shows one dot per character instead of the typed text.
    #[props(default)]
    secret: bool,
    /// Help text shown under the field.
    #[props(default)]
    hint: Option<String>,
    /// Error text. Replaces the hint and marks the field as invalid.
    #[props(default)]
    error: Option<String>,
    /// Disables the field.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called with the new value on each edit.
    #[props(default)]
    oninput: EventHandler<String>,
    /// Optional control laid over the right end of the field.
    #[props(default)]
    trailing: Option<Element>,
) -> Element {
    let invalid = error.is_some();
    let box_class = classes(&[
        "k-field__box",
        flag(icon.is_some(), "k-field__box--leading"),
        flag(trailing.is_some(), "k-field__box--trailing"),
        flag(disabled, "is-disabled"),
    ]);
    let show_placeholder = value.is_empty() && !placeholder.is_empty();
    let input_class = classes(&[
        "k-field__input",
        flag(invalid, "is-invalid"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let secret_class = classes(&[&input_class, "k-field__input--secret"]);
    // A secret is never given to the text painter: the component draws one
    // fixed-width dot per character and its own caret after the last dot.
    let dot_count = if secret { value.chars().count() } else { 0 };
    let caret_left = SECRET_TEXT_LEFT
        + if icon.is_some() { SECRET_ICON_SHIFT } else { 0 }
        + dot_count * SECRET_DOT_ADVANCE;
    rsx! {
        label { class: "k-field",
            span { class: "k-field__label", "{label}" }
            span { class: "{box_class}",
                if show_placeholder {
                    span { class: "k-field__placeholder", aria_hidden: "true", "{placeholder}" }
                }
                if let Some(icon) = icon {
                    span { class: "k-field__leading",
                        Icon { name: icon, color: Token::TextMuted, size: 18 }
                    }
                }
                if secret {
                    span { class: "k-field__dots", aria_hidden: "true",
                        for index in 0..dot_count {
                            span { key: "{index}", class: "k-field__dot" }
                        }
                    }
                }
                if disabled {
                    // Not an `input`: Blitz keeps every input focusable and editable.
                    span {
                        class: "{input_class} k-field__input--static",
                        role: "textbox",
                        aria_label: "{label}",
                        aria_disabled: "true",
                        if !secret {
                            "{value}"
                        }
                    }
                } else if secret {
                    input {
                        class: "{secret_class}",
                        r#type: "password",
                        value: "{value}",
                        aria_label: "{label}",
                        aria_invalid: "{invalid}",
                        aria_disabled: "false",
                        onkeydown: move |event| {
                            if copies_or_cuts(&event) {
                                event.prevent_default();
                            }
                        },
                        oninput: move |event| oninput.call(event.value()),
                    }
                    span {
                        class: "k-field__caret",
                        aria_hidden: "true",
                        style: "left: min({caret_left}px, calc(100% - 16px));",
                    }
                } else {
                    input {
                        class: "{input_class}",
                        r#type: "text",
                        value: "{value}",
                        placeholder: "{placeholder}",
                        aria_label: "{label}",
                        aria_invalid: "{invalid}",
                        aria_disabled: "false",
                        oninput: move |event| oninput.call(event.value()),
                    }
                }
                if let Some(trailing) = trailing {
                    span { class: "k-field__trailing", {trailing} }
                }
            }
            if let Some(error) = error {
                span { class: "k-field__hint k-field__hint--error", role: "alert", "{error}" }
            } else if let Some(hint) = hint {
                span { class: "k-field__hint", "{hint}" }
            }
        }
    }
}

/// Search field, 36 pixels high, with an optional shortcut capsule.
#[component]
pub fn SearchField(
    /// Accessible name of the field.
    label: String,
    /// Current query.
    value: String,
    /// Placeholder shown while the query is empty.
    #[props(default)]
    placeholder: String,
    /// Keyboard shortcut that focuses the field.
    #[props(default)]
    shortcut: Option<String>,
    /// Disables the field.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called with the new query on each edit.
    #[props(default)]
    oninput: EventHandler<String>,
    /// Takes keyboard focus when the field is mounted.
    #[props(default)]
    autofocus: bool,
    /// Called for every key pressed in the field, before the screen sees it.
    #[props(default)]
    onkeydown: EventHandler<KeyboardEvent>,
    /// Called when the reader clicks in the text itself: the field has focus
    /// and the caret is where the click landed.
    #[props(default)]
    onentered: EventHandler<()>,
    /// Called when the reader clicks on what is drawn over the field (icon,
    /// placeholder, shortcut): the field did not take focus by itself.
    #[props(default)]
    onsurround: EventHandler<()>,
) -> Element {
    let input_class = classes(&[
        "k-search__input",
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let box_class = classes(&["k-search", flag(disabled, "is-disabled")]);
    let show_placeholder = value.is_empty() && !placeholder.is_empty();
    rsx! {
        div {
            class: "{box_class}",
            role: "search",
            onclick: move |event| {
                event.stop_propagation();
                if !disabled {
                    onsurround.call(());
                }
            },
            if disabled {
                span {
                    class: "{input_class} k-search__input--static",
                    role: "searchbox",
                    aria_label: "{label}",
                    aria_disabled: "true",
                    "{value}"
                }
            } else {
                input {
                    class: "{input_class}",
                    r#type: "text",
                    value: "{value}",
                    placeholder: "{placeholder}",
                    aria_label: "{label}",
                    aria_disabled: "false",
                    autofocus: if autofocus { "true" },
                    oninput: move |event| oninput.call(event.value()),
                    onkeydown: move |event| onkeydown.call(event),
                    onclick: move |event| {
                        event.stop_propagation();
                        onentered.call(());
                    },
                }
            }
            // After the field, so a sibling selector can recolor them while
            // the field is being edited: its background is then light in both
            // themes. The magnifier carries its color in its drawing, hence
            // the twin.
            if show_placeholder {
                span { class: "k-search__placeholder", aria_hidden: "true", "{placeholder}" }
            }
            span { class: "k-search__icon",
                Icon { name: IconName::MagnifyingGlass, color: Token::TextMuted, size: 18 }
            }
            span { class: "k-search__icon k-search__icon--active",
                Icon {
                    name: IconName::MagnifyingGlass,
                    color: Token::FieldActiveMuted,
                    size: 18,
                }
            }
            if let Some(shortcut) = shortcut {
                span { class: "k-search__shortcut",
                    Kbd { label: shortcut }
                }
            }
        }
    }
}

/// Filter chip, 26 pixels high. One chip of a group is selected.
#[component]
pub fn FilterChip(
    /// Visible label.
    label: String,
    /// Marks the chip as the active filter.
    #[props(default)]
    selected: bool,
    /// Disables the chip.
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
        "k-filter k-focusable",
        flag(selected, "is-selected"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "button",
                aria_disabled: "true",
                "{label}"
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                aria_disabled: "false",
                aria_pressed: "{selected}",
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
}

/// On/off switch. `label` is its accessible name.
#[component]
pub fn Switch(
    /// Accessible name.
    label: String,
    /// Current state.
    checked: bool,
    /// Disables the switch.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called with the requested state.
    #[props(default)]
    onchange: EventHandler<bool>,
) -> Element {
    let class = classes(&[
        "k-switch k-focusable",
        flag(checked, "is-on"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let inner = rsx! {
        span { class: "k-switch__knob" }
        span { class: "k-sr-only", "{label}" }
    };
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "switch",
                aria_disabled: "true",
                aria_checked: "{checked}",
                aria_label: "{label}",
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                role: "switch",
                aria_disabled: "false",
                aria_checked: "{checked}",
                aria_label: "{label}",
                onclick: move |_| onchange.call(!checked),
                onkeydown: move |event| {
                    if activates(&event) {
                        onchange.call(!checked);
                    }
                },
                {inner}
            }
        }
    }
}

/// Checkbox with its label.
#[component]
pub fn Checkbox(
    /// Visible label.
    label: String,
    /// Current state.
    checked: bool,
    /// Disables the checkbox.
    #[props(default)]
    disabled: bool,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Called with the requested state.
    #[props(default)]
    onchange: EventHandler<bool>,
) -> Element {
    let class = classes(&[
        "k-check k-focusable",
        flag(checked, "is-on"),
        flag(disabled, "is-disabled"),
        forced.class(),
    ]);
    let inner = rsx! {
        span { class: "k-check__box",
            if checked {
                Icon { name: IconName::Check, color: Token::TextOnAccent, size: 14 }
            }
        }
        span { "{label}" }
    };
    rsx! {
        if disabled {
            span {
                class: "{class}",
                role: "checkbox",
                aria_disabled: "true",
                aria_checked: "{checked}",
                {inner}
            }
        } else {
            button {
                class: "{class}",
                r#type: "button",
                role: "checkbox",
                aria_disabled: "false",
                aria_checked: "{checked}",
                onclick: move |_| onchange.call(!checked),
                onkeydown: move |event| {
                    if activates(&event) {
                        onchange.call(!checked);
                    }
                },
                {inner}
            }
        }
    }
}

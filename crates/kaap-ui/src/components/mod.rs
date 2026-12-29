//! Presentational components. They take plain values and emit callbacks: no
//! storage, keyring, or network access happens here.

mod account;
mod button;
mod feedback;
mod inputs;
mod message;
mod navigation;
mod onboarding;

pub use account::{AccountRow, AccountStatus, SettingRow};
pub use button::{Button, ButtonVariant, IconButton, Kbd, LinkButton, LinkTone};
pub use feedback::{
    Avatar, AvatarTone, Badge, BadgeTone, Banner, BannerTone, Callout, CalloutTone, ProgressBar,
    Stepper,
};
pub use inputs::{Checkbox, FilterChip, SearchField, Switch, TextField};
pub use message::{MessageRow, ellipsize};
pub use navigation::FolderItem;
pub use onboarding::{AppearanceTile, OnboardingCard, SelectTile};

use dioxus::prelude::*;

/// Interactive state forced on a component, so that the gallery and visual checks
/// can show a state without a pointer or a keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ForcedState {
    /// Real state only.
    #[default]
    None,
    /// Rendered as hovered.
    Hover,
    /// Rendered as pressed.
    Pressed,
    /// Rendered with the focus ring.
    Focus,
}

impl ForcedState {
    const fn class(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Hover => "is-hover",
            Self::Pressed => "is-pressed",
            Self::Focus => "is-focus",
        }
    }
}

/// Joins the non-empty class names with spaces.
fn classes(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

const fn flag(enabled: bool, class: &'static str) -> &'static str {
    if enabled { class } else { "" }
}

/// Tells whether a key press should activate a button-like control.
///
/// Blitz moves focus with Tab but does not turn Enter or Space into a click, so
/// button-like components handle both keys themselves.
fn activates(event: &KeyboardEvent) -> bool {
    match event.key() {
        Key::Enter => true,
        Key::Character(text) => text == " ",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_list_skips_empty_parts() {
        assert_eq!(classes(&["k-btn", "", "is-hover"]), "k-btn is-hover");
        assert_eq!(classes(&["", ""]), "");
        assert_eq!(flag(true, "is-on"), "is-on");
        assert_eq!(flag(false, "is-on"), "");
        assert_eq!(ForcedState::None.class(), "");
        assert_eq!(ForcedState::Focus.class(), "is-focus");
    }
}

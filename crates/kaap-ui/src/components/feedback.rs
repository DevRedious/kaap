//! Avatars, badges, banners, callouts, steppers, and progress bars.

use dioxus::prelude::*;

use super::{classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Color of an [`Avatar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvatarTone {
    /// Accent tint.
    #[default]
    Accent,
    /// Neutral surface.
    Neutral,
}

/// Rounded square showing the initials of a person or an account.
#[component]
pub fn Avatar(
    /// One or two initials.
    initials: String,
    /// Full name, used as the accessible name.
    name: String,
    /// Color of the avatar.
    #[props(default)]
    tone: AvatarTone,
    /// 28 pixel form instead of 40.
    #[props(default)]
    small: bool,
) -> Element {
    let class = classes(&[
        "k-avatar",
        flag(tone == AvatarTone::Neutral, "k-avatar--neutral"),
        flag(small, "k-avatar--small"),
    ]);
    rsx! {
        span { class: "{class}", role: "img", aria_label: "{name}", "{initials}" }
    }
}

/// Color of a [`Badge`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeTone {
    /// Neutral tag.
    #[default]
    Neutral,
    /// Accent tint, for a reassuring status.
    Accent,
    /// Danger tint.
    Danger,
}

impl BadgeTone {
    const fn class(self) -> &'static str {
        match self {
            Self::Neutral => "",
            Self::Accent => "k-badge--accent",
            Self::Danger => "k-badge--danger",
        }
    }

    const fn content_token(self) -> Token {
        match self {
            Self::Neutral => Token::TextSecondary,
            Self::Accent => Token::AccentDefault,
            Self::Danger => Token::StatusDanger,
        }
    }
}

/// Small status or information tag.
#[component]
pub fn Badge(
    /// Visible label.
    label: String,
    /// Color of the badge.
    #[props(default)]
    tone: BadgeTone,
    /// Optional leading icon.
    #[props(default)]
    icon: Option<IconName>,
    /// 28 pixel form instead of 24.
    #[props(default)]
    large: bool,
) -> Element {
    let class = classes(&["k-badge", tone.class(), flag(large, "k-badge--large")]);
    rsx! {
        span { class: "{class}",
            if let Some(icon) = icon {
                Icon { name: icon, color: tone.content_token(), size: 14 }
            }
            "{label}"
        }
    }
}

/// Severity of a [`Banner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BannerTone {
    /// Neutral information.
    #[default]
    Neutral,
    /// Warning.
    Warning,
    /// Error.
    Danger,
}

/// Titled block for an error or a warning, with its actions as children.
#[component]
pub fn Banner(
    /// Short title.
    title: String,
    /// Explanation and next step.
    text: String,
    /// Severity.
    #[props(default)]
    tone: BannerTone,
    /// Icon shown before the title.
    #[props(default)]
    icon: Option<IconName>,
    /// Actions, usually link buttons.
    #[props(default)]
    children: Element,
) -> Element {
    let (tone_class, icon_color, role) = match tone {
        BannerTone::Neutral => ("", Token::TextSecondary, "status"),
        BannerTone::Warning => ("k-banner--warning", Token::StatusWarning, "status"),
        BannerTone::Danger => ("k-banner--danger", Token::StatusDanger, "alert"),
    };
    let class = classes(&["k-banner", tone_class]);
    rsx! {
        div { class: "{class}", role: "{role}",
            div { class: "k-banner__title",
                if let Some(icon) = icon {
                    Icon { name: icon, color: icon_color, size: 20 }
                }
                span { "{title}" }
            }
            div { class: "k-banner__text", "{text}" }
            div { class: "k-banner__actions", {children} }
        }
    }
}

/// Severity of a [`Callout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalloutTone {
    /// Neutral note.
    #[default]
    Neutral,
    /// Warning note.
    Warning,
}

/// One-line note with an icon and an optional action as children.
#[component]
pub fn Callout(
    /// Note text.
    text: String,
    /// Icon shown before the text.
    icon: IconName,
    /// Severity.
    #[props(default)]
    tone: CalloutTone,
    /// Color of the icon in the neutral tone.
    #[props(default = Token::TextSecondary)]
    icon_color: Token,
    /// Optional action shown at the end.
    #[props(default)]
    children: Element,
) -> Element {
    let warning = tone == CalloutTone::Warning;
    let class = classes(&["k-callout", flag(warning, "k-callout--warning")]);
    let color = if warning {
        Token::StatusWarning
    } else {
        icon_color
    };
    rsx! {
        div { class: "{class}", role: "note",
            Icon { name: icon, color: color, size: 18 }
            span { class: "k-callout__text", "{text}" }
            {children}
        }
    }
}

/// Step indicator: finished steps, the current one, then the remaining ones.
#[component]
pub fn Stepper(
    /// Number of steps.
    total: usize,
    /// Current step, starting at 1.
    current: usize,
    /// Text form of the position, such as "Step 2 of 6". Also the accessible name.
    label: String,
) -> Element {
    let current = current.clamp(1, total.max(1));
    rsx! {
        div {
            class: "k-stepper",
            role: "group",
            aria_label: "{label}",
            for step in 1..=total {
                span {
                    key: "{step}",
                    class: if step < current {
                        "k-stepper__dot is-done"
                    } else if step == current {
                        "k-stepper__dot is-current"
                    } else {
                        "k-stepper__dot"
                    },
                }
            }
            span { class: "k-stepper__label", "{label}" }
        }
    }
}

/// Returns the share of `done` in `total` as a whole percentage from 0 to 100.
#[must_use]
pub(crate) fn percent(done: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (done.min(total) * 100) / total
}

/// Determinate progress bar with its label and counts.
#[component]
pub fn ProgressBar(
    /// What is progressing.
    label: String,
    /// Units done.
    done: u64,
    /// Units expected.
    total: u64,
) -> Element {
    let percent = percent(done, total);
    rsx! {
        div { class: "k-progress",
            div { class: "k-progress__head",
                span { class: "k-progress__label", "{label}" }
                span { class: "k-progress__value", "{done} / {total}" }
            }
            div {
                class: "k-progress__track",
                role: "progressbar",
                aria_label: "{label}",
                aria_valuemin: "0",
                aria_valuemax: "{total}",
                aria_valuenow: "{done}",
                div { class: "k-progress__fill", style: "width: {percent}%;" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn percentage_is_bounded_and_safe_on_zero() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(5, 0), 0);
        assert_eq!(percent(0, 200), 0);
        assert_eq!(percent(128, 200), 64);
        assert_eq!(percent(200, 200), 100);
        assert_eq!(percent(900, 200), 100);
    }
}

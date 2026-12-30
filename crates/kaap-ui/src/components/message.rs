//! Message list row.

use dioxus::prelude::*;

use super::{ForcedState, activates, classes, flag};
use crate::icons::{Icon, IconName};
use crate::theme::Token;

/// Shortens `text` to at most `max_chars` characters, ending with an ellipsis.
///
/// Blitz does not implement `text-overflow: ellipsis`: an overflowing line is only
/// clipped. Rows therefore shorten their text themselves, on a character budget.
#[must_use]
pub fn ellipsize(text: &str, max_chars: usize) -> String {
    let flattened = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flattened.chars().count() <= max_chars {
        return flattened;
    }
    let kept: String = flattened
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect();
    format!("{}\u{2026}", kept.trim_end())
}

/// Row of the message list, 79 pixels high. Without a preview the third line is
/// not kept empty: the row is 59 pixels high.
#[component]
pub fn MessageRow(
    /// Sender display name or address.
    sender: String,
    /// Message subject.
    subject: String,
    /// First words of the body. Empty when the store holds none.
    #[props(default)]
    preview: String,
    /// Time or date, already formatted.
    time: String,
    /// Message not read yet.
    #[props(default)]
    unread: bool,
    /// Message flagged by the user.
    #[props(default)]
    flagged: bool,
    /// Message with at least one attachment.
    #[props(default)]
    has_attachment: bool,
    /// Row of the message being read.
    #[props(default)]
    selected: bool,
    /// Accessible name of the unread mark.
    #[props(default = String::from("Unread"))]
    unread_label: String,
    /// Accessible name of the attachment mark.
    #[props(default = String::from("Attachment"))]
    attachment_label: String,
    /// Accessible name of the flag mark.
    #[props(default = String::from("Flagged"))]
    flagged_label: String,
    /// Character budget of the subject and preview lines.
    #[props(default = 62)]
    max_chars: usize,
    /// State forced for the gallery.
    #[props(default)]
    forced: ForcedState,
    /// Takes keyboard focus when the row is mounted.
    #[props(default)]
    autofocus: bool,
    /// Called on click, Enter, or Space.
    #[props(default)]
    onpress: EventHandler<()>,
) -> Element {
    let class = classes(&[
        "k-message k-focusable",
        flag(unread, "is-unread"),
        flag(selected, "is-selected"),
        flag(preview.trim().is_empty(), "k-message--short"),
        forced.class(),
    ]);
    let subject = ellipsize(&subject, max_chars.saturating_sub(8));
    let preview = ellipsize(&preview, max_chars);
    let sender = ellipsize(&sender, max_chars.saturating_sub(24));
    rsx! {
        button {
            class: "{class}",
            r#type: "button",
            aria_current: "{selected}",
            autofocus: if autofocus { "true" },
            onclick: move |_| onpress.call(()),
            onkeydown: move |event| {
                if activates(&event) {
                    onpress.call(());
                }
            },
            span { class: "k-message__bar" }
            span { class: "k-message__dot-slot",
                if unread {
                    span {
                        class: "k-message__dot",
                        role: "img",
                        aria_label: "{unread_label}",
                    }
                }
            }
            span { class: "k-message__body",
                span { class: "k-message__top",
                    span { class: "k-message__sender", "{sender}" }
                    if has_attachment {
                        Icon {
                            name: IconName::Paperclip,
                            color: Token::TextMuted,
                            size: 16,
                            label: attachment_label,
                        }
                    }
                    if flagged {
                        Icon {
                            name: IconName::StarFill,
                            color: Token::StatusWarning,
                            size: 16,
                            label: flagged_label,
                        }
                    }
                    span { class: "k-message__time", "{time}" }
                }
                span { class: "k-message__subject", "{subject}" }
                if !preview.is_empty() {
                    span { class: "k-message__preview", "{preview}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_is_kept_and_whitespace_is_flattened() {
        assert_eq!(ellipsize("one  two\nthree", 40), "one two three");
        assert_eq!(ellipsize("", 10), "");
    }

    #[test]
    fn long_text_ends_with_an_ellipsis_within_the_budget() {
        let shortened = ellipsize("alpha beta gamma delta", 12);
        assert_eq!(shortened, "alpha beta\u{2026}");
        assert!(shortened.chars().count() <= 12);
        assert_eq!(ellipsize("abcdef", 6), "abcdef");
        assert_eq!(ellipsize("abcdefg", 6), "abcde\u{2026}");
    }

    #[test]
    fn multibyte_text_is_cut_on_character_boundaries() {
        let shortened = ellipsize("éèêëàâäôöùûü", 5);
        assert_eq!(shortened, "éèêë\u{2026}");
    }
}

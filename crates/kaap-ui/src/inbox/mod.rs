//! Inbox screen: view models received from the composition root, actions
//! emitted back to it, and the presentational components in between.
//!
//! Nothing here reads a database, a keyring or the network. The screen draws
//! what the view model says and reports what the reader did.

mod labels;
mod screen;

use kaap_render::{EmbeddedMail, HtmlRefusal};

pub use labels::InboxLabels;
pub use screen::{AppScreen, InboxScreen};

use crate::icons::IconName;

/// Number of message rows shown on one page of the list.
pub const PAGE_SIZE: u32 = 50;

/// What the application window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppView {
    /// The local profile is being opened.
    Starting,
    /// The inbox cannot be shown; the notice says why and what to do.
    Unavailable(Notice),
    /// The inbox of the configured account.
    Inbox(Box<InboxView>),
}

/// Full-screen explanation shown when the inbox cannot be displayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Short statement of the situation.
    pub title: String,
    /// What it means for the reader and what to do next.
    pub text: String,
    /// Optional technical detail (path, command, error text).
    pub detail: Option<String>,
}

/// Everything the inbox screen draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxView {
    /// Account whose mail is shown.
    pub account: AccountView,
    /// Folders stored locally for the account.
    pub folders: Vec<FolderView>,
    /// Whether the sidebar is reduced to its icons.
    pub sidebar_collapsed: bool,
    /// Message list column.
    pub list: ListView,
    /// Reading pane.
    pub reading: ReadingView,
    /// State of the last synchronization.
    pub sync: SyncView,
    /// Link the reader clicked, awaiting confirmation.
    pub link_prompt: Option<LinkPromptView>,
    /// Element that must take keyboard focus.
    pub focus: FocusRequest,
}

/// Confirmation shown before a clicked link opens.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LinkPromptView {
    /// Domain the link really leads to, alone. Empty when the address has none.
    pub host: String,
    /// Full real address.
    pub url: String,
    /// Reasons to look twice before opening.
    pub warnings: Vec<LinkWarning>,
}

impl LinkPromptView {
    /// Confirmation for `url` leading to `host`, without any warning.
    #[must_use]
    pub fn new(host: &str, url: &str) -> Self {
        Self {
            host: host.to_string(),
            url: url.to_string(),
            warnings: Vec::new(),
        }
    }
}

/// Reason to look twice at a link before opening it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkWarning {
    /// The text of the link reads like an address of another domain.
    TextShowsOtherDomain {
        /// Domain the text shows.
        shown: String,
    },
    /// The address carries an identifier before `@`, which can pass for the domain.
    Credentials,
    /// The domain is written in punycode and may imitate another name.
    Punycode,
}

/// Account summary shown in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    /// One or two letters drawn in the avatar.
    pub initials: String,
    /// Display name of the account.
    pub name: String,
    /// Mail address of the account.
    pub address: String,
}

/// One folder of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderView {
    /// Stable identifier sent back in [`InboxAction::SelectFolder`].
    pub key: String,
    /// Name shown to the reader.
    pub label: String,
    /// Icon matching the role of the folder.
    pub icon: IconName,
    /// Number of unread messages.
    pub unread: u32,
    /// Whether this folder is the one listed.
    pub selected: bool,
}

/// Filter applied to the message list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum ListFilter {
    /// Every message.
    #[default]
    All,
    /// Unread messages only.
    Unread,
    /// Messages with attachments only.
    Attachments,
}

/// Message list column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListView {
    /// Name of the listed folder.
    pub title: String,
    /// Unread messages in the folder.
    pub unread: u32,
    /// Text typed in the search field.
    pub query: String,
    /// Active filter.
    pub filter: ListFilter,
    /// Rows, or the reason there are none.
    pub state: ListState,
    /// Position of the rows in the whole result.
    pub page: PageView,
}

/// Content of the message list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListState {
    /// Rows are being read from the local store.
    Loading,
    /// Nothing to list.
    Empty(EmptyReason),
    /// The local store could not be read.
    Error(String),
    /// Rows of the current page.
    Ready(Vec<MessageRowView>),
}

/// Why the list is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyReason {
    /// The folder holds no message yet.
    NoMessages,
    /// No message matches the active filter.
    NoMatch,
    /// No message matches the search.
    NoSearchHit,
}

/// One row of the message list.
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent markers of a message row, mirroring its flags"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRowView {
    /// Stable identifier sent back in [`InboxAction::OpenMessage`].
    pub key: String,
    /// Sender name, or address when the sender gave no name.
    pub sender: String,
    /// Subject line.
    pub subject: String,
    /// Short excerpt of the body, possibly empty.
    pub preview: String,
    /// Short reception time.
    pub time: String,
    /// Whether the message is unread.
    pub unread: bool,
    /// Whether the message is starred.
    pub flagged: bool,
    /// Whether the message carries attachments.
    pub has_attachment: bool,
    /// Whether the message is the one opened in the reading pane.
    pub selected: bool,
}

/// Position of the listed rows in the whole result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PageView {
    /// Rank of the first listed row, starting at 1 (0 when empty).
    pub first: u32,
    /// Rank of the last listed row.
    pub last: u32,
    /// Size of the whole result.
    pub total: u32,
}

impl PageView {
    /// Whether rows exist before the listed ones.
    #[must_use]
    pub const fn has_previous(self) -> bool {
        self.first > 1
    }

    /// Whether rows exist after the listed ones.
    #[must_use]
    pub const fn has_next(self) -> bool {
        self.last < self.total
    }
}

/// Reading pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadingView {
    /// No message is open.
    Nothing,
    /// The body of the open message is being loaded.
    Loading(MessageHeaderView),
    /// The body could not be loaded.
    Error {
        /// Header of the message, known from the local store.
        header: MessageHeaderView,
        /// What went wrong, in the reader's words.
        message: String,
    },
    /// The message is displayed.
    Ready(Box<MessageView>),
}

/// Header of an open message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageHeaderView {
    /// Stable identifier of the message. The reading pane starts again from
    /// the top when it changes.
    pub key: String,
    /// Subject line.
    pub subject: String,
    /// Sender display name, or address when no name was given.
    pub sender_name: String,
    /// Sender address.
    pub sender_address: String,
    /// One or two letters drawn in the avatar.
    pub initials: String,
    /// Recipients, already joined for display.
    pub recipients: String,
    /// Main date line (for example the day and time).
    pub date_primary: String,
    /// Secondary date line (for example the full date).
    pub date_secondary: String,
}

/// Remote content of the open message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteContent {
    /// The message references no remote resource.
    None,
    /// Remote resources exist and are blocked.
    Blocked,
    /// The reader asked to show remote resources for this message.
    Shown,
}

/// Attachment listed under an open message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentView {
    /// File name.
    pub name: String,
    /// Human readable size.
    pub size: String,
}

/// An open message with its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    /// Header shown above the body.
    pub header: MessageHeaderView,
    /// Body prepared by `kaap-render`.
    pub body: MailBody,
    /// State of the remote resources.
    pub remote: RemoteContent,
    /// Attachments, by name and size.
    pub attachments: Vec<AttachmentView>,
}

/// Body of a message, as the reading pane may display it.
///
/// The only way to build one is [`MailBody::from_embedded`]: mail content
/// reaches the interface through `kaap-render` or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailBody {
    html: String,
    text: String,
    show_text: bool,
    html_refusal: Option<HtmlRefusal>,
    text_truncated: bool,
}

/// Plain text handed to the document in one piece, in bytes. The document
/// engine lays out a block of text in a time that grows with the square of
/// its length: a long message is displayed as many short blocks.
const TEXT_BLOCK_BYTES: usize = 2048;

/// Longest line kept in one block when it has no line break to be cut at.
const TEXT_LINE_BYTES: usize = 4 * TEXT_BLOCK_BYTES;

/// Cuts a plain text into blocks that stack back into the same text.
///
/// A cut falls on the line break that ends a line of text: the break is
/// dropped, and stacking the two blocks draws it again. The blank lines that
/// follow open the next block. A line with no break for [`TEXT_LINE_BYTES`]
/// is cut after a space, or failing that between two characters.
#[must_use]
pub fn text_blocks(text: &str) -> Vec<&str> {
    // A block never ends with a break, whose drawing at the very end of a
    // block is not certain: it ends with the last character of a line.
    let line_end = |bytes: &[u8], index: usize| {
        bytes[index] == b'\n' && index > 0 && bytes[index - 1] != b'\n' && index + 1 < bytes.len()
    };
    let mut blocks = Vec::new();
    let mut rest = text;
    while rest.len() > TEXT_BLOCK_BYTES {
        let bytes = rest.as_bytes();
        let line_limit = TEXT_LINE_BYTES.min(bytes.len());
        // The last break of the block, or else the first one after it.
        let at_break = (0..TEXT_BLOCK_BYTES)
            .rev()
            .find(|index| line_end(bytes, *index))
            .or_else(|| (TEXT_BLOCK_BYTES..line_limit).find(|index| line_end(bytes, *index)));
        if let Some(index) = at_break {
            blocks.push(&rest[..index]);
            rest = &rest[index + 1..];
            continue;
        }
        if bytes.len() <= TEXT_LINE_BYTES {
            break;
        }
        let mut cut = bytes[..TEXT_LINE_BYTES]
            .iter()
            .rposition(|byte| *byte == b' ')
            .map_or(TEXT_LINE_BYTES, |space| space + 1);
        while !rest.is_char_boundary(cut) {
            cut -= 1;
        }
        blocks.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    if !rest.is_empty() || blocks.is_empty() {
        blocks.push(rest);
    }
    blocks
}

impl MailBody {
    /// Builds the displayable body from a message prepared by `kaap-render`.
    ///
    /// `prefer_text` asks for the plain-text version even when the message has
    /// an HTML part.
    #[must_use]
    pub fn from_embedded(mail: &EmbeddedMail, prefer_text: bool) -> Self {
        let has_html = mail.had_html_body && mail.html_refusal.is_none();
        Self {
            html: if has_html {
                mail.html.clone()
            } else {
                String::new()
            },
            text: mail.plain_text.clone(),
            show_text: prefer_text || !has_html,
            html_refusal: mail.html_refusal,
            text_truncated: mail.plain_text_truncated,
        }
    }

    /// Why the formatted version is withheld, when `kaap-render` refused it.
    #[must_use]
    pub const fn html_refusal(&self) -> Option<HtmlRefusal> {
        self.html_refusal
    }

    /// Whether the plain text is only the beginning of the message.
    #[must_use]
    pub const fn text_truncated(&self) -> bool {
        self.text_truncated
    }

    /// Whether the message offers both an HTML and a plain-text display.
    #[must_use]
    pub const fn has_html(&self) -> bool {
        !self.html.is_empty()
    }

    /// Whether the plain-text version is the one displayed.
    #[must_use]
    pub const fn shows_text(&self) -> bool {
        self.show_text
    }

    pub(crate) fn html(&self) -> &str {
        &self.html
    }

    /// The plain text, cut into the blocks the reading pane displays.
    pub(crate) fn text_blocks(&self) -> Vec<&str> {
        text_blocks(&self.text)
    }
}

/// State of the last synchronization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncView {
    /// No synchronization ran since the application started.
    Idle,
    /// A synchronization is running.
    Running,
    /// The last synchronization succeeded.
    Synced {
        /// Time of that synchronization, ready for display.
        at: String,
    },
    /// The last synchronization failed. Local mail stays readable.
    Failed {
        /// Short statement, for example the unreachable server.
        title: String,
        /// Technical error text.
        detail: String,
        /// Whether the reader asked to see `detail`.
        show_detail: bool,
    },
}

/// Keyboard focus the screen must give once.
///
/// Blitz has no call to focus an element. The screen therefore mounts the
/// target again with `autofocus`, and `token` tells it when to do so. A request
/// is served once: showing the same view again never moves the focus.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FocusRequest {
    /// Element to focus.
    pub target: FocusTarget,
    /// Changes every time focus must be given again.
    pub token: u32,
}

/// Element that can receive keyboard focus on request.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FocusTarget {
    /// The search field.
    #[default]
    Search,
    /// The message row with this key.
    Row(String),
    /// The default button of the link confirmation.
    Dialog,
}

/// What the reader did on the inbox screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxAction {
    /// Collapse or expand the sidebar.
    ToggleSidebar,
    /// List another folder.
    SelectFolder(String),
    /// The search text changed.
    SetQuery(String),
    /// Another filter was chosen.
    SetFilter(ListFilter),
    /// Open the message with this key.
    OpenMessage(String),
    /// Open the message after the selected one.
    SelectNext,
    /// Open the message before the selected one.
    SelectPrevious,
    /// Show the next page of the list.
    NextPage,
    /// Show the previous page of the list.
    PreviousPage,
    /// Synchronize now.
    SyncNow,
    /// Show or hide the technical detail of a failed synchronization.
    ToggleSyncDetail,
    /// Load the remote resources of the open message.
    ShowRemoteContent,
    /// Switch between the HTML and the plain-text display.
    TogglePlainText,
    /// Load the body of the open message again.
    RetryMessage,
    /// Open the link awaiting confirmation in the system browser.
    ConfirmLink,
    /// Dismiss the link awaiting confirmation.
    CancelLink,
    /// The reader clicked in the search field and is typing there.
    SearchFocused,
    /// The reader clicked somewhere that takes no keyboard focus: give it
    /// back to the list, or the shortcuts would stop working.
    RestoreFocus,
    /// Give keyboard focus to the search field.
    FocusSearch,
    /// Give keyboard focus back to the message list.
    FocusList,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text the blocks draw: a line break between two of them.
    fn stacked(blocks: &[&str]) -> String {
        blocks.join("\n")
    }

    #[test]
    fn a_short_text_is_one_block() {
        assert_eq!(text_blocks(""), vec![""]);
        assert_eq!(text_blocks("one\n\ntwo\n"), vec!["one\n\ntwo\n"]);
    }

    #[test]
    fn a_long_text_is_cut_at_line_breaks_and_reads_the_same() {
        let text = "A line of plain text.\n".repeat(5_000) + "\n\nA last paragraph.";
        let blocks = text_blocks(&text);
        assert!(blocks.len() > 40, "{} blocks", blocks.len());
        assert!(blocks.iter().all(|block| block.len() <= TEXT_BLOCK_BYTES));
        // No block ends with a break, the last one aside.
        assert!(
            blocks[..blocks.len() - 1]
                .iter()
                .all(|block| !block.ends_with('\n'))
        );
        assert_eq!(stacked(&blocks), text);
    }

    #[test]
    fn blank_lines_are_never_cut_through() {
        let text = "Paragraph of words.\n\n".repeat(2_000);
        let blocks = text_blocks(&text);
        assert!(blocks.len() > 10);
        assert!(blocks.iter().all(|block| block.len() <= TEXT_BLOCK_BYTES));
        // The blank line opens the next block: no paragraph is cut.
        assert!(
            blocks[1..]
                .iter()
                .all(|block| block.starts_with("\nParagraph"))
        );
        assert_eq!(stacked(&blocks), text);
    }

    #[test]
    fn a_line_without_end_is_cut_between_words_or_characters() {
        let words = "word ".repeat(10_000);
        let blocks = text_blocks(&words);
        assert!(blocks.len() > 4);
        assert!(blocks.iter().all(|block| block.len() <= TEXT_LINE_BYTES));
        assert!(blocks[0].ends_with(' '));
        assert_eq!(blocks.concat(), words);

        let unbroken = "é漢🙂".repeat(10_000);
        let blocks = text_blocks(&unbroken);
        assert!(blocks.iter().all(|block| block.len() <= TEXT_LINE_BYTES));
        assert_eq!(blocks.concat(), unbroken);

        // Nothing but line breaks.
        let breaks = "\n".repeat(50_000);
        assert_eq!(text_blocks(&breaks).concat(), breaks);
    }
}

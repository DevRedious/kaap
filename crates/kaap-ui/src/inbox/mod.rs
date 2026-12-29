//! Inbox screen: view models received from the composition root, actions
//! emitted back to it, and the presentational components in between.
//!
//! Nothing here reads a database, a keyring or the network. The screen draws
//! what the view model says and reports what the reader did.

mod labels;
mod screen;

use kaap_render::EmbeddedMail;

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
}

impl MailBody {
    /// Builds the displayable body from a message prepared by `kaap-render`.
    ///
    /// `prefer_text` asks for the plain-text version even when the message has
    /// an HTML part.
    #[must_use]
    pub fn from_embedded(mail: &EmbeddedMail, prefer_text: bool) -> Self {
        Self {
            html: if mail.had_html_body {
                mail.html.clone()
            } else {
                String::new()
            },
            text: mail.plain_text.clone(),
            show_text: prefer_text || !mail.had_html_body,
        }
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

    pub(crate) fn text(&self) -> &str {
        &self.text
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

//! Components of the inbox screen.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use kaap_render::HtmlRefusal;

use super::{
    AppView, EmptyReason, FocusRequest, FocusTarget, FolderView, InboxAction, InboxLabels,
    InboxView, LinkPromptView, LinkWarning, ListFilter, ListState, ListView, MessageHeaderView,
    MessageView, Notice, ReadingView, RemoteContent, SyncView,
};
use crate::components::{
    Avatar, AvatarTone, Badge, BadgeTone, Banner, BannerTone, Button, ButtonVariant, Callout,
    FilterChip, FolderItem, IconButton, Kbd, LinkButton, LinkTone, MessageRow, SearchField,
};
use crate::icons::{BrandMark, Icon, IconName};
use crate::theme::Token;

/// Whole application window: starting notice, blocking notice, or the inbox.
#[component]
pub fn AppScreen(
    /// What to show.
    view: AppView,
    /// Texts of the screen.
    #[props(default)]
    labels: InboxLabels,
    /// Called with every action of the reader.
    #[props(default)]
    onaction: EventHandler<InboxAction>,
) -> Element {
    match view {
        AppView::Starting => rsx! {
            div { class: "k-notice", role: "status",
                div { class: "k-notice__title", "KAAP" }
                div { class: "k-notice__text", "{labels.list_loading}" }
            }
        },
        AppView::Unavailable(notice) => rsx! {
            NoticeScreen { notice }
        },
        AppView::Inbox(view) => rsx! {
            InboxScreen { view: *view, labels, onaction }
        },
    }
}

#[component]
fn NoticeScreen(notice: Notice) -> Element {
    rsx! {
        div { class: "k-notice", role: "alert",
            Icon { name: IconName::WarningCircleFill, color: Token::StatusWarning, size: 28 }
            h1 { class: "k-notice__title", "{notice.title}" }
            p { class: "k-notice__text", "{notice.text}" }
            if let Some(detail) = notice.detail {
                pre { class: "k-notice__detail", "{detail}" }
            }
        }
    }
}

/// Keys under which the focusable targets are mounted.
///
/// Blitz gives focus when an element with `autofocus` is created, so serving a
/// request means changing the key of its target. Each key changes only when a
/// new request names its element: an element that is merely drawn again, or
/// taken out and put back (a list being reloaded), keeps its key, carries no
/// `autofocus` and therefore never takes the focus from where the reader is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct FocusKeys {
    served: Option<u32>,
    search: u32,
    row: Option<(String, u32)>,
    dialog: u32,
}

impl FocusKeys {
    /// Records `request`. Returns its target if it was not served yet.
    fn serve(&mut self, request: &FocusRequest) -> Option<FocusTarget> {
        if self.served == Some(request.token) {
            return None;
        }
        self.served = Some(request.token);
        match &request.target {
            FocusTarget::Search => self.search = request.token,
            FocusTarget::Row(key) => self.row = Some((key.clone(), request.token)),
            FocusTarget::Dialog => self.dialog = request.token,
        }
        Some(request.target.clone())
    }
}

/// Inbox: sidebar, message list and reading pane.
#[component]
pub fn InboxScreen(
    /// Everything to draw.
    view: InboxView,
    /// Texts of the screen.
    #[props(default)]
    labels: InboxLabels,
    /// Called with every action of the reader.
    #[props(default)]
    onaction: EventHandler<InboxAction>,
) -> Element {
    let class = if view.sidebar_collapsed {
        "k-app k-app--collapsed"
    } else {
        "k-app"
    };
    let prompt_open = view.link_prompt.is_some();
    let focus_keys = use_hook(|| Rc::new(RefCell::new(FocusKeys::default())));
    let fresh = focus_keys.borrow_mut().serve(&view.focus);
    let keys = focus_keys.borrow().clone();
    rsx! {
        div {
            class: "{class}",
            // Blitz takes the focus away on any click outside a text field,
            // buttons included, and a key pressed without focus never reaches
            // this screen. Every such click therefore asks for the focus back.
            onclick: move |_| onaction.call(InboxAction::RestoreFocus),
            onkeydown: move |event| {
                // Blitz hands the event to every ancestor in turn and Dioxus
                // bubbles each time: without this, the handler runs once per
                // ancestor. Default actions (typing, Tab) are not affected.
                event.stop_propagation();
                if let Some(action) = shortcut(&event, prompt_open) {
                    event.prevent_default();
                    onaction.call(action);
                }
            },
            Sidebar {
                account_initials: view.account.initials.clone(),
                account_name: view.account.name.clone(),
                account_address: view.account.address.clone(),
                folders: view.folders.clone(),
                collapsed: view.sidebar_collapsed,
                sync: view.sync.clone(),
                labels,
                onaction,
            }
            MessageList {
                list: view.list.clone(),
                sync: view.sync.clone(),
                search_key: keys.search,
                search_autofocus: fresh == Some(FocusTarget::Search),
                row_key: keys.row.clone(),
                row_autofocus: matches!(fresh, Some(FocusTarget::Row(_))),
                labels,
                onaction,
            }
            ReadingPane { reading: view.reading.clone(), labels, onaction }
            if let Some(prompt) = view.link_prompt.clone() {
                LinkPrompt {
                    prompt,
                    focus_key: keys.dialog,
                    autofocus: fresh == Some(FocusTarget::Dialog),
                    labels,
                    onaction,
                }
            }
        }
    }
}

/// Whether two texts read the same, whatever their case and outer spaces.
fn same_text(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Maps a key pressed anywhere on the screen to an action.
fn shortcut(event: &KeyboardEvent, prompt_open: bool) -> Option<InboxAction> {
    let modifiers = event.modifiers();
    if modifiers.ctrl() || modifiers.alt() || modifiers.meta() {
        return None;
    }
    if prompt_open {
        return (event.key() == Key::Escape).then_some(InboxAction::CancelLink);
    }
    match event.key() {
        Key::ArrowDown => Some(InboxAction::SelectNext),
        Key::ArrowUp => Some(InboxAction::SelectPrevious),
        Key::Character(text) => match text.as_str() {
            "j" | "J" => Some(InboxAction::SelectNext),
            "k" | "K" => Some(InboxAction::SelectPrevious),
            "/" => Some(InboxAction::FocusSearch),
            _ => None,
        },
        _ => None,
    }
}

#[component]
fn Sidebar(
    account_initials: String,
    account_name: String,
    account_address: String,
    folders: Vec<FolderView>,
    collapsed: bool,
    sync: SyncView,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    let toggle_label = if collapsed {
        labels.expand_sidebar
    } else {
        labels.collapse_sidebar
    };
    let (sync_icon, sync_color, sync_text, sync_class) = match &sync {
        SyncView::Idle => (
            IconName::ClockCounterClockwise,
            Token::TextMuted,
            labels.sync_idle.to_string(),
            "k-sync",
        ),
        SyncView::Running => (
            IconName::ArrowsClockwise,
            Token::TextSecondary,
            labels.sync_running.to_string(),
            "k-sync",
        ),
        SyncView::Synced { at } => (
            IconName::CheckCircleFill,
            Token::AccentDefault,
            format!("{} {at}", labels.sync_done),
            "k-sync",
        ),
        SyncView::Failed { .. } => (
            IconName::WarningCircleFill,
            Token::StatusDanger,
            labels.sync_failed.to_string(),
            "k-sync k-sync--failed",
        ),
    };
    rsx! {
        nav { class: "k-sidebar", aria_label: "{labels.sidebar}",
            div { class: "k-sidebar__head",
                span { class: "k-sidebar__logo",
                    BrandMark {}
                    if !collapsed {
                        span { class: "k-sidebar__brand", aria_hidden: "true", "KAAP" }
                    }
                }
                IconButton {
                    icon: IconName::SidebarSimple,
                    label: toggle_label.to_string(),
                    onpress: move |()| onaction.call(InboxAction::ToggleSidebar),
                }
            }
            if !collapsed {
                div { class: "k-sidebar__heading", "{labels.account_heading}" }
            }
            div { class: "k-sidebar__account",
                Avatar {
                    initials: account_initials,
                    name: account_name.clone(),
                    tone: AvatarTone::Neutral,
                    small: true,
                }
                if !collapsed {
                    div { class: "k-sidebar__identity",
                        span { class: "k-sidebar__name", "{account_name}" }
                        // An account without a name of its own is named by its
                        // address: once is enough.
                        if !same_text(&account_name, &account_address) {
                            span { class: "k-sidebar__address", "{account_address}" }
                        }
                    }
                }
            }
            if !collapsed {
                div { class: "k-sidebar__heading", "{labels.folders_heading}" }
            }
            div { class: "k-sidebar__folders",
                for folder in folders {
                    FolderItem {
                        key: "{folder.key}",
                        icon: folder.icon,
                        label: folder.label.clone(),
                        count: Some(folder.unread),
                        selected: folder.selected,
                        collapsed,
                        onpress: {
                            let key = folder.key.clone();
                            move |()| onaction.call(InboxAction::SelectFolder(key.clone()))
                        },
                    }
                }
            }
            div { class: "{sync_class}", role: "status",
                Icon { name: sync_icon, color: sync_color, size: 18 }
                if collapsed {
                    span { class: "k-sr-only", "{sync_text}" }
                } else {
                    span { class: "k-sync__text", "{sync_text}" }
                }
            }
        }
    }
}

#[component]
fn MessageList(
    list: ListView,
    sync: SyncView,
    search_key: u32,
    search_autofocus: bool,
    row_key: Option<(String, u32)>,
    row_autofocus: bool,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    let syncing = sync == SyncView::Running;
    rsx! {
        section { class: "k-list", aria_label: "{list.title}",
            header { class: "k-list__head",
                h1 { class: "k-list__title", "{list.title}" }
                if list.unread > 0 {
                    span { class: "k-list__unread", "{list.unread} {labels.unread_suffix}" }
                }
                span { class: "k-list__spacer" }
                IconButton {
                    icon: IconName::ArrowsClockwise,
                    label: labels.sync_now.to_string(),
                    disabled: syncing,
                    onpress: move |()| onaction.call(InboxAction::SyncNow),
                }
            }
            div { class: "k-list__search",
                for token in [search_key] {
                    SearchField {
                        key: "search-{token}",
                        label: labels.search.to_string(),
                        value: list.query.clone(),
                        placeholder: labels.search.to_string(),
                        shortcut: Some("/".to_string()),
                        autofocus: search_autofocus,
                        oninput: move |text| onaction.call(InboxAction::SetQuery(text)),
                        onentered: move |()| onaction.call(InboxAction::SearchFocused),
                        onsurround: move |()| onaction.call(InboxAction::FocusSearch),
                        onkeydown: move |event: KeyboardEvent| {
                            match event.key() {
                                Key::Escape => {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    onaction.call(InboxAction::SetQuery(String::new()));
                                }
                                Key::ArrowDown | Key::Enter => {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    onaction.call(InboxAction::FocusList);
                                }
                                _ => event.stop_propagation(),
                            }
                        },
                    }
                }
            }
            div { class: "k-list__filters", role: "group", aria_label: "{labels.filters}",
                FilterChip {
                    label: labels.filter_all.to_string(),
                    selected: list.filter == ListFilter::All,
                    onpress: move |()| onaction.call(InboxAction::SetFilter(ListFilter::All)),
                }
                FilterChip {
                    label: labels.filter_unread.to_string(),
                    selected: list.filter == ListFilter::Unread,
                    onpress: move |()| onaction.call(InboxAction::SetFilter(ListFilter::Unread)),
                }
                FilterChip {
                    label: labels.filter_attachments.to_string(),
                    selected: list.filter == ListFilter::Attachments,
                    onpress: move |()| onaction.call(InboxAction::SetFilter(ListFilter::Attachments)),
                }
            }
            if let SyncView::Failed { title, detail, show_detail } = sync {
                div { class: "k-list__banner",
                    Banner {
                        title,
                        text: labels.sync_failed_text.to_string(),
                        tone: BannerTone::Danger,
                        icon: Some(IconName::WifiSlash),
                        LinkButton {
                            label: labels.retry_now.to_string(),
                            tone: LinkTone::Danger,
                            onpress: move |()| onaction.call(InboxAction::SyncNow),
                        }
                        LinkButton {
                            label: if show_detail {
                                labels.hide_detail.to_string()
                            } else {
                                labels.show_detail.to_string()
                            },
                            tone: LinkTone::Quiet,
                            onpress: move |()| onaction.call(InboxAction::ToggleSyncDetail),
                        }
                    }
                    if show_detail {
                        pre { class: "k-list__detail", "{detail}" }
                    }
                }
            }
            div { class: "k-list__scroll",
                match list.state {
                    ListState::Loading => rsx! {
                        div { class: "k-empty", role: "status",
                            div { class: "k-empty__text", "{labels.list_loading}" }
                        }
                    },
                    ListState::Empty(reason) => {
                        let (title, text) = match reason {
                            EmptyReason::NoMessages => (labels.empty_title, labels.empty_text),
                            EmptyReason::NoMatch => (labels.no_match_title, labels.no_match_text),
                            EmptyReason::NoSearchHit => (labels.no_hit_title, labels.no_hit_text),
                        };
                        rsx! {
                            div { class: "k-empty", role: "status",
                                Icon { name: IconName::Tray, color: Token::TextMuted, size: 28 }
                                div { class: "k-empty__title", "{title}" }
                                div { class: "k-empty__text", "{text}" }
                            }
                        }
                    }
                    ListState::Error(message) => rsx! {
                        div { class: "k-empty", role: "alert",
                            Icon {
                                name: IconName::WarningCircleFill,
                                color: Token::StatusDanger,
                                size: 28,
                            }
                            div { class: "k-empty__title", "{labels.list_error_title}" }
                            div { class: "k-empty__text", "{message}" }
                        }
                    },
                    ListState::Ready(rows) => rsx! {
                        div { class: "k-list__rows", role: "list", aria_label: "{labels.messages}",
                            for row in rows {
                                {
                                    let focus_token = row_key
                                        .as_ref()
                                        .filter(|(key, _)| *key == row.key)
                                        .map(|(_, token)| *token);
                                    let node_key = match focus_token {
                                        Some(token) => format!("{}-{token}", row.key),
                                        None => row.key.clone(),
                                    };
                                    let subject = if row.subject.trim().is_empty() {
                                        labels.no_subject.to_string()
                                    } else {
                                        row.subject.clone()
                                    };
                                    let key = row.key.clone();
                                    rsx! {
                                        MessageRow {
                                            key: "{node_key}",
                                            sender: row.sender.clone(),
                                            subject,
                                            preview: row.preview.clone(),
                                            time: row.time.clone(),
                                            unread: row.unread,
                                            flagged: row.flagged,
                                            has_attachment: row.has_attachment,
                                            selected: row.selected,
                                            unread_label: labels.unread.to_string(),
                                            attachment_label: labels.attachment.to_string(),
                                            flagged_label: labels.flagged.to_string(),
                                            max_chars: 48,
                                            autofocus: row_autofocus && focus_token.is_some(),
                                            onpress: move |()| {
                                                onaction.call(InboxAction::OpenMessage(key.clone()));
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    },
                }
            }
            if list.page.total > 0 {
                footer { class: "k-list__foot",
                    IconButton {
                        icon: IconName::CaretLeft,
                        label: labels.previous_page.to_string(),
                        disabled: !list.page.has_previous(),
                        onpress: move |()| onaction.call(InboxAction::PreviousPage),
                    }
                    span { class: "k-list__range",
                        "{list.page.first}\u{2013}{list.page.last} {labels.page_of} {list.page.total}"
                    }
                    IconButton {
                        icon: IconName::CaretRight,
                        label: labels.next_page.to_string(),
                        disabled: !list.page.has_next(),
                        onpress: move |()| onaction.call(InboxAction::NextPage),
                    }
                    span { class: "k-list__spacer" }
                    span { class: "k-list__hint",
                        Kbd { label: "J".to_string() }
                        Kbd { label: "K".to_string() }
                        span { "{labels.browse_hint}" }
                    }
                }
            }
        }
    }
}

#[component]
fn ReadingPane(
    reading: ReadingView,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    let toggle = match &reading {
        ReadingView::Ready(message) if message.body.has_html() => Some(message.body.shows_text()),
        _ => None,
    };
    // A new message is read from its first line: the scrolling container is
    // mounted again, since Blitz keeps the position of a container it reuses.
    let scroll_key = match &reading {
        ReadingView::Nothing => String::new(),
        ReadingView::Loading(header) | ReadingView::Error { header, .. } => header.key.clone(),
        ReadingView::Ready(message) => message.header.key.clone(),
    };
    rsx! {
        section { class: "k-reading", aria_label: "{labels.body}",
            header { class: "k-reading__bar",
                if let Some(shows_text) = toggle {
                    Button {
                        label: if shows_text {
                            labels.formatted.to_string()
                        } else {
                            labels.plain_text.to_string()
                        },
                        variant: ButtonVariant::Secondary,
                        icon: Some(IconName::FileText),
                        onpress: move |()| onaction.call(InboxAction::TogglePlainText),
                    }
                }
                span { class: "k-list__spacer" }
                Badge {
                    label: labels.stored_encrypted.to_string(),
                    tone: BadgeTone::Accent,
                    icon: Some(IconName::LockSimpleFill),
                    large: true,
                }
            }
            for key in [scroll_key] {
                div { key: "scroll-{key}", class: "k-reading__scroll",
                    ReadingBody { reading: reading.clone(), labels, onaction }
                }
            }
        }
    }
}

#[component]
fn ReadingBody(
    reading: ReadingView,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    match reading {
        ReadingView::Nothing => rsx! {
            div { class: "k-empty", role: "status",
                Icon { name: IconName::Tray, color: Token::TextMuted, size: 28 }
                div { class: "k-empty__title", "{labels.nothing_title}" }
                div { class: "k-empty__text", "{labels.nothing_text}" }
            }
        },
        ReadingView::Loading(header) => rsx! {
            MessageHeader { header, labels }
            div { class: "k-reading__status", role: "status", "{labels.message_loading}" }
        },
        ReadingView::Error { header, message } => rsx! {
            MessageHeader { header, labels }
            Banner {
                title: labels.message_error_title.to_string(),
                text: message,
                tone: BannerTone::Warning,
                icon: Some(IconName::WarningFill),
                LinkButton {
                    label: labels.retry.to_string(),
                    tone: LinkTone::Accent,
                    onpress: move |()| onaction.call(InboxAction::RetryMessage),
                }
            }
        },
        ReadingView::Ready(message) => rsx! {
            OpenMessage { message: *message, labels, onaction }
        },
    }
}

#[component]
fn MessageHeader(header: MessageHeaderView, labels: InboxLabels) -> Element {
    let subject = if header.subject.trim().is_empty() {
        labels.no_subject.to_string()
    } else {
        header.subject.clone()
    };
    rsx! {
        h2 { class: "k-reading__subject", "{subject}" }
        div { class: "k-reading__meta",
            Avatar {
                initials: header.initials.clone(),
                name: header.sender_name.clone(),
                tone: AvatarTone::Accent,
            }
            div { class: "k-reading__who",
                div { class: "k-reading__sender",
                    span { class: "k-reading__name", "{header.sender_name}" }
                    if !same_text(&header.sender_address, &header.sender_name) {
                        span { class: "k-reading__address", "{header.sender_address}" }
                    }
                }
                if !header.recipients.is_empty() {
                    div { class: "k-reading__to", "{labels.to} {header.recipients}" }
                }
            }
            div { class: "k-reading__dates",
                span { "{header.date_primary}" }
                span { "{header.date_secondary}" }
            }
        }
    }
}

// Keys of the parts of an open message: a part keeps its identity when the
// parts around it come and go.
const PART_HEADER: &str = "header";
const PART_REMOTE: &str = "remote";
const PART_TEXT: &str = "text";
const PART_HTML: &str = "html";
const PART_ATTACHMENTS: &str = "attachments";

/// One-line note above the body of a message.
fn notice(key: &'static str, text: &'static str) -> Element {
    rsx! {
        Callout { key: "{key}", text: text.to_string(), icon: IconName::FileText }
    }
}

#[component]
fn OpenMessage(
    message: MessageView,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    // Only the parts that exist are handed to the document. An empty slot
    // would still be a child of the pane, with the gap that goes around one.
    let mut parts: Vec<Element> = vec![rsx! {
        MessageHeader { key: "{PART_HEADER}", header: message.header.clone(), labels }
    }];
    match message.remote {
        RemoteContent::None => {}
        RemoteContent::Blocked => parts.push(rsx! {
            Callout { key: "{PART_REMOTE}", text: labels.remote_blocked.to_string(), icon: IconName::Image,
                LinkButton {
                    label: labels.show_images.to_string(),
                    tone: LinkTone::Accent,
                    onpress: move |()| onaction.call(InboxAction::ShowRemoteContent),
                }
            }
        }),
        RemoteContent::Shown => parts.push(rsx! {
            Callout { key: "{PART_REMOTE}", text: labels.remote_shown.to_string(), icon: IconName::Image }
        }),
    }
    match message.body.html_refusal() {
        None => {}
        Some(HtmlRefusal::TooLarge) => parts.push(notice("refusal", labels.html_too_large)),
        Some(HtmlRefusal::TooComplex) => parts.push(notice("refusal", labels.html_too_complex)),
    }
    if message.body.shows_text() {
        if message.body.text_truncated() {
            parts.push(notice("truncated", labels.text_truncated));
        }
        // One block per stretch of text: the document engine lays out a long
        // text in a time that grows with the square of its length.
        parts.push(rsx! {
            div { key: "{PART_TEXT}", class: "k-mail k-mail--text", aria_label: "{labels.body}",
                for (index, block) in message.body.text_blocks().into_iter().enumerate() {
                    div { key: "{index}", class: "k-mail__block", "{block}" }
                }
            }
        });
    } else {
        // The fragment comes from `kaap-render`: no style sheet, no class,
        // no identifier, and no remote address unless the reader allowed it.
        parts.push(rsx! {
            div { key: "{PART_HTML}", class: "k-mail k-mail--paper", "data-theme": "light",
                div {
                    class: "k-mail__html",
                    aria_label: "{labels.body}",
                    dangerous_inner_html: "{message.body.html()}",
                }
            }
        });
    }
    if !message.attachments.is_empty() {
        parts.push(rsx! {
            div {
                key: "{PART_ATTACHMENTS}",
                class: "k-attachments",
                role: "list",
                aria_label: "{labels.attachments}",
                for attachment in message.attachments {
                    div { class: "k-attachment", role: "listitem",
                        Icon { name: IconName::Paperclip, color: Token::TextSecondary, size: 18 }
                        span { class: "k-attachment__text",
                            span { class: "k-attachment__name", "{attachment.name}" }
                            span { class: "k-attachment__size", "{attachment.size}" }
                        }
                    }
                }
            }
        });
    }
    rsx! {
        {parts.into_iter()}
    }
}

#[component]
fn LinkPrompt(
    prompt: LinkPromptView,
    focus_key: u32,
    autofocus: bool,
    labels: InboxLabels,
    onaction: EventHandler<InboxAction>,
) -> Element {
    let url = prompt.url;
    let warnings: Vec<String> = prompt
        .warnings
        .into_iter()
        .map(|warning| match warning {
            LinkWarning::TextShowsOtherDomain { shown } => {
                format!("{} {shown}", labels.link_warn_text)
            }
            LinkWarning::Credentials => labels.link_warn_credentials.to_string(),
            LinkWarning::Punycode => labels.link_warn_punycode.to_string(),
        })
        .collect();
    rsx! {
        div { class: "k-overlay",
            div { class: "k-overlay__backdrop" }
            div {
                class: "k-dialog",
                role: "alertdialog",
                aria_label: "{labels.link_title}",
                h2 { class: "k-dialog__title", "{labels.link_title}" }
                p { class: "k-dialog__text", "{labels.link_text}" }
                if !prompt.host.is_empty() {
                    div { class: "k-dialog__host",
                        span { class: "k-dialog__label", "{labels.link_host}" }
                        span { class: "k-dialog__domain", "{prompt.host}" }
                    }
                }
                if !warnings.is_empty() {
                    // One block for every warning: three separate banners
                    // would not fit in the smallest window.
                    div { class: "k-banner k-banner--warning", role: "alert",
                        div { class: "k-banner__title",
                            Icon {
                                name: IconName::WarningFill,
                                color: Token::StatusWarning,
                                size: 20,
                            }
                            span { "{labels.link_warning}" }
                        }
                        for text in warnings {
                            div { key: "{text}", class: "k-banner__text", "{text}" }
                        }
                    }
                }
                div { class: "k-dialog__host",
                    span { class: "k-dialog__label", "{labels.link_address}" }
                    div { class: "k-dialog__url", "{url}" }
                }
                div { class: "k-dialog__actions",
                    for token in [focus_key] {
                        button {
                            key: "cancel-{token}",
                            class: "k-btn k-btn--secondary k-focusable",
                            r#type: "button",
                            autofocus: if autofocus { "true" },
                            onclick: move |_| onaction.call(InboxAction::CancelLink),
                            "{labels.link_cancel}"
                        }
                    }
                    Button {
                        label: labels.link_open.to_string(),
                        variant: ButtonVariant::Primary,
                        onpress: move |()| onaction.call(InboxAction::ConfirmLink),
                    }
                }
            }
        }
    }
}

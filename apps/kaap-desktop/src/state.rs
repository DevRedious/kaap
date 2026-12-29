//! State of the application window and its two transitions.
//!
//! [`AppState::begin`] applies what the reader did and returns the work to run
//! in the background. [`AppState::finish`] applies an answer from the backend.
//! Both are synchronous and cheap, so the interface thread never waits, and
//! [`AppState::view`] turns the state into what `kaap-ui` draws.

use std::sync::Arc;

use chrono::{DateTime, FixedOffset};
use kaap_core::MessageFilter;
use kaap_domain::{Account, FolderId, FolderRole, MessageId, MessageSummary, Timestamp};
use kaap_render::EmbeddedMail;
use kaap_ui::icons::IconName;
use kaap_ui::inbox::{
    AccountView, AppView, AttachmentView, EmptyReason, FocusRequest, FocusTarget, FolderView,
    InboxAction, InboxView, LinkPromptView, ListFilter, ListState, ListView, MailBody,
    MessageHeaderView, MessageRowView, MessageView, Notice, PAGE_SIZE, PageView, ReadingView,
    RemoteContent, SyncView,
};

use crate::backend::{
    FolderEntry, Job, JobResult, ListPage, ListRequest, LoadedMessage, MessageFailure, Started,
    SyncFailure,
};
use crate::format::{clock_time, display_name, header_dates, human_size, initials, list_time};
use crate::link::inspect;
use crate::net::RemoteGate;

/// What the window shows and everything needed to answer the reader.
#[derive(Debug)]
pub enum AppState {
    /// The profile is being opened.
    Starting,
    /// The inbox cannot be shown.
    Unavailable(Notice),
    /// The inbox of the configured account.
    Inbox(Box<InboxState>),
}

/// Content of the list column.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ListData {
    Loading,
    Failed(String),
    Ready {
        rows: Vec<MessageSummary>,
        total: u32,
    },
}

/// Content of the reading pane.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reading {
    Nothing,
    Loading(MessageSummary),
    Failed {
        summary: MessageSummary,
        failure: MessageFailure,
    },
    Ready {
        summary: MessageSummary,
        raw: Arc<[u8]>,
        mail: EmbeddedMail,
        remote_shown: bool,
        plain_text: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SyncState {
    Idle,
    Running,
    Done(Timestamp),
    Failed {
        title: String,
        detail: String,
        show_detail: bool,
    },
}

/// Row to open once a requested page arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    Keep,
    First,
    Last,
}

/// State of the inbox screen.
#[derive(Debug)]
pub struct InboxState {
    gate: Arc<RemoteGate>,
    account: Account,
    host: Option<String>,
    folders: Vec<FolderEntry>,
    folder: Option<FolderId>,
    filter: ListFilter,
    query: String,
    offset: u32,
    list: ListData,
    list_generation: u64,
    landing: Landing,
    focus_on_arrival: bool,
    reading: Reading,
    reading_generation: u64,
    sync: SyncState,
    collapsed: bool,
    link: Option<String>,
    focus: FocusRequest,
}

impl AppState {
    /// State of a window whose profile is still being opened.
    #[must_use]
    pub const fn starting() -> Self {
        Self::Starting
    }

    /// Applies the answer to [`Job::Start`] and the account it found.
    fn started(
        gate: &Arc<RemoteGate>,
        outcome: Result<Option<Started>, String>,
    ) -> (Self, Vec<Job>) {
        match outcome {
            Ok(Some(started)) => {
                let mut inbox = InboxState::new(Arc::clone(gate), started);
                let jobs = vec![inbox.list_job(), inbox.sync_job()];
                (Self::Inbox(Box::new(inbox)), jobs)
            }
            Ok(None) => (
                Self::Unavailable(Notice {
                    title: "Aucun compte configuré".to_string(),
                    text: "KAAP n'a encore aucun compte mail sur cet appareil. L'ajout de compte \
                           depuis l'application arrive avec l'écran d'accueil ; en attendant, il \
                           se fait en ligne de commande."
                        .to_string(),
                    detail: Some(
                        "kaap-cli account add --email <adresse> --host <serveur IMAP>".to_string(),
                    ),
                }),
                Vec::new(),
            ),
            Err(detail) => (
                Self::Unavailable(Notice {
                    title: "Lecture du profil impossible".to_string(),
                    text: "KAAP n'a pas pu lire les comptes de sa base locale.".to_string(),
                    detail: Some(detail),
                }),
                Vec::new(),
            ),
        }
    }

    /// Applies what the reader did. Returns the work to run in the background.
    pub fn begin(&mut self, action: InboxAction) -> Vec<Job> {
        match self {
            Self::Inbox(inbox) => inbox.begin(action),
            Self::Starting | Self::Unavailable(_) => Vec::new(),
        }
    }

    /// Applies an answer from the backend. Returns follow-up work.
    pub fn finish(&mut self, gate: &Arc<RemoteGate>, result: JobResult) -> Vec<Job> {
        match (&mut *self, result) {
            (Self::Starting, JobResult::Started(outcome)) => {
                let (next, jobs) = Self::started(gate, outcome);
                *self = next;
                jobs
            }
            (Self::Inbox(inbox), result) => inbox.finish(result),
            _ => Vec::new(),
        }
    }

    /// Records a link clicked in a mail: it waits for the reader's confirmation.
    pub fn link_requested(&mut self, url: String) {
        if let Self::Inbox(inbox) = self {
            inbox.link = Some(url);
            inbox.refocus();
        }
    }

    /// Builds what the interface draws. `now` gives the local time and offset.
    #[must_use]
    pub fn view(&self, now: DateTime<FixedOffset>) -> AppView {
        match self {
            Self::Starting => AppView::Starting,
            Self::Unavailable(notice) => AppView::Unavailable(notice.clone()),
            Self::Inbox(inbox) => AppView::Inbox(Box::new(inbox.view(now))),
        }
    }
}

const fn core_filter(filter: ListFilter) -> MessageFilter {
    match filter {
        ListFilter::All => MessageFilter::All,
        ListFilter::Unread => MessageFilter::Unread,
        ListFilter::Attachments => MessageFilter::WithAttachments,
    }
}

impl InboxState {
    fn new(gate: Arc<RemoteGate>, started: Started) -> Self {
        gate.set_open(false);
        Self {
            gate,
            account: started.account,
            host: started.host,
            folders: Vec::new(),
            folder: None,
            filter: ListFilter::All,
            query: String::new(),
            offset: 0,
            list: ListData::Loading,
            list_generation: 0,
            landing: Landing::Keep,
            focus_on_arrival: true,
            reading: Reading::Nothing,
            reading_generation: 0,
            sync: SyncState::Idle,
            collapsed: false,
            link: None,
            focus: FocusRequest::default(),
        }
    }

    fn list_job(&mut self) -> Job {
        self.list_generation += 1;
        Job::LoadList(ListRequest {
            generation: self.list_generation,
            account: self.account.id(),
            folder: self.folder,
            filter: core_filter(self.filter),
            query: self.query.clone(),
            offset: self.offset,
        })
    }

    fn sync_job(&mut self) -> Job {
        self.sync = SyncState::Running;
        Job::Sync(self.account.id())
    }

    fn rows(&self) -> &[MessageSummary] {
        match &self.list {
            ListData::Ready { rows, .. } => rows,
            ListData::Loading | ListData::Failed(_) => &[],
        }
    }

    fn total(&self) -> u32 {
        match &self.list {
            ListData::Ready { total, .. } => *total,
            ListData::Loading | ListData::Failed(_) => 0,
        }
    }

    fn selected(&self) -> Option<MessageId> {
        match &self.reading {
            Reading::Nothing => None,
            Reading::Loading(summary)
            | Reading::Failed { summary, .. }
            | Reading::Ready { summary, .. } => Some(summary.id),
        }
    }

    /// Gives keyboard focus to the link confirmation if it is open, else to the
    /// open row, else the first row, else the search field.
    ///
    /// While the list is being read there is no row to focus: the request is
    /// kept for its arrival, so the focus does not land in the search field
    /// in the meantime.
    fn refocus(&mut self) {
        if self.link.is_some() {
            self.focus = FocusRequest {
                target: FocusTarget::Dialog,
                token: self.focus.token.wrapping_add(1),
            };
            return;
        }
        if matches!(self.list, ListData::Loading) {
            self.focus_on_arrival = true;
            return;
        }
        let rows = self.rows();
        let row = self
            .selected()
            .filter(|id| rows.iter().any(|row| row.id == *id))
            .or_else(|| rows.first().map(|row| row.id));
        // Nothing to browse yet (first synchronization, empty filter): the
        // search field takes the focus for now, and the first rows to arrive
        // will get it. A search without result is different: the reader is
        // typing there and keeps the focus.
        if row.is_none() && self.query.trim().is_empty() {
            self.focus_on_arrival = true;
        }
        self.focus = FocusRequest {
            target: row.map_or(FocusTarget::Search, |id| FocusTarget::Row(id.to_string())),
            token: self.focus.token.wrapping_add(1),
        };
    }

    fn open(&mut self, summary: MessageSummary) -> Vec<Job> {
        // A new message never inherits the permission given to another one.
        self.gate.set_open(false);
        self.reading_generation += 1;
        let job = Job::LoadMessage {
            generation: self.reading_generation,
            account: self.account.id(),
            id: summary.id,
        };
        self.reading = Reading::Loading(summary);
        vec![job]
    }

    fn reload_list(&mut self, offset: u32, landing: Landing) -> Vec<Job> {
        self.offset = offset;
        self.landing = landing;
        self.list = ListData::Loading;
        vec![self.list_job()]
    }

    fn step(&mut self, forward: bool) -> Vec<Job> {
        let rows = self.rows();
        if rows.is_empty() {
            return Vec::new();
        }
        let position = self
            .selected()
            .and_then(|id| rows.iter().position(|row| row.id == id));
        let target = match (position, forward) {
            (None, _) => Some(0),
            (Some(index), true) if index + 1 < rows.len() => Some(index + 1),
            (Some(index), false) if index > 0 => Some(index - 1),
            _ => None,
        };
        if let Some(index) = target {
            let summary = rows[index].clone();
            let jobs = self.open(summary);
            self.refocus();
            return jobs;
        }
        let page_end = self.offset.saturating_add(PAGE_SIZE);
        if forward && page_end < self.total() {
            self.focus_on_arrival = true;
            self.reload_list(page_end, Landing::First)
        } else if !forward && self.offset > 0 {
            self.focus_on_arrival = true;
            self.reload_list(self.offset.saturating_sub(PAGE_SIZE), Landing::Last)
        } else {
            Vec::new()
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one arm per action keeps the reader's choices in a single place"
    )]
    fn begin(&mut self, action: InboxAction) -> Vec<Job> {
        match action {
            InboxAction::ToggleSidebar => {
                self.collapsed = !self.collapsed;
                Vec::new()
            }
            InboxAction::SelectFolder(key) => {
                let Some(id) = self
                    .folders
                    .iter()
                    .map(|entry| entry.folder.id())
                    .find(|id| id.to_string() == key)
                else {
                    return Vec::new();
                };
                self.folder = Some(id);
                self.reload_list(0, Landing::Keep)
            }
            InboxAction::SetQuery(query) => {
                if query == self.query {
                    return Vec::new();
                }
                self.query = query;
                // The reader is typing: the rows coming back must not take
                // the focus away from the search field.
                self.focus_on_arrival = false;
                self.reload_list(0, Landing::Keep)
            }
            InboxAction::SetFilter(filter) => {
                if filter == self.filter {
                    return Vec::new();
                }
                self.filter = filter;
                self.reload_list(0, Landing::Keep)
            }
            InboxAction::OpenMessage(key) => {
                let Some(summary) = self
                    .rows()
                    .iter()
                    .find(|row| row.id.to_string() == key)
                    .cloned()
                else {
                    return Vec::new();
                };
                self.open(summary)
            }
            InboxAction::SelectNext => self.step(true),
            InboxAction::SelectPrevious => self.step(false),
            InboxAction::NextPage => {
                let next = self.offset.saturating_add(PAGE_SIZE);
                if next >= self.total() {
                    return Vec::new();
                }
                self.focus_on_arrival = true;
                self.reload_list(next, Landing::Keep)
            }
            InboxAction::PreviousPage => {
                if self.offset == 0 {
                    return Vec::new();
                }
                self.focus_on_arrival = true;
                self.reload_list(self.offset.saturating_sub(PAGE_SIZE), Landing::Keep)
            }
            InboxAction::SyncNow => {
                if self.sync == SyncState::Running {
                    return Vec::new();
                }
                let failed_before = matches!(self.sync, SyncState::Failed { .. });
                let job = self.sync_job();
                if failed_before {
                    // The banner and its buttons disappear: keep the keyboard alive.
                    self.refocus();
                }
                vec![job]
            }
            InboxAction::ToggleSyncDetail => {
                if let SyncState::Failed { show_detail, .. } = &mut self.sync {
                    *show_detail = !*show_detail;
                }
                Vec::new()
            }
            InboxAction::ShowRemoteContent => {
                let Reading::Ready {
                    summary,
                    raw,
                    remote_shown: false,
                    ..
                } = &self.reading
                else {
                    return Vec::new();
                };
                let (id, raw) = (summary.id, Arc::clone(raw));
                // Opened before the new body reaches the document, for this message only.
                self.gate.set_open(true);
                self.reading_generation += 1;
                let generation = self.reading_generation;
                self.refocus();
                vec![Job::Prepare {
                    generation,
                    id,
                    raw,
                    allow_remote: true,
                }]
            }
            InboxAction::TogglePlainText => {
                if let Reading::Ready { plain_text, .. } = &mut self.reading {
                    *plain_text = !*plain_text;
                }
                Vec::new()
            }
            InboxAction::RetryMessage => {
                let Reading::Failed { summary, .. } = &self.reading else {
                    return Vec::new();
                };
                let summary = summary.clone();
                let jobs = self.open(summary);
                self.refocus();
                jobs
            }
            InboxAction::ConfirmLink => {
                let jobs = self
                    .link
                    .take()
                    .map_or_default(|url| vec![Job::OpenLink(url)]);
                self.refocus();
                jobs
            }
            InboxAction::CancelLink => {
                self.link = None;
                self.refocus();
                Vec::new()
            }
            InboxAction::SearchFocused => {
                self.focus_on_arrival = false;
                Vec::new()
            }
            InboxAction::FocusSearch => {
                self.focus_on_arrival = false;
                self.focus = FocusRequest {
                    target: FocusTarget::Search,
                    token: self.focus.token.wrapping_add(1),
                };
                Vec::new()
            }
            InboxAction::RestoreFocus | InboxAction::FocusList => {
                self.refocus();
                Vec::new()
            }
        }
    }

    fn finish(&mut self, result: JobResult) -> Vec<Job> {
        match result {
            JobResult::Started(_) => Vec::new(),
            JobResult::List {
                generation,
                outcome,
            } => {
                if generation != self.list_generation {
                    return Vec::new();
                }
                match outcome {
                    Ok(page) => self.list_arrived(page),
                    Err(detail) => {
                        self.list = ListData::Failed(detail);
                        Vec::new()
                    }
                }
            }
            JobResult::Message {
                generation,
                outcome,
            } => {
                if generation != self.reading_generation {
                    return Vec::new();
                }
                self.message_arrived(outcome);
                Vec::new()
            }
            JobResult::Synced(outcome) => {
                match outcome {
                    Ok(at) => self.sync = SyncState::Done(at),
                    Err(failure) => self.sync = self.sync_failed(failure),
                }
                // Whatever happened, show what the local store now holds.
                vec![self.list_job()]
            }
            JobResult::LinkOpened(outcome) => {
                if let Err(reason) = outcome {
                    tracing::warn!(%reason, "the system refused to open a confirmed link");
                }
                Vec::new()
            }
        }
    }

    fn list_arrived(&mut self, page: ListPage) -> Vec<Job> {
        self.folders = page.folders;
        self.folder = page.folder;
        self.offset = page.offset;
        let landing = std::mem::replace(&mut self.landing, Landing::Keep);
        let wanted = match landing {
            Landing::Keep => None,
            Landing::First => page.rows.first().cloned(),
            Landing::Last => page.rows.last().cloned(),
        };
        self.list = ListData::Ready {
            rows: page.rows,
            total: page.total,
        };
        let jobs = wanted.map_or_default(|summary| self.open(summary));
        if std::mem::take(&mut self.focus_on_arrival) {
            self.refocus();
        }
        jobs
    }

    fn message_arrived(&mut self, outcome: Result<LoadedMessage, MessageFailure>) {
        let summary = match &self.reading {
            Reading::Loading(summary)
            | Reading::Failed { summary, .. }
            | Reading::Ready { summary, .. } => summary.clone(),
            Reading::Nothing => return,
        };
        let plain_before = matches!(
            self.reading,
            Reading::Ready {
                plain_text: true,
                ..
            }
        );
        match outcome {
            Ok(loaded) if loaded.id == summary.id => {
                // The gate follows the body actually displayed.
                self.gate.set_open(loaded.allow_remote);
                self.reading = Reading::Ready {
                    summary,
                    raw: loaded.raw,
                    mail: loaded.mail,
                    remote_shown: loaded.allow_remote,
                    plain_text: plain_before,
                };
            }
            Ok(_) => {}
            Err(failure) => {
                self.gate.set_open(false);
                self.reading = Reading::Failed { summary, failure };
            }
        }
    }

    fn sync_failed(&self, failure: SyncFailure) -> SyncState {
        let server = self.host.as_deref().unwrap_or("le serveur de mail");
        let (title, detail) = match failure {
            SyncFailure::Unreachable(detail) => {
                (format!("Connexion impossible à {server}"), detail)
            }
            SyncFailure::Authentication(detail) => {
                (format!("Identifiants refusés par {server}"), detail)
            }
            SyncFailure::Other(detail) => ("Synchronisation impossible".to_string(), detail),
        };
        SyncState::Failed {
            title,
            detail,
            show_detail: false,
        }
    }

    fn view(&self, now: DateTime<FixedOffset>) -> InboxView {
        let selected = self.selected();
        let account_name = self.account.display_name().to_string();
        let listed = self
            .folders
            .iter()
            .find(|entry| Some(entry.folder.id()) == self.folder);
        let title = listed.map_or_else(
            || folder_label(FolderRole::Inbox, "").to_string(),
            |entry| folder_label(entry.folder.role(), entry.folder.name()).to_string(),
        );
        let total = self.total();
        let state = match &self.list {
            ListData::Loading => ListState::Loading,
            ListData::Failed(detail) => ListState::Error(detail.clone()),
            ListData::Ready { rows, .. } if rows.is_empty() => {
                ListState::Empty(if !self.query.trim().is_empty() {
                    EmptyReason::NoSearchHit
                } else if self.filter == ListFilter::All {
                    EmptyReason::NoMessages
                } else {
                    EmptyReason::NoMatch
                })
            }
            ListData::Ready { rows, .. } => ListState::Ready(
                rows.iter()
                    .map(|row| MessageRowView {
                        key: row.id.to_string(),
                        sender: display_name(&row.from),
                        subject: row.subject.clone(),
                        preview: row.preview.clone(),
                        time: list_time(row.received_at, now),
                        unread: !row.flags.seen,
                        flagged: row.flags.flagged,
                        has_attachment: row.has_attachments,
                        selected: selected == Some(row.id),
                    })
                    .collect(),
            ),
        };
        let shown = u32::try_from(self.rows().len()).unwrap_or(u32::MAX);
        let page = if shown == 0 {
            PageView::default()
        } else {
            PageView {
                first: self.offset + 1,
                last: self.offset + shown,
                total,
            }
        };
        InboxView {
            account: AccountView {
                initials: initials(&account_name),
                name: account_name,
                address: self.account.address().as_str().to_string(),
            },
            folders: self
                .folders
                .iter()
                .map(|entry| FolderView {
                    key: entry.folder.id().to_string(),
                    label: folder_label(entry.folder.role(), entry.folder.name()).to_string(),
                    icon: folder_icon(entry.folder.role()),
                    unread: entry.unread,
                    selected: Some(entry.folder.id()) == self.folder,
                })
                .collect(),
            sidebar_collapsed: self.collapsed,
            list: ListView {
                title,
                unread: listed.map_or(0, |entry| entry.unread),
                query: self.query.clone(),
                filter: self.filter,
                state,
                page,
            },
            reading: self.reading_view(now),
            sync: match &self.sync {
                SyncState::Idle => SyncView::Idle,
                SyncState::Running => SyncView::Running,
                SyncState::Done(at) => SyncView::Synced {
                    at: clock_time(*at, now),
                },
                SyncState::Failed {
                    title,
                    detail,
                    show_detail,
                } => SyncView::Failed {
                    title: title.clone(),
                    detail: detail.clone(),
                    show_detail: *show_detail,
                },
            },
            link_prompt: self.link.as_deref().map(|url| self.link_view(url)),
            focus: self.focus.clone(),
        }
    }

    /// Confirmation for a clicked link, with the texts the open mail shows for
    /// the links leading to that address.
    fn link_view(&self, url: &str) -> LinkPromptView {
        let texts: Vec<&str> = match &self.reading {
            Reading::Ready { mail, .. } => mail
                .links
                .iter()
                .filter(|link| link.url == url)
                .map(|link| link.text.as_str())
                .collect(),
            _ => Vec::new(),
        };
        inspect(url, &texts)
    }

    fn reading_view(&self, now: DateTime<FixedOffset>) -> ReadingView {
        match &self.reading {
            Reading::Nothing => ReadingView::Nothing,
            Reading::Loading(summary) => ReadingView::Loading(header_view(summary, now)),
            Reading::Failed { summary, failure } => ReadingView::Error {
                header: header_view(summary, now),
                message: failure_text(failure),
            },
            Reading::Ready {
                summary,
                mail,
                remote_shown,
                plain_text,
                ..
            } => ReadingView::Ready(Box::new(MessageView {
                header: header_view(summary, now),
                body: MailBody::from_embedded(mail, *plain_text),
                remote: if mail.remote_resources == 0 {
                    RemoteContent::None
                } else if *remote_shown {
                    RemoteContent::Shown
                } else {
                    RemoteContent::Blocked
                },
                attachments: mail
                    .attachments
                    .iter()
                    .map(|attachment| AttachmentView {
                        name: attachment.file_name.clone(),
                        size: human_size(attachment.size_bytes),
                    })
                    .collect(),
            })),
        }
    }
}

fn header_view(summary: &MessageSummary, now: DateTime<FixedOffset>) -> MessageHeaderView {
    let sender_name = display_name(&summary.from);
    let (date_primary, date_secondary) = header_dates(summary.received_at, now);
    MessageHeaderView {
        key: summary.id.to_string(),
        subject: summary.subject.clone(),
        initials: initials(&sender_name),
        sender_name,
        sender_address: summary.from.as_str().to_string(),
        recipients: summary
            .to
            .iter()
            .chain(summary.cc.iter())
            .map(display_name)
            .collect::<Vec<_>>()
            .join(", "),
        date_primary,
        date_secondary,
    }
}

fn failure_text(failure: &MessageFailure) -> String {
    match failure {
        MessageFailure::Offline(_) => {
            "Ce message n'est pas encore sur cet appareil et le serveur est injoignable. \
             Il sera lisible hors ligne après un premier chargement."
                .to_string()
        }
        MessageFailure::Authentication => {
            "Le serveur a refusé les identifiants enregistrés : le message n'a pas pu être \
             téléchargé."
                .to_string()
        }
        MessageFailure::Gone => "Ce message n'existe plus sur le serveur.".to_string(),
        MessageFailure::Unreadable => {
            "Ce message est mal formé : KAAP n'a pas pu le lire.".to_string()
        }
        MessageFailure::Other(detail) => format!("Le message n'a pas pu être chargé : {detail}"),
    }
}

const fn folder_label(role: FolderRole, name: &str) -> &str {
    match role {
        FolderRole::Inbox => "Boîte de réception",
        FolderRole::Sent => "Envoyés",
        FolderRole::Drafts => "Brouillons",
        FolderRole::Archive => "Archive",
        FolderRole::Trash => "Corbeille",
        FolderRole::Spam => "Indésirables",
        FolderRole::Custom => name,
    }
}

const fn folder_icon(role: FolderRole) -> IconName {
    match role {
        FolderRole::Sent => IconName::PaperPlaneTilt,
        FolderRole::Drafts => IconName::NotePencil,
        FolderRole::Archive => IconName::Archive,
        FolderRole::Trash | FolderRole::Spam => IconName::Trash,
        FolderRole::Inbox | FolderRole::Custom => IconName::Tray,
    }
}

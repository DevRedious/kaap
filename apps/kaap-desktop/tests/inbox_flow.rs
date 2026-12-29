//! Drives the inbox state against a real encrypted store in a temporary
//! folder, an in-memory secret store and a scripted provider.
//!
//! No test here opens the real profile, the system keyring, a socket or a
//! browser.

mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::{DateTime, FixedOffset};
use kaap_core::MailStore;
use kaap_desktop::backend::{Backend, Job};
use kaap_desktop::net::RemoteGate;
use kaap_desktop::state::AppState;
use kaap_domain::{AccountId, FolderId, MessageId};
use kaap_provider::{ImapEndpoint, ImapTlsMode, ProviderAdapter};
use kaap_store::open_or_init_profile_store_at;
use kaap_ui::inbox::{
    AppView, EmptyReason, FocusTarget, InboxAction, InboxView, LinkPromptView, LinkWarning,
    ListFilter, ListState, MessageRowView, ReadingView, RemoteContent, SyncView,
};

use crate::support::{
    MemorySecrets, NEWEST_MILLIS, RecordingOpener, ScriptedProvider, TempProfile, TestResult,
    generated_summary, html_mail, test_account, text_mail,
};

struct Harness {
    state: AppState,
    backend: Backend,
    gate: Arc<RemoteGate>,
    provider: Arc<ScriptedProvider>,
    opener: Arc<RecordingOpener>,
    ids: Vec<MessageId>,
    _profile: TempProfile,
}

impl Harness {
    /// Profile with one account whose server holds `count` messages, not synchronized yet.
    async fn new(tag: &str, count: u32) -> Result<Self, Box<dyn std::error::Error>> {
        let profile = TempProfile::new(tag)?;
        let secrets = MemorySecrets::default();
        let store = Arc::new(open_or_init_profile_store_at(&profile.db_path(), &secrets).await?);
        let account = AccountId::new();
        let inbox = FolderId::new();
        store.upsert_account(&test_account(account)?).await?;
        store
            .upsert_imap_endpoint(&ImapEndpoint {
                account_id: account,
                host: "imap.example.org".to_string(),
                port: 993,
                tls_mode: ImapTlsMode::ImplicitTls,
            })
            .await?;

        let provider = Arc::new(ScriptedProvider::new(account, inbox));
        let mut ids = Vec::new();
        for index in 0..count {
            let summary = generated_summary(account, inbox, index)?;
            ids.push(summary.id);
            let raw = if index.is_multiple_of(2) {
                html_mail(&summary.subject)
            } else {
                text_mail(&summary.subject)
            };
            provider.deliver(summary, &raw);
        }
        let opener = Arc::new(RecordingOpener::default());
        let backend = Backend::new(
            store,
            Arc::clone(&provider) as Arc<dyn ProviderAdapter>,
            Arc::clone(&opener) as _,
        );
        Ok(Self {
            state: AppState::starting(),
            backend,
            gate: Arc::new(RemoteGate::default()),
            provider,
            opener,
            ids,
            _profile: profile,
        })
    }

    async fn drain(&mut self, jobs: Vec<Job>) {
        let mut queue = jobs;
        while let Some(job) = queue.pop() {
            let result = self.backend.run(job).await;
            queue.extend(self.state.finish(&self.gate, result));
        }
    }

    async fn start(&mut self) {
        self.drain(vec![Job::Start]).await;
    }

    async fn act(&mut self, action: InboxAction) {
        let jobs = self.state.begin(action);
        self.drain(jobs).await;
    }

    fn now() -> Result<DateTime<FixedOffset>, Box<dyn std::error::Error>> {
        let offset = FixedOffset::east_opt(3600).ok_or("offset")?;
        Ok(DateTime::from_timestamp_millis(NEWEST_MILLIS + 3_600_000)
            .ok_or("date")?
            .with_timezone(&offset))
    }

    fn inbox(&self) -> Result<InboxView, Box<dyn std::error::Error>> {
        match self.state.view(Self::now()?) {
            AppView::Inbox(view) => Ok(*view),
            other => Err(format!("expected the inbox, got {other:?}").into()),
        }
    }

    fn rows(&self) -> Result<Vec<MessageRowView>, Box<dyn std::error::Error>> {
        match self.inbox()?.list.state {
            ListState::Ready(rows) => Ok(rows),
            other => Err(format!("expected rows, got {other:?}").into()),
        }
    }
}

#[tokio::test]
async fn fresh_profile_without_account_says_what_to_do() -> TestResult {
    let profile = TempProfile::new("fresh")?;
    let secrets = MemorySecrets::default();
    let backend = Backend::open(
        &profile.db_path(),
        &secrets,
        Arc::new(RecordingOpener::default()),
        |_store| {
            Arc::new(ScriptedProvider::new(AccountId::new(), FolderId::new()))
                as Arc<dyn ProviderAdapter>
        },
    )
    .await
    .map_err(|notice| notice.title)?;

    let gate = Arc::new(RemoteGate::default());
    let mut state = AppState::starting();
    assert_eq!(state.view(Harness::now()?), AppView::Starting);
    let jobs = state.finish(&gate, backend.run(Job::Start).await);
    assert_eq!(jobs, Vec::<Job>::new());
    let AppView::Unavailable(notice) = state.view(Harness::now()?) else {
        return Err("expected a notice".into());
    };
    assert_eq!(notice.title, "Aucun compte configuré");
    assert!(
        notice
            .detail
            .unwrap_or_default()
            .contains("kaap-cli account add")
    );
    Ok(())
}

#[tokio::test]
async fn missing_master_key_is_explained_and_nothing_is_created() -> TestResult {
    let profile = TempProfile::new("locked")?;
    {
        let owner = MemorySecrets::default();
        let _store = open_or_init_profile_store_at(&profile.db_path(), &owner).await?;
    }
    let before = std::fs::read(profile.db_path())?;

    let empty = MemorySecrets::default();
    let outcome = Backend::open(
        &profile.db_path(),
        &empty,
        Arc::new(RecordingOpener::default()),
        |_store| {
            Arc::new(ScriptedProvider::new(AccountId::new(), FolderId::new()))
                as Arc<dyn ProviderAdapter>
        },
    )
    .await;
    let Err(notice) = outcome else {
        return Err("a profile without its key must not open".into());
    };
    assert_eq!(notice.title, "Base locale verrouillée");
    assert!(
        notice
            .detail
            .unwrap_or_default()
            .contains("kaap-cli recovery restore")
    );
    assert_eq!(std::fs::read(profile.db_path())?, before);
    Ok(())
}

#[tokio::test]
async fn start_synchronizes_and_lists_the_first_page() -> TestResult {
    let mut harness = Harness::new("start", 120).await?;
    harness.start().await;

    let view = harness.inbox()?;
    assert_eq!(harness.provider.syncs.load(Ordering::SeqCst), 1);
    assert_eq!(view.account.address, "morgan@example.org");
    assert_eq!(view.account.initials, "M");
    assert_eq!(view.folders.len(), 1);
    assert_eq!(view.folders[0].label, "Boîte de réception");
    assert_eq!(view.folders[0].unread, 30);
    assert_eq!(view.list.unread, 30);
    assert!(matches!(view.sync, SyncView::Synced { .. }));
    assert_eq!(view.reading, ReadingView::Nothing);
    assert_eq!(
        (
            view.list.page.first,
            view.list.page.last,
            view.list.page.total
        ),
        (1, 50, 120)
    );

    let rows = harness.rows()?;
    assert_eq!(rows.len(), 50);
    assert_eq!(rows[0].key, harness.ids[0].to_string());
    assert_eq!(rows[0].sender, "Camille Roux");
    assert_eq!(rows[0].subject, "Planning 0");
    assert_eq!(rows[0].time, "11:00");
    assert!(rows[0].unread && rows[0].flagged && rows[0].has_attachment);
    assert!(!rows[1].unread);
    // Keyboard focus starts on the first row, so the list answers at once.
    assert_eq!(
        view.focus.target,
        FocusTarget::Row(harness.ids[0].to_string())
    );
    Ok(())
}

#[tokio::test]
async fn pages_and_keyboard_browsing_cross_page_boundaries() -> TestResult {
    let mut harness = Harness::new("pages", 120).await?;
    harness.start().await;

    harness.act(InboxAction::PreviousPage).await;
    assert_eq!(harness.inbox()?.list.page.first, 1);

    harness.act(InboxAction::NextPage).await;
    harness.act(InboxAction::NextPage).await;
    let page = harness.inbox()?.list.page;
    assert_eq!((page.first, page.last, page.total), (101, 120, 120));
    assert!(page.has_previous() && !page.has_next());
    harness.act(InboxAction::NextPage).await;
    assert_eq!(harness.inbox()?.list.page.first, 101);
    assert_eq!(harness.rows()?[0].key, harness.ids[100].to_string());

    // Going up from the first row of a page opens the last row of the previous one.
    harness.act(InboxAction::SelectNext).await;
    assert!(harness.rows()?[0].selected);
    let token = harness.inbox()?.focus.token;
    harness.act(InboxAction::SelectPrevious).await;
    let view = harness.inbox()?;
    assert_eq!((view.list.page.first, view.list.page.last), (51, 100));
    let rows = harness.rows()?;
    assert!(rows[49].selected);
    assert_eq!(rows[49].key, harness.ids[99].to_string());
    assert_eq!(
        view.focus.target,
        FocusTarget::Row(harness.ids[99].to_string())
    );
    assert_ne!(view.focus.token, token);

    harness.act(InboxAction::SelectNext).await;
    let view = harness.inbox()?;
    assert_eq!(view.list.page.first, 101);
    assert!(harness.rows()?[0].selected);
    assert!(matches!(view.reading, ReadingView::Ready(_)));
    Ok(())
}

#[tokio::test]
async fn filters_and_search_read_the_local_index() -> TestResult {
    let mut harness = Harness::new("search", 120).await?;
    harness.start().await;

    harness
        .act(InboxAction::SetFilter(ListFilter::Unread))
        .await;
    assert_eq!(harness.inbox()?.list.page.total, 30);
    assert!(harness.rows()?.iter().all(|row| row.unread));

    harness
        .act(InboxAction::SetFilter(ListFilter::Attachments))
        .await;
    assert_eq!(harness.inbox()?.list.page.total, 24);
    assert!(harness.rows()?.iter().all(|row| row.has_attachment));

    harness.act(InboxAction::SetFilter(ListFilter::All)).await;
    harness
        .act(InboxAction::SetQuery("invoice".to_string()))
        .await;
    let view = harness.inbox()?;
    assert_eq!(view.list.page.total, 30);
    assert!(
        harness
            .rows()?
            .iter()
            .all(|row| row.subject.starts_with("Invoice"))
    );

    harness
        .act(InboxAction::SetQuery("nora mock".to_string()))
        .await;
    let rows = harness.rows()?;
    assert_eq!(rows.len(), 6);
    assert!(
        rows.iter()
            .all(|row| row.sender == "Nora Petit" && row.subject.starts_with("Mockups"))
    );

    // Filters also apply to search results.
    harness
        .act(InboxAction::SetFilter(ListFilter::Unread))
        .await;
    assert_eq!(
        harness.inbox()?.list.state,
        ListState::Empty(EmptyReason::NoSearchHit)
    );
    harness
        .act(InboxAction::SetQuery("camille planning".to_string()))
        .await;
    let rows = harness.rows()?;
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|row| row.unread));

    harness
        .act(InboxAction::SetQuery("zzzz\" OR *".to_string()))
        .await;
    assert_eq!(
        harness.inbox()?.list.state,
        ListState::Empty(EmptyReason::NoSearchHit)
    );

    harness.act(InboxAction::SetQuery(String::new())).await;
    harness.act(InboxAction::SetFilter(ListFilter::All)).await;
    assert_eq!(harness.inbox()?.list.page.total, 120);
    // The whole search ran on the device.
    assert_eq!(harness.provider.syncs.load(Ordering::SeqCst), 1);
    assert_eq!(harness.provider.fetches.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn a_message_is_fetched_once_then_read_from_the_device() -> TestResult {
    let mut harness = Harness::new("read", 6).await?;
    harness.start().await;
    let (first, second) = (harness.ids[0].to_string(), harness.ids[1].to_string());

    harness.act(InboxAction::OpenMessage(second.clone())).await;
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert_eq!(message.header.sender_name, "Forge CI");
    assert_eq!(message.header.sender_address, "forge.ci@example.org");
    assert_eq!(message.header.recipients, "Morgan");
    assert!(message.body.shows_text() && !message.body.has_html());
    assert_eq!(message.remote, RemoteContent::None);
    assert_eq!(harness.provider.fetches.load(Ordering::SeqCst), 1);

    // Offline: the cached message still opens, the other one explains itself.
    harness.provider.online.store(false, Ordering::SeqCst);
    harness.act(InboxAction::OpenMessage(first.clone())).await;
    let ReadingView::Error { header, message } = harness.inbox()?.reading else {
        return Err("an uncached message cannot open offline".into());
    };
    assert_eq!(header.subject, "Planning 0");
    assert!(message.contains("injoignable"));

    harness.act(InboxAction::OpenMessage(second)).await;
    assert!(matches!(harness.inbox()?.reading, ReadingView::Ready(_)));
    assert_eq!(harness.provider.fetches.load(Ordering::SeqCst), 2);

    harness.provider.online.store(true, Ordering::SeqCst);
    harness.act(InboxAction::OpenMessage(first)).await;
    harness.provider.online.store(false, Ordering::SeqCst);
    harness.act(InboxAction::RetryMessage).await;
    assert!(matches!(harness.inbox()?.reading, ReadingView::Ready(_)));
    assert_eq!(harness.provider.fetches.load(Ordering::SeqCst), 3);
    Ok(())
}

#[tokio::test]
async fn remote_content_needs_a_click_and_never_carries_over() -> TestResult {
    let mut harness = Harness::new("remote", 6).await?;
    harness.start().await;
    let (first, third) = (harness.ids[0].to_string(), harness.ids[2].to_string());

    harness.act(InboxAction::OpenMessage(first.clone())).await;
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert_eq!(message.remote, RemoteContent::Blocked);
    assert!(message.body.has_html() && !message.body.shows_text());
    assert!(!format!("{:?}", message.body).contains("tracker.example.org"));
    assert!(!harness.gate.is_open());

    harness.act(InboxAction::TogglePlainText).await;
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert!(message.body.shows_text());
    assert!(!harness.gate.is_open());
    harness.act(InboxAction::TogglePlainText).await;

    harness.act(InboxAction::ShowRemoteContent).await;
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert_eq!(message.remote, RemoteContent::Shown);
    assert!(format!("{:?}", message.body).contains("https://tracker.example.org/open.gif"));
    assert!(harness.gate.is_open());

    // Another message, then the first one again: the permission is gone.
    harness.act(InboxAction::OpenMessage(third)).await;
    assert!(!harness.gate.is_open());
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert_eq!(message.remote, RemoteContent::Blocked);

    harness.act(InboxAction::OpenMessage(first)).await;
    assert!(!harness.gate.is_open());
    let ReadingView::Ready(message) = harness.inbox()?.reading else {
        return Err("the message should be displayed".into());
    };
    assert_eq!(message.remote, RemoteContent::Blocked);
    assert!(!format!("{:?}", message.body).contains("tracker.example.org"));
    Ok(())
}

#[tokio::test]
async fn a_failed_synchronization_keeps_local_mail_readable() -> TestResult {
    let mut harness = Harness::new("offline", 8).await?;
    harness.start().await;
    harness
        .act(InboxAction::OpenMessage(harness.ids[1].to_string()))
        .await;

    harness.provider.online.store(false, Ordering::SeqCst);
    harness.act(InboxAction::SyncNow).await;
    let view = harness.inbox()?;
    let SyncView::Failed {
        title,
        detail,
        show_detail,
    } = view.sync
    else {
        return Err("the failure should be shown".into());
    };
    assert_eq!(title, "Connexion impossible à imap.example.org");
    assert!(detail.contains("connection refused"));
    assert!(!show_detail);
    assert_eq!(harness.rows()?.len(), 8);
    assert!(matches!(view.reading, ReadingView::Ready(_)));

    harness.act(InboxAction::ToggleSyncDetail).await;
    assert!(matches!(
        harness.inbox()?.sync,
        SyncView::Failed {
            show_detail: true,
            ..
        }
    ));

    harness.provider.online.store(true, Ordering::SeqCst);
    harness.act(InboxAction::SyncNow).await;
    assert!(matches!(harness.inbox()?.sync, SyncView::Synced { .. }));
    assert_eq!(harness.provider.syncs.load(Ordering::SeqCst), 3);
    Ok(())
}

#[tokio::test]
async fn a_link_shows_its_real_address_before_anything_opens() -> TestResult {
    let mut harness = Harness::new("link", 4).await?;
    harness.start().await;
    harness
        .act(InboxAction::OpenMessage(harness.ids[0].to_string()))
        .await;

    // The engine reports the address only. The open mail shows this link as
    // `https://bank.example.net`: the confirmation names the real domain and
    // says the text shows another one.
    let real = "https://example.org/real-target".to_string();
    harness.state.link_requested(real.clone());
    assert_eq!(
        harness.inbox()?.link_prompt,
        Some(LinkPromptView {
            host: "example.org".to_string(),
            url: real.clone(),
            warnings: vec![LinkWarning::TextShowsOtherDomain {
                shown: "bank.example.net".to_string(),
            }],
        })
    );
    assert_eq!(
        harness
            .opener
            .opened
            .lock()
            .map_err(|e| e.to_string())?
            .len(),
        0
    );

    harness.act(InboxAction::CancelLink).await;
    assert_eq!(harness.inbox()?.link_prompt, None);
    assert_eq!(
        harness
            .opener
            .opened
            .lock()
            .map_err(|e| e.to_string())?
            .len(),
        0
    );

    harness.state.link_requested(real.clone());
    harness.act(InboxAction::ConfirmLink).await;
    assert_eq!(harness.inbox()?.link_prompt, None);
    assert_eq!(
        *harness.opener.opened.lock().map_err(|e| e.to_string())?,
        vec![real]
    );
    // Focus goes back to the open row once the dialog is gone.
    assert_eq!(
        harness.inbox()?.focus.target,
        FocusTarget::Row(harness.ids[0].to_string())
    );
    Ok(())
}

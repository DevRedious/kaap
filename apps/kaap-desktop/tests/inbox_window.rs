//! Drives the real inbox, state machine and encrypted store included, through
//! a document without a window: real mouse and keyboard events go in, and the
//! tests look at where the focus is and what the search field holds.
//!
//! Jobs do not run by themselves here. The tests decide when an answer comes
//! back, which is how a slow answer or a synchronization ending in the middle
//! of a word is reproduced. The profile is a temporary folder, secrets stay in
//! memory and the provider is scripted: nothing touches the network, the real
//! profile or the system keyring.

mod support;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use blitz_dom::{Document, LocalName};
use blitz_traits::events::{
    BlitzKeyEvent, BlitzMouseButtonEvent, KeyState, MouseEventButton, MouseEventButtons, UiEvent,
};
use blitz_traits::shell::{ColorScheme, Viewport};
use chrono::{DateTime, FixedOffset};
use dioxus::prelude::*;
use dioxus_native::{DioxusDocument, DocumentConfig};
use kaap_core::MailStore;
use kaap_desktop::backend::{Backend, Job, JobResult};
use kaap_desktop::net::RemoteGate;
use kaap_desktop::state::AppState;
use kaap_domain::{AccountId, FolderId};
use kaap_provider::{ImapEndpoint, ImapTlsMode, ProviderAdapter};
use kaap_store::open_or_init_profile_store_at;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{
    AppScreen, AppView, EmptyReason, InboxAction, InboxView, ListState, ReadingView,
};
use kaap_ui::theme::ThemeChoice;
use keyboard_types::{Code, Key, Location, Modifiers};
use tokio::runtime::Runtime;

use crate::support::{
    MemorySecrets, NEWEST_MILLIS, RecordingOpener, ScriptedProvider, TempProfile, TestResult,
    generated_summary, html_mail, test_account, text_mail,
};

type Failure = Box<dyn std::error::Error>;

const WIDTH: u16 = 1440;
const HEIGHT: u16 = 900;

/// Subjects given to the newest messages, so that a search narrows letter by
/// letter: three match "g" and "go", two match "goo", one matches "goog".
const SEARCHED: [&str; 3] = ["Google account notice", "Goods receipt", "Gopher weekly"];

fn now() -> DateTime<FixedOffset> {
    // One hour after the newest generated message, in UTC.
    DateTime::from_timestamp_millis(NEWEST_MILLIS + 3_600_000)
        .unwrap_or_default()
        .fixed_offset()
}

/// What the component and the test share.
struct Shared {
    state: AppState,
    /// Jobs the state asked for and that did not run yet.
    jobs: VecDeque<Job>,
    /// Draws the window again after the test changed the state.
    redraw: Option<Arc<dyn Fn() + Send + Sync>>,
}

#[derive(Clone)]
struct Bench(Arc<Mutex<Shared>>);

impl PartialEq for Bench {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Bench {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Stands for `kaap_desktop::app::App`, with jobs queued instead of spawned.
#[component]
fn Window(bench: Bench) -> Element {
    let redraw = dioxus::core::schedule_update();
    let view = {
        let mut shared = bench.lock();
        shared.redraw = Some(redraw.clone());
        shared.state.view(now())
    };
    rsx! {
        ThemeRoot { theme: ThemeChoice::Dark,
            AppScreen {
                view,
                onaction: move |action: InboxAction| {
                    let mut shared = bench.lock();
                    let jobs = shared.state.begin(action);
                    shared.jobs.extend(jobs);
                    drop(shared);
                    redraw();
                },
            }
        }
    }
}

struct Desk {
    doc: DioxusDocument,
    bench: Bench,
    backend: Backend,
    gate: Arc<RemoteGate>,
    provider: Arc<ScriptedProvider>,
    account: AccountId,
    inbox: FolderId,
    runtime: Runtime,
    _profile: TempProfile,
}

impl Desk {
    /// Profile whose server holds `count` messages, opened and synchronized.
    fn open(tag: &str, count: u32) -> Result<Self, Failure> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let profile = TempProfile::new(tag)?;
        let account = AccountId::new();
        let inbox = FolderId::new();
        let provider = Arc::new(ScriptedProvider::new(account, inbox));
        let store = runtime.block_on(async {
            let secrets = MemorySecrets::default();
            let store =
                Arc::new(open_or_init_profile_store_at(&profile.db_path(), &secrets).await?);
            store.upsert_account(&test_account(account)?).await?;
            store
                .upsert_imap_endpoint(&ImapEndpoint {
                    account_id: account,
                    host: "imap.example.org".to_string(),
                    port: 993,
                    tls_mode: ImapTlsMode::ImplicitTls,
                })
                .await?;
            Ok::<_, Failure>(store)
        })?;
        for index in 0..count {
            let mut summary = generated_summary(account, inbox, index)?;
            if let Some(subject) = SEARCHED.get(index as usize) {
                summary.subject = (*subject).to_string();
            }
            let raw = if index.is_multiple_of(2) {
                html_mail(&summary.subject)
            } else {
                text_mail(&summary.subject)
            };
            provider.deliver(summary, &raw);
        }
        let backend = Backend::new(
            store,
            Arc::clone(&provider) as Arc<dyn ProviderAdapter>,
            Arc::new(RecordingOpener::default()) as _,
        );

        let bench = Bench(Arc::new(Mutex::new(Shared {
            state: AppState::starting(),
            jobs: VecDeque::from([Job::Start]),
            redraw: None,
        })));
        let vdom = VirtualDom::new_with_props(
            Window,
            WindowProps {
                bench: bench.clone(),
            },
        );
        let mut doc = DioxusDocument::new(
            vdom,
            DocumentConfig {
                viewport: Some(Viewport::new(
                    u32::from(WIDTH),
                    u32::from(HEIGHT),
                    1.0,
                    ColorScheme::Dark,
                )),
                html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
                ..DocumentConfig::default()
            },
        );
        doc.initial_build();
        let mut desk = Self {
            doc,
            bench,
            backend,
            gate: Arc::new(RemoteGate::default()),
            provider,
            account,
            inbox,
            runtime,
            _profile: profile,
        };
        desk.run_jobs();
        Ok(desk)
    }

    fn settle(&mut self) {
        while self.doc.poll(None) {}
        self.doc.inner.resolve(10.0);
    }

    fn redraw(&mut self) {
        let redraw = self.bench.lock().redraw.clone();
        if let Some(redraw) = redraw {
            redraw();
        }
        self.settle();
    }

    /// Takes the oldest job that did not run yet.
    fn take_job(&mut self) -> Result<Job, Failure> {
        self.bench
            .lock()
            .jobs
            .pop_front()
            .ok_or_else(|| "no job is waiting".into())
    }

    /// Runs `job` on the backend without telling the state.
    fn answer(&self, job: Job) -> JobResult {
        self.runtime.block_on(self.backend.run(job))
    }

    /// Hands an answer to the state and draws the window again.
    fn deliver(&mut self, result: JobResult) {
        {
            let mut shared = self.bench.lock();
            let jobs = shared.state.finish(&self.gate, result);
            shared.jobs.extend(jobs);
        }
        self.redraw();
    }

    /// Runs every waiting job, and those their answers ask for.
    fn run_jobs(&mut self) {
        loop {
            let Some(job) = self.bench.lock().jobs.pop_front() else {
                break;
            };
            let result = self.answer(job);
            self.deliver(result);
        }
        self.settle();
    }

    fn waiting_jobs(&self) -> usize {
        self.bench.lock().jobs.len()
    }

    fn view(&self) -> Result<InboxView, Failure> {
        match self.bench.lock().state.view(now()) {
            AppView::Inbox(view) => Ok(*view),
            other => Err(format!("expected the inbox, got {other:?}").into()),
        }
    }

    /// Subjects of the listed rows, as the state holds them.
    fn subjects(&self) -> Result<Vec<String>, Failure> {
        match self.view()?.list.state {
            ListState::Ready(rows) => Ok(rows.into_iter().map(|row| row.subject).collect()),
            ListState::Empty(_) => Ok(Vec::new()),
            other => Err(format!("expected rows, got {other:?}").into()),
        }
    }

    fn open_subject(&self) -> Result<String, Failure> {
        match self.view()?.reading {
            ReadingView::Ready(message) => Ok(message.header.subject),
            ReadingView::Loading(header) => Ok(header.subject),
            other => Err(format!("no open message: {other:?}").into()),
        }
    }

    fn select(&self, selector: &str) -> Result<Vec<usize>, Failure> {
        self.doc
            .inner
            .query_selector_all(selector)
            .map(|ids| ids.to_vec())
            .map_err(|_| format!("invalid selector {selector}").into())
    }

    fn one(&self, selector: &str) -> Result<usize, Failure> {
        self.select(selector)?
            .first()
            .copied()
            .ok_or_else(|| format!("nothing matches {selector}").into())
    }

    fn text(&self, node_id: usize) -> String {
        self.doc
            .inner
            .get_node(node_id)
            .map_or_default(blitz_dom::Node::text_content)
    }

    fn class_of(&self, node_id: usize) -> String {
        self.doc
            .inner
            .get_node(node_id)
            .and_then(|node| node.element_data())
            .and_then(|element| element.attr(LocalName::from("class")))
            .unwrap_or_default()
            .to_string()
    }

    fn focused_class(&self) -> String {
        self.doc
            .inner
            .get_focussed_node_id()
            .map_or_default(|id| self.class_of(id))
    }

    /// Whether the search field has keyboard focus.
    fn in_search(&self) -> bool {
        self.focused_class().contains("k-search__input")
    }

    /// What the search field really holds, as its editor knows it.
    fn typed(&self) -> Result<String, Failure> {
        let input = self.one(".k-search__input")?;
        let node = self.doc.inner.get_node(input).ok_or("missing input")?;
        let editor = node
            .element_data()
            .and_then(|element| element.text_input_data())
            .ok_or("the search field has no editor")?;
        Ok(editor.editor.raw_text().to_string())
    }

    fn frame(&self, node_id: usize) -> Result<[f32; 4], Failure> {
        let node = self.doc.inner.get_node(node_id).ok_or("missing node")?;
        let size = node.final_layout.size;
        let (mut left, mut top) = (0.0_f32, 0.0_f32);
        let mut current = Some(node_id);
        while let Some(id) = current {
            let node = self.doc.inner.get_node(id).ok_or("missing node")?;
            left += node.final_layout.location.x;
            top += node.final_layout.location.y;
            current = node.parent;
        }
        Ok([left, top, size.width, size.height])
    }

    fn is_inside(&self, node_id: usize, ancestor: usize) -> bool {
        let mut current = Some(node_id);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.doc.inner.get_node(id).and_then(|node| node.parent);
        }
        false
    }

    /// A point of the window where a pointer would land on `node_id`.
    fn point_on(&self, node_id: usize) -> Result<(f32, f32), Failure> {
        for y in (0..HEIGHT).step_by(3) {
            for x in (0..WIDTH).step_by(5) {
                let (x, y) = (f32::from(x), f32::from(y));
                if let Some(hit) = self.doc.inner.hit(x, y)
                    && self.is_inside(hit.node_id, node_id)
                {
                    return Ok((x, y));
                }
            }
        }
        Err("the node is not under any point of the window".into())
    }

    fn click_at(&mut self, x: f32, y: f32) {
        let event = |buttons| BlitzMouseButtonEvent {
            x,
            y,
            button: MouseEventButton::Main,
            buttons,
            mods: Modifiers::empty(),
        };
        self.doc
            .handle_ui_event(UiEvent::MouseMove(event(MouseEventButtons::None)));
        self.doc
            .handle_ui_event(UiEvent::MouseDown(event(MouseEventButtons::Primary)));
        self.doc
            .handle_ui_event(UiEvent::MouseUp(event(MouseEventButtons::None)));
        self.settle();
    }

    fn click(&mut self, selector: &str) -> TestResult {
        let (x, y) = self.point_on(self.one(selector)?)?;
        self.click_at(x, y);
        Ok(())
    }

    fn click_button(&mut self, name: &str) -> TestResult {
        let button = self
            .select("button")?
            .into_iter()
            .find(|id| self.text(*id).trim() == name)
            .ok_or_else(|| format!("no button named {name}"))?;
        let (x, y) = self.point_on(button)?;
        self.click_at(x, y);
        Ok(())
    }

    /// Clicks in the text area of the search field, right of its placeholder.
    fn click_in_search(&mut self) -> TestResult {
        let [left, top, width, height] = self.frame(self.one(".k-search__input")?)?;
        self.click_at(left + width - 80.0, top + height / 2.0);
        Ok(())
    }

    fn key_with(&mut self, key: Key, code: Code, modifiers: Modifiers, location: Location) {
        let text = match &key {
            Key::Character(text) => Some(text.as_str().into()),
            _ => None,
        };
        self.doc.handle_ui_event(UiEvent::KeyDown(BlitzKeyEvent {
            key,
            code,
            modifiers,
            location,
            is_auto_repeating: false,
            is_composing: false,
            state: KeyState::Pressed,
            text,
        }));
        self.settle();
    }

    fn key(&mut self, key: Key, code: Code) {
        self.key_with(key, code, Modifiers::empty(), Location::Standard);
    }

    /// Presses the key of one character. The key code is not what the editor
    /// reads, so one code serves for every letter.
    fn press(&mut self, character: char) {
        self.key(Key::Character(character.to_string()), Code::KeyA);
    }
}

#[test]
fn the_search_field_keeps_focus_text_and_caret_while_results_arrive() -> TestResult {
    let mut desk = Desk::open("window-search", 12)?;

    // A mail is open and its row has focus, as after any click in the list.
    desk.click(".k-message:nth-child(4)")?;
    desk.run_jobs();
    assert!(desk.focused_class().contains("k-message"));
    let open_before = desk.open_subject()?;

    // Click in the field, then type "google" one letter at a time, the
    // results of each letter arriving before the next one.
    desk.click_in_search()?;
    assert!(desk.in_search());
    let mut expected = String::new();
    for letter in "google".chars() {
        desk.press(letter);
        expected.push(letter);
        assert_eq!(
            desk.waiting_jobs(),
            1,
            "one list request for \"{expected}\""
        );
        desk.run_jobs();
        assert!(desk.in_search(), "focus lost after \"{expected}\"");
        assert_eq!(desk.typed()?, expected);
        assert_eq!(desk.view()?.list.query, expected);
    }
    assert_eq!(desk.subjects()?, vec![SEARCHED[0].to_string()]);
    // Searching does not close the mail being read.
    assert_eq!(desk.open_subject()?, open_before);

    // Erasing brings the wider results back, still without losing focus.
    for expected in ["googl", "goog", "goo"] {
        desk.key(Key::Backspace, Code::Backspace);
        desk.run_jobs();
        assert!(desk.in_search());
        assert_eq!(desk.typed()?, expected);
    }
    assert_eq!(
        desk.subjects()?,
        vec![SEARCHED[0].to_string(), SEARCHED[1].to_string()]
    );

    // A correction in the middle of the word: "goo" becomes "gxoo", the
    // caret stays where the correction was made, and "gxyoo" follows.
    desk.key(Key::ArrowLeft, Code::ArrowLeft);
    desk.key(Key::ArrowLeft, Code::ArrowLeft);
    desk.press('x');
    desk.run_jobs();
    assert_eq!(desk.typed()?, "gxoo");
    desk.press('y');
    desk.run_jobs();
    assert_eq!(desk.typed()?, "gxyoo");
    assert!(desk.in_search());

    // Nothing matches: the list says so and the field keeps the focus.
    assert_eq!(
        desk.view()?.list.state,
        ListState::Empty(EmptyReason::NoSearchHit)
    );
    desk.key(Key::Backspace, Code::Backspace);
    desk.key(Key::Backspace, Code::Backspace);
    desk.run_jobs();
    assert_eq!(desk.typed()?, "goo");
    assert!(desk.in_search());
    assert_eq!(desk.subjects()?.len(), 2);
    Ok(())
}

#[test]
fn a_slow_answer_or_a_finished_synchronization_does_not_disturb_typing() -> TestResult {
    let mut desk = Desk::open("window-slow", 12)?;
    desk.click(".k-message:nth-child(2)")?;
    desk.run_jobs();

    // A synchronization starts, and its answer will come later.
    desk.click_button("Synchroniser maintenant")?;
    let sync = desk.take_job()?;
    assert!(matches!(sync, Job::Sync(_)));
    let mut newcomer = generated_summary(desk.account, desk.inbox, 0)?;
    newcomer.subject = "Gallery opening".to_string();
    newcomer.received_at = kaap_domain::Timestamp::from_unix_millis(NEWEST_MILLIS + 60_000)?;
    desk.provider
        .deliver(newcomer, &text_mail("Gallery opening"));

    desk.click_in_search()?;
    desk.press('g');
    let first = desk.take_job()?;
    // The answer for "g" is slow: "o" is typed before it arrives.
    desk.press('o');
    let second = desk.take_job()?;
    let late = desk.answer(first);
    let current = desk.answer(second);
    desk.deliver(current);
    assert_eq!(desk.subjects()?.len(), 3);
    // The late answer for "g" must not replace the results of "go".
    desk.deliver(late);
    assert_eq!(desk.typed()?, "go");
    assert!(desk.in_search());
    assert_eq!(desk.subjects()?.len(), 3);

    // The synchronization ends while the reader is typing: the list is read
    // again, the field keeps focus, text and caret.
    desk.key(Key::Backspace, Code::Backspace);
    desk.run_jobs();
    let synced = desk.answer(sync);
    desk.deliver(synced);
    desk.run_jobs();
    assert!(desk.in_search());
    assert_eq!(desk.typed()?, "g");
    let subjects = desk.subjects()?;
    assert!(
        subjects.contains(&"Gallery opening".to_string()),
        "{subjects:?}"
    );
    desk.press('a');
    desk.run_jobs();
    assert_eq!(desk.typed()?, "ga");
    assert_eq!(desk.subjects()?, vec!["Gallery opening".to_string()]);
    assert!(desk.in_search());
    Ok(())
}

#[test]
fn buttons_of_the_screen_never_leave_the_keyboard_without_focus() -> TestResult {
    let mut desk = Desk::open("window-buttons", 60)?;
    assert!(desk.focused_class().contains("k-message"));

    // Each of these clicks goes to a button that Blitz leaves without focus.
    // Afterwards the focus is on a row of the list, never in the search field,
    // and J still moves through the messages.
    for (what, button) in [
        ("filter", "Non lus"),
        ("filter back", "Tous"),
        ("next page", "Messages suivants"),
        ("previous page", "Messages précédents"),
        ("synchronization", "Synchroniser maintenant"),
        ("sidebar", "Réduire la barre latérale"),
        ("plain text", "Texte brut"),
    ] {
        if what == "plain text" {
            // Needs a formatted mail in the reading pane.
            desk.click(".k-message:nth-child(1)")?;
            desk.run_jobs();
        }
        desk.click_button(button)?;
        desk.run_jobs();
        assert!(
            desk.focused_class().contains("k-message"),
            "after {what}, focus is on \"{}\"",
            desk.focused_class()
        );
        assert_eq!(desk.typed()?, "", "after {what}");

        let before = desk.open_subject().unwrap_or_default();
        desk.press('j');
        desk.run_jobs();
        assert_ne!(desk.open_subject()?, before, "J after {what}");
        assert!(desk.focused_class().contains("k-message"), "J after {what}");
    }

    // "Afficher les images" replaces the body of the mail: same check.
    desk.click(".k-message:nth-child(1)")?;
    desk.run_jobs();
    let subject = desk.open_subject()?;
    desk.click_button("Afficher les images")?;
    desk.run_jobs();
    assert!(desk.gate.is_open());
    assert_eq!(desk.open_subject()?, subject);
    assert!(desk.focused_class().contains("k-message"));
    desk.press('j');
    desk.run_jobs();
    assert_ne!(desk.open_subject()?, subject);
    Ok(())
}

#[test]
fn shortcuts_work_after_a_click_anywhere_except_while_typing() -> TestResult {
    let mut desk = Desk::open("window-keys", 12)?;
    desk.click(".k-message:nth-child(1)")?;
    desk.run_jobs();

    // Clicks in places that take no focus: the body of the mail, its header,
    // the sidebar.
    for selector in [
        ".k-mail__html p",
        ".k-reading__subject",
        ".k-sidebar__heading",
    ] {
        desk.click(".k-message:nth-child(1)")?;
        desk.run_jobs();
        let first = desk.open_subject()?;

        desk.click(selector)?;
        desk.run_jobs();
        desk.press('j');
        desk.run_jobs();
        let second = desk.open_subject()?;
        assert_ne!(second, first, "J after a click on {selector}");
        desk.key(Key::ArrowDown, Code::ArrowDown);
        desk.run_jobs();
        assert_ne!(
            desk.open_subject()?,
            second,
            "arrow after a click on {selector}"
        );
        desk.press('k');
        desk.key(Key::ArrowUp, Code::ArrowUp);
        desk.run_jobs();
        assert_eq!(desk.open_subject()?, first, "K and arrow after {selector}");

        // "/" typed with Shift, as on an AZERTY keyboard.
        desk.key_with(
            Key::Character("/".to_string()),
            Code::Period,
            Modifiers::SHIFT,
            Location::Standard,
        );
        assert!(desk.in_search(), "\"/\" after a click on {selector}");
        // The "/" itself is not written in the field.
        assert_eq!(desk.typed()?, "");

        // While typing, letters are text, not shortcuts.
        for letter in "jk/".chars() {
            desk.press(letter);
        }
        desk.run_jobs();
        assert_eq!(desk.typed()?, "jk/");
        assert_eq!(desk.open_subject()?, first);
        // Escape empties the field, the arrow goes back to the list.
        desk.key(Key::Escape, Code::Escape);
        desk.run_jobs();
        assert_eq!(desk.typed()?, "");
        desk.key(Key::ArrowDown, Code::ArrowDown);
        desk.run_jobs();
        assert!(desk.focused_class().contains("k-message"));
    }

    // The "/" of the numeric keypad.
    desk.key_with(
        Key::Character("/".to_string()),
        Code::NumpadDivide,
        Modifiers::empty(),
        Location::Numpad,
    );
    assert!(desk.in_search());
    assert_eq!(desk.typed()?, "");
    desk.key(Key::ArrowDown, Code::ArrowDown);
    desk.run_jobs();

    // With the link confirmation open, shortcuts are off and the default
    // button has focus, even after a click inside the dialog.
    let open = desk.open_subject()?;
    desk.bench
        .lock()
        .state
        .link_requested("https://example.org/real-target".to_string());
    desk.redraw();
    assert_eq!(
        desk.text(desk.doc.inner.get_focussed_node_id().ok_or("no focus")?)
            .trim(),
        "Annuler"
    );
    desk.click(".k-dialog__title")?;
    assert_eq!(
        desk.text(desk.doc.inner.get_focussed_node_id().ok_or("no focus")?)
            .trim(),
        "Annuler"
    );
    desk.press('j');
    desk.key_with(
        Key::Character("/".to_string()),
        Code::Period,
        Modifiers::SHIFT,
        Location::Standard,
    );
    desk.run_jobs();
    assert_eq!(desk.open_subject()?, open);
    assert!(!desk.in_search());
    assert_eq!(desk.select(".k-dialog")?.len(), 1);
    desk.key(Key::Escape, Code::Escape);
    desk.run_jobs();
    assert_eq!(desk.select(".k-dialog")?.len(), 0);
    assert!(desk.focused_class().contains("k-message"));
    Ok(())
}

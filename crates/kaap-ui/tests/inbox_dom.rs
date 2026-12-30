//! Builds the inbox screen without a window and checks what a reader can do
//! with it: keyboard from the first frame, mail content kept in its box, and
//! above all the network: a mail asks for nothing until its images are shown.
//!
//! The messages are test data with `example.org` addresses. Every request the
//! document makes lands in a recorder; nothing here opens a socket.

#[path = "../examples/inbox_view/mod.rs"]
mod inbox_view;

use std::sync::{Arc, Mutex};

use blitz_dom::net::Resource;
use blitz_dom::{Document, LocalName};
use blitz_traits::events::{
    BlitzKeyEvent, BlitzMouseButtonEvent, KeyState, MouseEventButton, MouseEventButtons, UiEvent,
};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::{BoxedHandler, NetProvider, Request};
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{
    AppScreen, AppView, FocusRequest, FocusTarget, InboxAction, InboxView, LinkPromptView,
    LinkWarning, ListState, Notice, ReadingView,
};
use kaap_ui::theme::ThemeChoice;
use keyboard_types::{Code, Key, Location, Modifiers};

use crate::inbox_view::{LONG_MAIL_END, MAIL_LINK, REMOTE_IMAGE};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Records every address the document asks for. `data:` addresses are decoded
/// locally; anything else is recorded and left unanswered.
#[derive(Default)]
struct RecordingNet {
    local: LocalOnlyNetProvider,
    requests: Mutex<Vec<String>>,
}

impl RecordingNet {
    fn remote(&self) -> Vec<String> {
        self.requests.lock().map_or_default(|requests| {
            requests
                .iter()
                .filter(|url| !url.starts_with("data:"))
                .cloned()
                .collect()
        })
    }

    fn total(&self) -> usize {
        self.requests.lock().map_or(0, |requests| requests.len())
    }
}

impl NetProvider<Resource> for RecordingNet {
    fn fetch(&self, doc_id: usize, request: Request, handler: BoxedHandler<Resource>) {
        if let Ok(mut requests) = self.requests.lock() {
            requests.push(request.url.to_string());
        }
        if request.url.scheme() == "data" {
            self.local.fetch(doc_id, request, handler);
        }
    }
}

#[derive(Default)]
struct RecordingNavigation {
    urls: Mutex<Vec<String>>,
}

impl NavigationProvider for RecordingNavigation {
    fn navigate_to(&self, options: NavigationOptions) {
        if let Ok(mut urls) = self.urls.lock() {
            urls.push(options.url.to_string());
        }
    }
}

/// Shared list of the actions the screen emitted.
#[derive(Clone, Default)]
struct ActionLog(Arc<Mutex<Vec<InboxAction>>>);

impl PartialEq for ActionLog {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl ActionLog {
    fn push(&self, action: InboxAction) {
        if let Ok(mut actions) = self.0.lock() {
            actions.push(action);
        }
    }

    fn take(&self) -> Vec<InboxAction> {
        self.0
            .lock()
            .map_or_default(|mut actions| std::mem::take(&mut *actions))
    }
}

/// Stands for the composition root: records each action and applies the few
/// that change what the screen must show next.
#[component]
fn Harness(initial: InboxView, log: ActionLog) -> Element {
    let mut view = use_signal(|| initial);
    rsx! {
        ThemeRoot { theme: ThemeChoice::Dark,
            AppScreen {
                view: AppView::Inbox(Box::new(view())),
                onaction: move |action: InboxAction| {
                    log.push(action.clone());
                    let mut state = view.write();
                    let token = state.focus.token + 1;
                    match action {
                        InboxAction::ShowRemoteContent => {
                            state.reading = inbox_view::html_reading(true, false);
                        }
                        InboxAction::OpenMessage(_) => {
                            // Another message than the one being read.
                            let reading_log = matches!(
                                &state.reading,
                                ReadingView::Ready(message) if message.header.subject.contains("build")
                            );
                            state.reading = if reading_log {
                                inbox_view::long_html_reading()
                            } else {
                                inbox_view::long_text_reading()
                            };
                        }
                        InboxAction::TogglePlainText => {
                            state.reading = inbox_view::html_reading(false, true);
                        }
                        InboxAction::ToggleSidebar => {
                            state.sidebar_collapsed = !state.sidebar_collapsed;
                        }
                        InboxAction::SetQuery(query) => state.list.query = query,
                        InboxAction::FocusSearch => {
                            state.focus = FocusRequest { target: FocusTarget::Search, token };
                        }
                        InboxAction::FocusList => {
                            state.focus = FocusRequest {
                                target: FocusTarget::Row("message-1".to_string()),
                                token,
                            };
                        }
                        InboxAction::RestoreFocus => {
                            let target = if state.link_prompt.is_some() {
                                FocusTarget::Dialog
                            } else {
                                FocusTarget::Row("message-0".to_string())
                            };
                            state.focus = FocusRequest { target, token };
                        }
                        InboxAction::CancelLink | InboxAction::ConfirmLink => {
                            state.link_prompt = None;
                            state.focus = FocusRequest {
                                target: FocusTarget::Row("message-0".to_string()),
                                token,
                            };
                        }
                        _ => {}
                    }
                },
            }
        }
    }
}

struct Screen {
    doc: DioxusDocument,
    net: Arc<RecordingNet>,
    navigation: Arc<RecordingNavigation>,
    log: ActionLog,
}

impl Screen {
    fn new(initial: InboxView) -> Self {
        Self::sized(initial, 1440, 900)
    }

    fn sized(initial: InboxView, width: u32, height: u32) -> Self {
        let net = Arc::new(RecordingNet::default());
        let navigation = Arc::new(RecordingNavigation::default());
        let log = ActionLog::default();
        let config = DocumentConfig {
            viewport: Some(Viewport::new(width, height, 1.0, ColorScheme::Dark)),
            net_provider: Some(net.clone()),
            navigation_provider: Some(navigation.clone()),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        };
        let vdom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                initial,
                log: log.clone(),
            },
        );
        let mut doc = DioxusDocument::new(vdom, config);
        doc.initial_build();
        doc.inner.resolve(0.0);
        Self {
            doc,
            net,
            navigation,
            log,
        }
    }

    fn settle(&mut self) {
        while self.doc.poll(None) {}
        self.doc.inner.resolve(10.0);
    }

    fn select(&self, selector: &str) -> Result<Vec<usize>, String> {
        self.doc
            .inner
            .query_selector_all(selector)
            .map(|ids| ids.to_vec())
            .map_err(|_| format!("invalid selector {selector}"))
    }

    fn one(&self, selector: &str) -> Result<usize, String> {
        self.select(selector)?
            .first()
            .copied()
            .ok_or_else(|| format!("nothing matches {selector}"))
    }

    fn text(&self, node_id: usize) -> String {
        self.doc
            .inner
            .get_node(node_id)
            .map_or_default(blitz_dom::Node::text_content)
    }

    fn attr(&self, node_id: usize, name: &str) -> Option<String> {
        self.doc
            .inner
            .get_node(node_id)?
            .element_data()?
            .attr(LocalName::from(name))
            .map(str::to_string)
    }

    fn button_named(&self, name: &str) -> Result<usize, String> {
        self.select("button")?
            .into_iter()
            .find(|id| self.text(*id).trim() == name)
            .ok_or_else(|| format!("no button named {name}"))
    }

    fn focused(&self) -> Option<usize> {
        self.doc.inner.get_focussed_node_id()
    }

    fn focused_class(&self) -> String {
        self.focused()
            .and_then(|id| self.attr(id, "class"))
            .unwrap_or_default()
    }

    fn key(&mut self, key: Key, code: Code, text: Option<&str>) {
        self.key_with(key, code, Modifiers::empty(), Location::Standard, text);
    }

    fn key_with(
        &mut self,
        key: Key,
        code: Code,
        modifiers: Modifiers,
        location: Location,
        text: Option<&str>,
    ) {
        self.doc.handle_ui_event(UiEvent::KeyDown(BlitzKeyEvent {
            key,
            code,
            modifiers,
            location,
            is_auto_repeating: false,
            is_composing: false,
            state: KeyState::Pressed,
            text: text.map(Into::into),
        }));
        self.settle();
    }

    fn letter(&mut self, letter: &str, code: Code) {
        self.key(Key::Character(letter.to_string()), code, Some(letter));
    }

    fn press(&mut self, node_id: usize) {
        assert!(
            self.doc.inner.set_focus_to(node_id),
            "node is not focusable"
        );
        self.key(Key::Enter, Code::Enter, None);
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

    /// Finds a point of the screen that lands on `node_id`, the way a pointer would.
    /// Left, top, width and height of a node in the window.
    fn frame(&self, node_id: usize) -> Result<[f32; 4], String> {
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

    /// Turns the mouse wheel over the point `(x, y)`, the way the window does:
    /// the node under the pointer scrolls, then its ancestors.
    fn wheel(&mut self, x: f32, y: f32, lines: f64) -> bool {
        self.doc
            .handle_ui_event(UiEvent::MouseMove(BlitzMouseButtonEvent {
                x,
                y,
                button: MouseEventButton::Main,
                buttons: MouseEventButtons::None,
                mods: Modifiers::empty(),
            }));
        let Some(hovered) = self.doc.inner.get_hover_node_id() else {
            return false;
        };
        let changed = self
            .doc
            .inner
            .scroll_node_by_has_changed(hovered, 0.0, lines * 20.0);
        self.settle();
        changed
    }

    /// How far a scrolling node is from its top.
    fn scrolled(&self, node_id: usize) -> Result<f64, String> {
        Ok(self
            .doc
            .inner
            .get_node(node_id)
            .ok_or("missing node")?
            .scroll_offset
            .y)
    }

    fn point_on(&self, node_id: usize) -> Result<(f32, f32), String> {
        let viewport = self.doc.inner.viewport().window_size;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "window sizes used by the tests fit in 16 bits"
        )]
        let (width, height) = (viewport.0 as u16, viewport.1 as u16);
        for y in (0..height).step_by(3) {
            for x in (0..width).step_by(5) {
                let (x, y) = (f32::from(x), f32::from(y));
                if let Some(hit) = self.doc.inner.hit(x, y)
                    && self.is_inside(hit.node_id, node_id)
                {
                    return Ok((x, y));
                }
            }
        }
        Err("the node is not under any point of the screen".to_string())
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
}

#[test]
fn a_mail_makes_no_request_until_its_images_are_shown() -> TestResult {
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();

    // The mail is displayed, with its text and its blocked-content notice.
    let body = screen.one(".k-mail__html")?;
    assert!(screen.text(body).contains("new version"));
    let show = screen.button_named("Afficher les images")?;

    // The document did ask for things (fonts, as data: addresses), so the
    // recorder works; none of them leaves the device.
    assert!(screen.net.total() > 0);
    assert_eq!(screen.net.remote(), Vec::<String>::new());
    // The remote addresses are not even in the document.
    for id in screen.select(".k-mail__html *")? {
        for name in ["src", "style", "background"] {
            let value = screen.attr(id, name).unwrap_or_default();
            assert!(!value.contains("tracker.example.org"), "{name}={value}");
        }
    }

    // Looking around changes nothing: other display, sidebar, scrolling keys.
    let toggle = screen.button_named("Texte brut")?;
    screen.press(toggle);
    screen.letter("j", Code::KeyJ);
    assert_eq!(screen.net.remote(), Vec::<String>::new());

    // Start again from the formatted display and ask for the images.
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();
    assert_eq!(screen.net.remote(), Vec::<String>::new());
    screen.press(show);
    assert!(screen.log.take().contains(&InboxAction::ShowRemoteContent));
    let remote = screen.net.remote();
    assert!(remote.contains(&REMOTE_IMAGE.to_string()), "{remote:?}");
    assert!(
        remote.contains(&"https://tracker.example.org/open.gif".to_string()),
        "{remote:?}"
    );
    assert!(
        remote
            .iter()
            .all(|url| url.starts_with("https://tracker.example.org/")),
        "{remote:?}"
    );
    assert!(screen.button_named("Afficher les images").is_err());
    Ok(())
}

#[test]
fn mail_content_stays_in_its_box_and_cannot_restyle_the_screen() -> TestResult {
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();

    // The test mail carries `<style>.k-callout{display:none}</style>`.
    assert_eq!(screen.select(".k-mail__html style")?.len(), 0);
    assert_eq!(screen.select(".k-mail__html link")?.len(), 0);
    assert_eq!(screen.select(".k-mail__html script")?.len(), 0);
    assert_eq!(screen.select(".k-mail__html [class]")?.len(), 0);
    assert_eq!(screen.select(".k-mail__html [id]")?.len(), 0);
    let callout = screen.one(".k-callout")?;
    let layout = screen
        .doc
        .inner
        .get_node(callout)
        .ok_or("missing callout")?
        .final_layout;
    assert!(layout.size.height > 30.0, "the notice must stay visible");

    // The plain-text display writes markup as text, never as elements.
    let mut view = inbox_view::sample_inbox();
    view.reading = inbox_view::text_reading();
    let mut screen = Screen::new(view);
    screen.settle();
    assert_eq!(screen.select(".k-mail__html")?.len(), 0);
    let text = screen.one(".k-mail--text")?;
    assert!(screen.text(text).contains("<b>not markup</b>"));
    assert_eq!(screen.select(".k-mail--text b")?.len(), 0);
    assert!(screen.button_named("Afficher les images").is_err());
    Ok(())
}

#[test]
fn a_clicked_link_is_reported_with_its_real_address() -> TestResult {
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();
    let link = screen.one(".k-mail__html a")?;
    // The mail shows one address and points to another.
    assert_eq!(screen.text(link), "https://bank.example.net/login");
    let (x, y) = screen.point_on(link)?;
    screen.click_at(x, y);

    let urls = screen
        .navigation
        .urls
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    assert_eq!(urls, vec![MAIL_LINK.to_string()]);
    // Following a link is not a request of the document either.
    assert_eq!(screen.net.remote(), Vec::<String>::new());
    Ok(())
}

/// Focus request of a state whose link confirmation just opened.
fn dialog_focus() -> FocusRequest {
    FocusRequest {
        target: FocusTarget::Dialog,
        token: 1,
    }
}

#[test]
fn the_link_dialog_shows_the_address_and_cancels_by_default() -> TestResult {
    let mut view = inbox_view::sample_inbox();
    view.link_prompt = Some(LinkPromptView::new("example.org", MAIL_LINK));
    view.focus = dialog_focus();
    let mut screen = Screen::new(view);
    screen.settle();

    let dialog = screen.one(".k-dialog")?;
    assert!(screen.text(dialog).contains(MAIL_LINK));
    // The real domain stands alone, above the full address and larger than it.
    let domain = screen.one(".k-dialog__domain")?;
    assert_eq!(screen.text(domain).trim(), "example.org");
    let address = screen.one(".k-dialog__url")?;
    assert!(screen.frame(domain)?[1] < screen.frame(address)?[1]);
    assert_eq!(screen.select(".k-dialog .k-banner")?.len(), 0);
    // Focus is on "Annuler": Enter must not open anything.
    let focused = screen.focused().ok_or("nothing is focused")?;
    assert_eq!(screen.text(focused).trim(), "Annuler");

    // List shortcuts are off while the dialog is open; Escape dismisses it.
    screen.letter("j", Code::KeyJ);
    assert_eq!(screen.log.take(), Vec::<InboxAction>::new());
    screen.key(Key::Escape, Code::Escape, None);
    assert_eq!(screen.log.take(), vec![InboxAction::CancelLink]);
    assert_eq!(screen.select(".k-dialog")?.len(), 0);
    assert!(screen.focused_class().contains("k-message"));

    let mut view = inbox_view::sample_inbox();
    view.link_prompt = Some(LinkPromptView::new("example.org", MAIL_LINK));
    view.focus = dialog_focus();
    let mut screen = Screen::new(view);
    screen.settle();
    let open = screen.button_named("Ouvrir dans le navigateur")?;
    screen.press(open);
    assert_eq!(screen.log.take(), vec![InboxAction::ConfirmLink]);
    Ok(())
}

#[test]
fn the_link_dialog_warns_about_misleading_links() -> TestResult {
    let mut view = inbox_view::sample_inbox();
    view.link_prompt = Some(LinkPromptView {
        host: "xn--exmple-cua.net".to_string(),
        url: "https://example.org@xn--exmple-cua.net/login".to_string(),
        warnings: vec![
            LinkWarning::TextShowsOtherDomain {
                shown: "bank.example.org".to_string(),
            },
            LinkWarning::Credentials,
            LinkWarning::Punycode,
        ],
    });
    view.focus = dialog_focus();
    let mut screen = Screen::sized(view, 1024, 640);
    screen.settle();

    assert_eq!(screen.select(".k-dialog .k-banner--warning")?.len(), 1);
    let warnings = screen.select(".k-dialog .k-banner__text")?;
    assert_eq!(warnings.len(), 3);
    assert!(screen.text(warnings[0]).contains("bank.example.org"));
    assert!(screen.text(warnings[1]).contains("identifiant"));
    assert!(screen.text(warnings[2]).contains("punycode"));
    // Warnings sit between the real domain and the full address, and the
    // whole dialog still fits in the smallest window.
    let domain = screen.one(".k-dialog__domain")?;
    let address = screen.one(".k-dialog__url")?;
    assert!(screen.frame(domain)?[1] < screen.frame(warnings[0])?[1]);
    assert!(screen.frame(warnings[2])?[1] < screen.frame(address)?[1]);
    let [_, top, _, height] = screen.frame(screen.one(".k-dialog")?)?;
    assert!(
        top >= 0.0 && top + height <= 640.0,
        "dialog from {top}, {height} high"
    );
    // A warning does not change the default: focus stays on "Annuler".
    let focused = screen.focused().ok_or("nothing is focused")?;
    assert_eq!(screen.text(focused).trim(), "Annuler");
    Ok(())
}

#[test]
fn the_three_columns_fill_the_window_whatever_the_list_holds() -> TestResult {
    for (width, height) in [(1440_u16, 900_u16), (1024, 640)] {
        for count in [0_usize, 1, 50] {
            let view = if count == 0 {
                inbox_view::empty_inbox()
            } else {
                let mut view = inbox_view::sample_inbox();
                view.list.state = ListState::Ready(inbox_view::sample_rows(count));
                view
            };
            let mut screen = Screen::sized(view, u32::from(width), u32::from(height));
            screen.settle();

            let (width, height) = (f32::from(width), f32::from(height));
            let columns = [
                (".k-sidebar", 0.0, 248.0),
                (".k-list", 248.0, 420.0),
                (".k-reading", 668.0, width - 668.0),
            ];
            for (selector, left, column_width) in columns {
                let frame = screen.frame(screen.one(selector)?)?;
                assert_eq!(
                    frame,
                    [left, 0.0, column_width, height],
                    "{selector} with {count} messages in {width}x{height}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_row_without_preview_keeps_no_empty_line() -> TestResult {
    let mut view = inbox_view::sample_inbox();
    let mut rows = inbox_view::sample_rows(2);
    rows[1].preview = "First words of the body".to_string();
    view.list.state = ListState::Ready(rows);
    let mut screen = Screen::new(view);
    screen.settle();

    let rows = screen.select(".k-message")?;
    assert_eq!(rows.len(), 2);
    assert_eq!(screen.select(".k-message__preview")?.len(), 1);
    assert!((screen.frame(rows[0])?[3] - 59.0).abs() < 0.01);
    assert!((screen.frame(rows[1])?[3] - 79.0).abs() < 0.01);
    assert!(screen.text(rows[1]).contains("First words of the body"));
    Ok(())
}

/// Scrolls the reading pane to its end with the wheel, pointer over the mail.
fn wheel_to_the_end(screen: &mut Screen, x: f32, y: f32) {
    for _ in 0..500 {
        if !screen.wheel(x, y, -3.0) {
            break;
        }
    }
}

#[test]
fn a_long_mail_keeps_its_height_and_the_pane_scrolls_to_its_end() -> TestResult {
    for (width, height) in [(1440_u16, 900_u16), (1024, 640)] {
        for (kind, reading) in [
            ("html", inbox_view::long_html_reading()),
            ("text", inbox_view::long_text_reading()),
        ] {
            let context = format!("{kind} mail in {width}x{height}");
            let mut view = inbox_view::sample_inbox();
            view.reading = reading;
            let mut screen = Screen::sized(view, u32::from(width), u32::from(height));
            screen.settle();
            let window_height = f32::from(height);

            // The frame of the mail is as tall as its content, far taller than
            // the window: nothing is squeezed nor cut inside it.
            let mail = screen.one(".k-mail")?;
            let [_, mail_top, _, mail_height] = screen.frame(mail)?;
            let node = screen.doc.inner.get_node(mail).ok_or("missing mail")?;
            assert!(
                mail_height > 1.5 * window_height,
                "{context}: {mail_height}"
            );
            assert!(
                node.final_layout.content_size.height <= mail_height + 1.0,
                "{context}: content {} in a frame of {mail_height}",
                node.final_layout.content_size.height
            );
            assert!(screen.text(mail).contains(LONG_MAIL_END), "{context}");

            // The attachments come after the mail, below the window for now.
            let attachment = screen.one(".k-attachment")?;
            let [_, attachment_top, _, attachment_height] = screen.frame(attachment)?;
            assert!(attachment_top >= mail_top + mail_height, "{context}");
            assert!(attachment_top > window_height, "{context}");

            // The wheel works with the pointer over the mail itself.
            let pane = screen.one(".k-reading__scroll")?;
            assert!(screen.scrolled(pane)?.abs() < f64::EPSILON, "{context}");
            let (x, y) = screen.point_on(mail)?;
            assert!(screen.wheel(x, y, -3.0), "{context}: the wheel did nothing");
            assert!((screen.scrolled(pane)? - 60.0).abs() < 0.5, "{context}");

            // At the end, the last line and the attachment are in the window
            // and under the pointer.
            wheel_to_the_end(&mut screen, x, y);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a scroll position of a few thousand pixels"
            )]
            let offset = screen.scrolled(pane)? as f32;
            let mail_bottom = mail_top + mail_height - offset;
            assert!(
                mail_bottom > 0.0 && mail_bottom <= window_height,
                "{context}: the mail ends at {mail_bottom}"
            );
            let attachment_bottom = attachment_top + attachment_height - offset;
            assert!(
                attachment_bottom <= window_height,
                "{context}: the attachment ends at {attachment_bottom}"
            );
            let (hit_x, hit_y) = screen.point_on(attachment)?;
            assert!(
                hit_y < window_height && hit_x < f32::from(width),
                "{context}"
            );

            // Opening another mail starts from its first line.
            let subject_before = screen.text(screen.one(".k-reading__subject")?);
            let row = screen.select(".k-message")?[1];
            screen.press(row);
            let pane = screen.one(".k-reading__scroll")?;
            assert!(screen.scrolled(pane)?.abs() < f64::EPSILON, "{context}");
            let subject = screen.one(".k-reading__subject")?;
            assert_ne!(screen.text(subject), subject_before, "{context}");
            let [_, subject_top, _, _] = screen.frame(subject)?;
            assert!(
                subject_top > 0.0 && subject_top < window_height,
                "{context}"
            );
        }
    }
    Ok(())
}

#[test]
fn shortcuts_work_wherever_the_reader_clicked() -> TestResult {
    // Places that take no keyboard focus by themselves.
    for selector in [
        ".k-mail__html p",
        ".k-reading__subject",
        ".k-sidebar__heading",
        ".k-list__range",
        ".k-attachment",
    ] {
        let mut screen = Screen::new(inbox_view::sample_inbox());
        screen.settle();
        let (x, y) = screen.point_on(screen.one(selector)?)?;
        screen.click_at(x, y);
        assert_eq!(
            screen.log.take(),
            vec![InboxAction::RestoreFocus],
            "click on {selector}"
        );
        assert!(
            screen.focused_class().contains("k-message"),
            "after a click on {selector}, focus is on \"{}\"",
            screen.focused_class()
        );

        screen.letter("j", Code::KeyJ);
        screen.key(Key::ArrowUp, Code::ArrowUp, None);
        // AZERTY: "/" is typed with Shift.
        screen.key_with(
            Key::Character("/".to_string()),
            Code::Period,
            Modifiers::SHIFT,
            Location::Standard,
            Some("/"),
        );
        assert_eq!(
            screen.log.take(),
            vec![
                InboxAction::SelectNext,
                InboxAction::SelectPrevious,
                InboxAction::FocusSearch,
            ],
            "keys after a click on {selector}"
        );
        // The search field has focus and the "/" was not typed in it.
        assert!(screen.focused_class().contains("k-search__input"));
        let input = screen.focused().ok_or("no focus")?;
        assert_eq!(screen.attr(input, "value").as_deref(), Some(""));
    }

    // The "/" of the numeric keypad does the same.
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();
    screen.key_with(
        Key::Character("/".to_string()),
        Code::NumpadDivide,
        Modifiers::empty(),
        Location::Numpad,
        Some("/"),
    );
    assert_eq!(screen.log.take(), vec![InboxAction::FocusSearch]);
    assert!(screen.focused_class().contains("k-search__input"));
    Ok(())
}

#[test]
fn a_focus_request_is_served_once() -> TestResult {
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();
    assert!(screen.focused_class().contains("k-message"));

    // The reader clicks in the search field: the row that was asked to take
    // focus earlier must not take it back when the screen is drawn again.
    let input = screen.one(".k-search__input")?;
    let [left, top, width, height] = screen.frame(input)?;
    screen.click_at(left + width - 80.0, top + height / 2.0);
    assert_eq!(screen.log.take(), vec![InboxAction::SearchFocused]);
    assert_eq!(screen.focused(), Some(input));

    for (letter, code) in [("g", Code::KeyG), ("o", Code::KeyO)] {
        screen.letter(letter, code);
        assert_eq!(screen.focused(), Some(input), "after typing {letter}");
    }
    assert_eq!(
        screen.log.take(),
        vec![
            InboxAction::SetQuery("g".to_string()),
            InboxAction::SetQuery("go".to_string()),
        ]
    );

    // A click on what is drawn over the field asks for the field itself.
    let shortcut = screen.one(".k-search__shortcut")?;
    let (x, y) = screen.point_on(shortcut)?;
    screen.click_at(x, y);
    assert_eq!(screen.log.take(), vec![InboxAction::FocusSearch]);
    assert!(screen.focused_class().contains("k-search__input"));
    Ok(())
}

#[test]
fn the_keyboard_works_from_the_first_frame() -> TestResult {
    let mut screen = Screen::new(inbox_view::sample_inbox());
    screen.settle();

    // The open row has focus without any click.
    let focused = screen.focused().ok_or("nothing is focused at opening")?;
    assert!(screen.focused_class().contains("k-message"));
    assert!(screen.text(focused).contains("Camille Roux"));

    screen.letter("j", Code::KeyJ);
    screen.key(Key::ArrowDown, Code::ArrowDown, None);
    screen.letter("k", Code::KeyK);
    screen.key(Key::ArrowUp, Code::ArrowUp, None);
    assert_eq!(
        screen.log.take(),
        vec![
            InboxAction::SelectNext,
            InboxAction::SelectNext,
            InboxAction::SelectPrevious,
            InboxAction::SelectPrevious,
        ]
    );
    screen.key(Key::Enter, Code::Enter, None);
    assert_eq!(
        screen.log.take(),
        vec![InboxAction::OpenMessage("message-0".to_string())]
    );

    // "/" moves focus to the search field, where letters are text again.
    screen.letter("/", Code::Slash);
    assert_eq!(screen.log.take(), vec![InboxAction::FocusSearch]);
    assert!(screen.focused_class().contains("k-search__input"));
    screen.letter("j", Code::KeyJ);
    assert_eq!(
        screen.log.take(),
        vec![InboxAction::SetQuery("j".to_string())]
    );
    screen.key(Key::Escape, Code::Escape, None);
    assert_eq!(
        screen.log.take(),
        vec![InboxAction::SetQuery(String::new())]
    );

    // Down goes back to the list, and Tab walks on from there.
    screen.key(Key::ArrowDown, Code::ArrowDown, None);
    assert_eq!(screen.log.take(), vec![InboxAction::FocusList]);
    assert!(screen.focused_class().contains("k-message"));
    let row = screen.focused();
    screen.key(Key::Tab, Code::Tab, None);
    assert_ne!(screen.focused(), row);
    assert!(screen.focused().is_some());
    Ok(())
}

#[test]
fn every_control_has_a_name_and_states_explain_themselves() -> TestResult {
    let mut screen = Screen::new(inbox_view::failed_sync_inbox());
    screen.settle();
    for id in screen.select("button")? {
        let named = !screen.text(id).trim().is_empty()
            || screen
                .attr(id, "aria-label")
                .is_some_and(|label| !label.is_empty());
        assert!(named, "unnamed button: {:?}", screen.attr(id, "class"));
    }
    for id in screen.select("input")? {
        assert!(
            screen
                .attr(id, "aria-label")
                .is_some_and(|label| !label.is_empty())
        );
    }
    // No action the code cannot perform is offered.
    for absent in [
        "Nouveau message",
        "Répondre",
        "Archiver",
        "Supprimer",
        "Transférer",
    ] {
        assert!(screen.button_named(absent).is_err(), "{absent}");
    }

    let banner = screen.one(".k-banner--danger")?;
    assert!(
        screen
            .text(banner)
            .contains("Connexion impossible à imap.example.org")
    );
    assert!(screen.text(banner).contains("hors ligne"));
    let detail = screen.one(".k-list__detail")?;
    assert!(screen.text(detail).contains("connection refused"));
    let retry = screen.button_named("Réessayer maintenant")?;
    screen.press(retry);
    assert_eq!(screen.log.take(), vec![InboxAction::SyncNow]);
    // The list is still there under the banner.
    assert_eq!(screen.select(".k-message")?.len(), 50);

    let mut screen = Screen::new(inbox_view::empty_inbox());
    screen.settle();
    assert_eq!(screen.select(".k-message")?.len(), 0);
    assert_eq!(screen.select(".k-empty")?.len(), 2);
    assert!(screen.focused_class().contains("k-search__input"));

    let mut collapsed = inbox_view::sample_inbox();
    collapsed.sidebar_collapsed = true;
    let screen = Screen::new(collapsed);
    let sidebar = screen.one(".k-sidebar")?;
    let width = screen
        .doc
        .inner
        .get_node(sidebar)
        .ok_or("missing sidebar")?
        .final_layout
        .size
        .width;
    assert!((width - 68.0).abs() < 0.5, "collapsed sidebar is {width}px");
    Ok(())
}

#[test]
fn the_caret_of_the_search_field_can_be_seen_in_the_dark_theme() -> TestResult {
    use kaap_ui::theme::{Color, ThemeMode, Token};
    const WIDTH: u32 = 1440;
    const HEIGHT: u32 = 200;

    let mut view = inbox_view::sample_inbox();
    view.focus = FocusRequest::default();
    let mut screen = Screen::new(view);
    screen.settle();
    let input = screen
        .focused()
        .ok_or("the search field should have focus")?;
    assert!(screen.focused_class().contains("k-search__input"));

    let [left, top, width, height] = screen.frame(input)?;

    let pixels = anyrender::render_to_buffer::<anyrender_vello_cpu::VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &screen.doc.inner, 1.0, WIDTH, HEIGHT),
        WIDTH,
        HEIGHT,
    );
    let color_at = |x: u32, y: u32| {
        let offset = ((y * WIDTH + x) * 4) as usize;
        Color {
            r: pixels[offset],
            g: pixels[offset + 1],
            b: pixels[offset + 2],
        }
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "laid out positions are small positive pixel values"
    )]
    let (x0, y0, x1, y1) = (
        left as u32 + 4,
        top as u32 + 4,
        (left + width) as u32 - 50,
        (top + height) as u32 - 4,
    );

    // The edited field is light even in the dark theme...
    let background = ThemeMode::Dark.color(Token::FieldActiveBg);
    assert_eq!(color_at(x1, y0), background);
    // ...so the black caret Blitz paints stands out: a column taller than any
    // letter that contrasts 3:1 with the field, where the text starts.
    let tallest = (x0 + 28..x0 + 40)
        .map(|x| {
            (y0..y1)
                .filter(|y| color_at(x, *y).contrast_ratio(background) >= 3.0)
                .count()
        })
        .max()
        .unwrap_or(0);
    assert!(
        tallest >= 14,
        "no visible caret, tallest dark column: {tallest}px"
    );

    // What is drawn over the light field is readable on it: the magnifier on
    // the left, the placeholder after the caret, the key capsule on the right.
    let strongest = |from: u32, to: u32| {
        (from..to)
            .flat_map(|x| (y0..y1).map(move |y| (x, y)))
            .map(|(x, y)| color_at(x, y).contrast_ratio(background))
            .fold(1.0_f64, f64::max)
    };
    let magnifier = strongest(x0 + 4, x0 + 26);
    let placeholder = strongest(x0 + 44, x0 + 120);
    let capsule = strongest(x1 + 12, x1 + 44);
    assert!(magnifier >= 3.0, "magnifier at {magnifier:.2}:1");
    assert!(placeholder >= 7.0, "placeholder at {placeholder:.2}:1");
    assert!(capsule >= 7.0, "key capsule at {capsule:.2}:1");
    // None of them keeps the light gray meant for the dark field.
    let dark_theme_gray = ThemeMode::Dark.color(Token::TextMuted);
    let leftover = (x0..x1 + 46)
        .flat_map(|x| (y0..y1).map(move |y| (x, y)))
        .filter(|(x, y)| color_at(*x, *y) == dark_theme_gray)
        .count();
    assert_eq!(leftover, 0, "pixels still in the dark theme gray");
    Ok(())
}

#[component]
fn NoticeApp() -> Element {
    rsx! {
        ThemeRoot { theme: ThemeChoice::Dark,
            AppScreen {
                view: AppView::Unavailable(Notice {
                    title: "Base locale verrouillée".to_string(),
                    text: "La clé est absente du trousseau.".to_string(),
                    detail: Some("kaap-cli recovery restore".to_string()),
                }),
            }
        }
    }
}

#[test]
fn a_blocking_notice_replaces_the_inbox() -> TestResult {
    let config = DocumentConfig {
        viewport: Some(Viewport::new(1440, 900, 1.0, ColorScheme::Dark)),
        net_provider: Some(Arc::new(LocalOnlyNetProvider::default())),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = DioxusDocument::new(VirtualDom::new(NoticeApp), config);
    doc.initial_build();
    doc.inner.resolve(0.0);
    let notice = doc
        .inner
        .query_selector_all(".k-notice")
        .map_err(|_| "selector")?;
    assert_eq!(notice.len(), 1);
    let text = doc
        .inner
        .get_node(notice[0])
        .ok_or("missing notice")?
        .text_content();
    assert!(text.contains("Base locale verrouillée"));
    assert!(text.contains("kaap-cli recovery restore"));
    assert_eq!(
        doc.inner
            .query_selector_all(".k-app")
            .map_err(|_| "selector")?
            .len(),
        0
    );
    // `ReadingView::Nothing` is what an inbox shows before any message is opened.
    assert_ne!(inbox_view::sample_inbox().reading, ReadingView::Nothing);
    Ok(())
}

//! Renders the inbox screen to PNG files without opening a window.
//!
//! Usage: `cargo run -p kaap-ui --example inbox_snapshot -- <output-dir>`
//!
//! The view models are test data (`example.org` addresses). Nothing here opens
//! a profile, a keyring, or the network: every remote request is refused by
//! `LocalOnlyNetProvider` and counted.

#[path = "inbox_view/mod.rs"]
mod inbox_view;

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::net::Resource;
use blitz_traits::net::SharedCallback;
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{AppScreen, AppView, InboxView, ListFilter, Notice};
use kaap_ui::theme::ThemeChoice;

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;
const SCALE: u32 = 2;

#[component]
fn App(theme: ThemeChoice, view: AppView) -> Element {
    rsx! {
        ThemeRoot { theme,
            AppScreen { view }
        }
    }
}

fn load_pending(doc: &mut DioxusDocument, pending: &Mutex<Vec<Resource>>) -> usize {
    let resources: Vec<Resource> = match pending.lock() {
        Ok(mut queue) => queue.drain(..).collect(),
        Err(_) => Vec::new(),
    };
    let count = resources.len();
    for resource in resources {
        doc.inner.load_resource(resource);
    }
    count
}

/// Where the reading pane is scrolled to before the screen is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scroll {
    Top,
    /// As far down as the wheel goes.
    Bottom,
}

fn render(
    theme: ThemeChoice,
    view: AppView,
    scroll: Scroll,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let pending: Arc<Mutex<Vec<Resource>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&pending);
    let callback: SharedCallback<Resource> = Arc::new(
        move |_doc_id: usize, result: Result<Resource, Option<String>>| {
            if let (Ok(resource), Ok(mut queue)) = (result, sink.lock()) {
                queue.push(resource);
            }
        },
    );
    let net = Arc::new(LocalOnlyNetProvider::new(Some(callback)));
    let (width, height) = (WIDTH * SCALE, HEIGHT * SCALE);
    let config = DocumentConfig {
        viewport: Some(Viewport::new(width, height, 2.0, ColorScheme::Dark)),
        net_provider: Some(net.clone()),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let vdom = VirtualDom::new_with_props(App, AppProps { theme, view });
    let mut doc = DioxusDocument::new(vdom, config);
    doc.initial_build();
    doc.inner.resolve(0.0);
    while load_pending(&mut doc, &pending) > 0 {
        doc.inner.resolve(0.0);
    }
    if scroll == Scroll::Bottom {
        let pane = doc
            .inner
            .query_selector(".k-reading__scroll")
            .map_err(|_| "invalid selector")?
            .ok_or("no reading pane")?;
        // The same call the window makes for the mouse wheel.
        while doc.inner.scroll_node_by_has_changed(pane, 0.0, -60.0) {}
        doc.inner.resolve(0.0);
    }

    let pixels = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &doc.inner, 2.0, width, height),
        width,
        height,
    );
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    println!(
        "{} ({} blocked requests)",
        path.display(),
        net.blocked_count()
    );
    Ok(())
}

fn screens() -> Vec<(&'static str, AppView, Scroll)> {
    let inbox = |view: InboxView| AppView::Inbox(Box::new(view));

    let mut collapsed = inbox_view::sample_inbox();
    collapsed.sidebar_collapsed = true;

    let mut link = inbox_view::sample_inbox();
    link.link_prompt = Some(inbox_view::link_prompt());
    link.focus = kaap_ui::inbox::FocusRequest {
        target: kaap_ui::inbox::FocusTarget::Dialog,
        token: 1,
    };

    let mut plain = inbox_view::sample_inbox();
    plain.reading = inbox_view::html_reading(false, true);
    plain.list.filter = ListFilter::Unread;

    let mut text_mail = inbox_view::sample_inbox();
    text_mail.reading = inbox_view::text_reading();
    text_mail.focus = kaap_ui::inbox::FocusRequest::default();

    // The long mail is the one of the third row: select and focus that row.
    let mut long_mail = inbox_view::sample_inbox();
    long_mail.reading = inbox_view::long_html_reading();
    let mut rows = inbox_view::sample_rows(50);
    for (index, row) in rows.iter_mut().enumerate() {
        row.selected = index == 2;
    }
    rows[2].subject = "Minutes of the December review".to_string();
    long_mail.list.state = kaap_ui::inbox::ListState::Ready(rows);
    long_mail.focus = kaap_ui::inbox::FocusRequest {
        target: kaap_ui::inbox::FocusTarget::Row("message-2".to_string()),
        token: 0,
    };

    // A mail beyond the limits of `kaap-render`: its plain text, with a notice.
    let mut too_heavy = inbox_view::sample_inbox();
    too_heavy.reading = inbox_view::too_heavy_reading();
    too_heavy.focus = kaap_ui::inbox::FocusRequest::default();
    let mut cut_text = inbox_view::sample_inbox();
    cut_text.reading = inbox_view::cut_text_reading();
    cut_text.focus = kaap_ui::inbox::FocusRequest::default();

    let mut card_mail = inbox_view::sample_inbox();
    card_mail.reading = inbox_view::card_reading();

    vec![
        ("inbox", inbox(inbox_view::sample_inbox()), Scroll::Top),
        ("inbox-collapsed", inbox(collapsed), Scroll::Top),
        (
            "sync-error",
            inbox(inbox_view::failed_sync_inbox()),
            Scroll::Top,
        ),
        ("inbox-empty", inbox(inbox_view::empty_inbox()), Scroll::Top),
        ("link-prompt", inbox(link), Scroll::Top),
        ("plain-text", inbox(plain), Scroll::Top),
        ("text-mail", inbox(text_mail), Scroll::Top),
        ("long-mail-top", inbox(long_mail.clone()), Scroll::Top),
        ("long-mail-bottom", inbox(long_mail), Scroll::Bottom),
        ("card-mail", inbox(card_mail), Scroll::Top),
        ("mail-too-heavy", inbox(too_heavy), Scroll::Top),
        ("text-cut", inbox(cut_text), Scroll::Top),
        (
            "unavailable",
            AppView::Unavailable(Notice {
                title: "Aucun compte configuré".to_string(),
                text: "L'ajout de compte depuis l'application arrive avec l'écran d'accueil."
                    .to_string(),
                detail: Some("kaap-cli account add --email <adresse> --host <serveur>".to_string()),
            }),
            Scroll::Top,
        ),
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: inbox_snapshot <output-dir>")?,
    );
    std::fs::create_dir_all(&out_dir)?;
    for (name, view, scroll) in screens() {
        for (theme, suffix) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
            render(
                theme,
                view.clone(),
                scroll,
                &out_dir.join(format!("{name}-{suffix}.png")),
            )?;
        }
    }
    Ok(())
}

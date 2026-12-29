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

fn render(
    theme: ThemeChoice,
    view: AppView,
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

fn screens() -> Vec<(&'static str, AppView)> {
    let inbox = |view: InboxView| AppView::Inbox(Box::new(view));

    let mut collapsed = inbox_view::sample_inbox();
    collapsed.sidebar_collapsed = true;

    let mut link = inbox_view::sample_inbox();
    link.link_prompt = Some(inbox_view::MAIL_LINK.to_string());

    let mut plain = inbox_view::sample_inbox();
    plain.reading = inbox_view::html_reading(false, true);
    plain.list.filter = ListFilter::Unread;

    let mut text_mail = inbox_view::sample_inbox();
    text_mail.reading = inbox_view::text_reading();
    text_mail.focus = kaap_ui::inbox::FocusRequest::default();

    vec![
        ("inbox", inbox(inbox_view::sample_inbox())),
        ("inbox-collapsed", inbox(collapsed)),
        ("sync-error", inbox(inbox_view::failed_sync_inbox())),
        ("inbox-empty", inbox(inbox_view::empty_inbox())),
        ("link-prompt", inbox(link)),
        ("plain-text", inbox(plain)),
        ("text-mail", inbox(text_mail)),
        (
            "unavailable",
            AppView::Unavailable(Notice {
                title: "Aucun compte configuré".to_string(),
                text: "L'ajout de compte depuis l'application arrive avec l'écran d'accueil."
                    .to_string(),
                detail: Some("kaap-cli account add --email <adresse> --host <serveur>".to_string()),
            }),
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
    for (name, view) in screens() {
        for (theme, suffix) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
            render(
                theme,
                view.clone(),
                &out_dir.join(format!("{name}-{suffix}.png")),
            )?;
        }
    }
    Ok(())
}

//! Renders the component gallery to PNG files without opening a window.
//!
//! Usage: `cargo run -p kaap-ui --example gallery_snapshot -- <output-dir>`.
//! It writes `gallery-dark.png`, `gallery-light.png`, and two `gallery-system-*`
//! files that check the `prefers-color-scheme` path. It opens no profile, reads no
//! keyring, and blocks every network request.

#[path = "gallery_view/mod.rs"]
mod gallery_view;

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
use kaap_ui::theme::ThemeChoice;

use crate::gallery_view::Gallery;

const WIDTH: u32 = 1440;
const SCALE: u32 = 2;

#[component]
fn App(theme: ThemeChoice) -> Element {
    rsx! {
        Gallery { theme: theme }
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
    scheme: ColorScheme,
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

    let physical_width = WIDTH * SCALE;
    let config = DocumentConfig {
        viewport: Some(Viewport::new(physical_width, 900 * SCALE, 2.0, scheme)),
        net_provider: Some(net.clone()),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let vdom = VirtualDom::new_with_props(App, AppProps { theme });
    let mut doc = DioxusDocument::new(vdom, config);
    doc.initial_build();
    doc.inner.resolve(0.0);
    while load_pending(&mut doc, &pending) > 0 {
        doc.inner.resolve(0.0);
    }

    // Grow the viewport to the content so the whole gallery is captured.
    let layout = doc.inner.root_element().final_layout;
    let content_height = layout.size.height.max(layout.content_size.height).ceil();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a laid out height is a small positive number of pixels"
    )]
    let logical_height = (content_height as u32).max(1);
    let physical_height = logical_height * SCALE;
    doc.inner
        .set_viewport(Viewport::new(physical_width, physical_height, 2.0, scheme));
    doc.inner.resolve(0.0);

    let pixels = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| {
            blitz_paint::paint_scene(scene, &doc.inner, 2.0, physical_width, physical_height);
        },
        physical_width,
        physical_height,
    );

    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        physical_width,
        physical_height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    println!(
        "{} ({}x{} logical, {} blocked requests)",
        path.display(),
        WIDTH,
        logical_height,
        net.blocked_count()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: gallery_snapshot <output-dir>")?,
    );
    std::fs::create_dir_all(&out_dir)?;
    let runs = [
        (ThemeChoice::Dark, ColorScheme::Light, "gallery-dark.png"),
        (ThemeChoice::Light, ColorScheme::Dark, "gallery-light.png"),
        (
            ThemeChoice::System,
            ColorScheme::Dark,
            "gallery-system-dark.png",
        ),
        (
            ThemeChoice::System,
            ColorScheme::Light,
            "gallery-system-light.png",
        ),
    ];
    for (theme, scheme, name) in runs {
        render(theme, scheme, &out_dir.join(name))?;
    }
    Ok(())
}

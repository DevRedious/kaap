//! Measures how deep a document Blitz can take on a given stack.
//!
//! A stack overflow stops the whole process, so each attempt runs in a child
//! process, on a thread whose stack has the size under test. The parent looks
//! for the deepest nesting that survives parsing, styling, layout, painting,
//! pointer events and the release of the document.
//!
//! ```text
//! cargo run -p kaap-ui --example stack_probe            # debug figures
//! cargo run -p kaap-ui --example stack_probe --release  # release figures
//! ```
//!
//! Most attempts end in a stack overflow, which is the point. Turn core dumps
//! off first (`ulimit -c 0`), or each one leaves a dump behind.
//!
//! With a shape and nothing else, it times flat documents instead, and with
//! a shape, a number of levels and a stack size in KiB it runs one attempt.
//!
//! The figures are recorded in ADR 0015. Nothing here reads a profile or
//! opens the network.

use std::process::Command;
use std::time::Instant;

use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{Document, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::events::{BlitzMouseButtonEvent, MouseEventButton, MouseEventButtons, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use keyboard_types::Modifiers;

/// Nesting shapes a mail can ask for, with the number of elements one level adds.
const KINDS: &[(&str, usize)] = &[
    ("div", 1),
    ("b", 1),
    ("list", 2),
    ("table", 4),
    ("flex", 1),
    ("grid", 1),
    ("quote", 1),
    ("inline-block", 1),
    ("inline-grid", 1),
    ("css-table", 3),
];

/// Stack sizes under test, in KiB: the main thread on Windows, a worker
/// thread, and the main thread on Linux and macOS.
const STACKS_KIB: &[usize] = &[1024, 2048, 8192];

/// A flat document: `count` paragraphs, table rows or kibibytes of text.
fn flat(kind: &str, count: usize) -> Option<String> {
    let body = match kind {
        "flat-paragraphs" => "<p>Some <b>words</b> in a paragraph</p>".repeat(count / 2),
        "flat-rows" => format!(
            "<table>{}</table>",
            "<tr><td>one</td><td>two</td><td>three</td></tr>".repeat(count / 4)
        ),
        "flat-text" => format!(
            "<pre style=\"white-space:pre-wrap\">{}</pre>",
            "sixteen letters\n".repeat(count * 64)
        ),
        "flat-text-unbroken" => format!("<p>{}</p>", "sixteen letters, ".repeat(count * 64)),
        "flat-text-lines" => "<div>sixteen letters</div>".repeat(count * 64),
        "flat-text-chunks" => format!(
            "<pre style=\"white-space:pre-wrap;margin:0\">{}</pre>",
            "sixteen letters\n".repeat(64)
        )
        .repeat(count),
        _ => return None,
    };
    Some(format!("<!DOCTYPE html><html><body>{body}</body></html>"))
}

fn nested(kind: &str, levels: usize) -> String {
    if let Some(html) = flat(kind, levels) {
        return html;
    }
    let (open, close) = match kind {
        "b" => ("<b>", "</b>"),
        "list" => ("<ul><li>", "</li></ul>"),
        "table" => ("<table><tbody><tr><td>", "</td></tr></tbody></table>"),
        "flex" => ("<div style=\"display:flex\">", "</div>"),
        "grid" => ("<div style=\"display:grid\">", "</div>"),
        "quote" => ("<blockquote>", "</blockquote>"),
        "inline-block" => ("<span style=\"display:inline-block\">", "</span>"),
        "inline-grid" => ("<div style=\"display:inline-grid\">", "</div>"),
        "newsletter" => (
            "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tbody><tr><td style=\"padding:2px\">A row of text.</td></tr><tr><td align=\"center\">",
            "</td></tr></tbody></table>",
        ),
        "wide-table" => (
            "<table><tbody><tr><td>one</td><td>two words</td><td>",
            "</td><td>three</td></tr><tr><td>four</td><td>five</td><td>six</td><td>seven</td></tr></tbody></table>",
        ),
        "flex-row" => (
            "<div style=\"display:flex\"><div>side text</div><div style=\"display:flex;flex-direction:column\"><div>top</div>",
            "</div></div>",
        ),
        "css-table" => (
            "<div style=\"display:table\"><div style=\"display:table-row\"><div style=\"display:table-cell\">",
            "</div></div></div>",
        ),
        _ => ("<div>", "</div>"),
    };
    let mut html = String::from("<!DOCTYPE html><html><body>");
    html.push_str(&open.repeat(levels));
    html.push_str("deep text");
    html.push_str(&close.repeat(levels));
    html.push_str("</body></html>");
    html
}

fn pointer(x: f32, y: f32, buttons: MouseEventButtons) -> BlitzMouseButtonEvent {
    BlitzMouseButtonEvent {
        x,
        y,
        button: MouseEventButton::Main,
        buttons,
        mods: Modifiers::empty(),
    }
}

/// Everything the window does with a document, one stage after the other.
fn exercise(html: &str) {
    let started = Instant::now();
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    eprintln!("stage parse {:?}", started.elapsed());
    doc.resolve(0.0);
    eprintln!("stage layout {:?}", started.elapsed());
    let _pixels = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &doc, 1.0, 800, 600),
        800,
        600,
    );
    eprintln!("stage paint {:?}", started.elapsed());
    doc.handle_ui_event(UiEvent::MouseMove(pointer(
        20.0,
        12.0,
        MouseEventButtons::None,
    )));
    doc.handle_ui_event(UiEvent::MouseDown(pointer(
        20.0,
        12.0,
        MouseEventButtons::Primary,
    )));
    doc.handle_ui_event(UiEvent::MouseUp(pointer(
        20.0,
        12.0,
        MouseEventButtons::None,
    )));
    doc.resolve(0.0);
    eprintln!("stage pointer {:?}", started.elapsed());
    drop(doc);
    eprintln!("stage done {:?}", started.elapsed());
}

fn child(kind: &str, levels: usize, stack_kib: usize) -> Result<(), Box<dyn std::error::Error>> {
    let html = nested(kind, levels);
    std::thread::Builder::new()
        .stack_size(stack_kib * 1024)
        .spawn(move || exercise(&html))?
        .join()
        .map_err(|_| "the probe thread panicked")?;
    Ok(())
}

/// Runs one attempt in a child process and returns the last stage it reached.
fn attempt(
    kind: &str,
    levels: usize,
    stack_kib: usize,
) -> Result<String, Box<dyn std::error::Error>> {
    let output = Command::new(std::env::current_exe()?)
        .args([kind, &levels.to_string(), &stack_kib.to_string()])
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let last = stderr
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("stage "))
        .unwrap_or("none")
        .to_string();
    Ok(if output.status.success() {
        last
    } else {
        format!("died after {last}")
    })
}

fn survives(
    kind: &str,
    levels: usize,
    stack_kib: usize,
) -> Result<bool, Box<dyn std::error::Error>> {
    Ok(attempt(kind, levels, stack_kib)?.starts_with("done"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [kind, levels, stack_kib] = args.as_slice() {
        return child(kind, levels.parse()?, stack_kib.parse()?);
    }
    if let [kind] = args.as_slice() {
        // Timing of flat documents, on the stack of a main thread.
        for count in [1_000, 5_000, 10_000, 20_000, 50_000] {
            let output = Command::new(std::env::current_exe()?)
                .args([kind.as_str(), &count.to_string(), "8192"])
                .output()?;
            let stderr = String::from_utf8_lossy(&output.stderr);
            println!(
                "{kind} {count}: {}",
                stderr.lines().collect::<Vec<_>>().join(", ")
            );
        }
        return Ok(());
    }

    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!("profile: {profile}");
    println!("kind, stack KiB, deepest levels that pass, elements, first failure");
    for (kind, elements_per_level) in KINDS {
        for stack_kib in STACKS_KIB {
            // Largest passing value by doubling, then by bisection.
            let mut low = 0_usize;
            let mut high = 16_usize;
            while high <= 65_536 && survives(kind, high, *stack_kib)? {
                low = high;
                high *= 2;
            }
            while high - low > (low / 50).max(1) {
                let middle = low + (high - low) / 2;
                if survives(kind, middle, *stack_kib)? {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            println!(
                "{kind}, {stack_kib}, {low}, {}, {}",
                low * elements_per_level,
                attempt(kind, high, *stack_kib)?
            );
        }
    }
    Ok(())
}

//! Shows mails written to stop the application in the real inbox screen, as
//! far as a test goes without a window: the document is built, styled, laid
//! out, painted, pointed at, clicked, scrolled and released.
//!
//! A stack overflow cannot be caught and would stop the whole test run, which
//! is the point: every mail here must leave the screen standing, with its
//! text in it. Each one is shown on a thread whose stack has the size of the
//! main thread of the application, or half of it to show the margin.
//!
//! The mails are fictitious, with `example.org` addresses. Nothing here opens
//! a window or the network.

#[path = "../examples/inbox_view/mod.rs"]
mod inbox_view;

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::Document;
use blitz_traits::events::{BlitzMouseButtonEvent, MouseEventButton, MouseEventButtons, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_render::limits::{GRID_DEPTH_COST, MAX_DEPTH, MAX_ELEMENTS, MAX_PARSED_DEPTH};
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{AppScreen, AppView, InboxAction, InboxLabels, InboxView};
use kaap_ui::theme::ThemeChoice;
use keyboard_types::Modifiers;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Stack of the main thread of the application: 8 MiB by default on Linux
/// and macOS, and asked from the linker on Windows.
const MAIN_STACK: usize = 8 * 1024 * 1024;

/// Half of it: a mail at the limits must still fit.
const HALF_STACK: usize = MAIN_STACK / 2;

/// Longest a mail may take to appear twice, in a debug build on a busy
/// machine. The slowest one here, fifty tables in one another, takes about
/// twenty seconds on the machine it was written on: Blitz lays out such
/// tables slowly, and ten times slower without optimizations.
const SHOW_TIME: Duration = Duration::from_secs(180);

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;

/// Levels of the mails nested far beyond any limit.
const HUGE: usize = 100_000;

#[component]
fn App(view: InboxView) -> Element {
    rsx! {
        ThemeRoot { theme: ThemeChoice::Dark,
            AppScreen {
                view: AppView::Inbox(Box::new(view)),
                onaction: move |_: InboxAction| {},
            }
        }
    }
}

/// What the screen made of a mail.
#[derive(Debug)]
struct Shown {
    /// Text of the formatted body, empty when the plain text is displayed.
    formatted: String,
    /// Text of the plain-text body, empty when the formatted one is displayed.
    plain: String,
    /// Blocks the plain text is displayed in.
    blocks: usize,
    /// Whether the body has a size on the screen.
    visible: bool,
    /// Height of the body, in pixels.
    height: f32,
    /// Notices displayed above the body.
    notices: Vec<String>,
    /// Deepest element of the body, counted from the body.
    depth: usize,
    /// Elements of the body.
    elements: usize,
    /// Time from the raw mail to the end of the last frame.
    elapsed: Duration,
}

fn pointer(x: f32, y: f32, buttons: MouseEventButtons) -> UiEvent {
    let event = BlitzMouseButtonEvent {
        x,
        y,
        button: MouseEventButton::Main,
        buttons,
        mods: Modifiers::empty(),
    };
    if buttons == MouseEventButtons::None {
        UiEvent::MouseMove(event)
    } else {
        UiEvent::MouseDown(event)
    }
}

/// Blitz counts the layers it paints in variables shared by the whole
/// process: two documents painted at once, which only tests do, corrupt the
/// count. One paints at a time.
static PAINTING: Mutex<()> = Mutex::new(());

/// Paints the whole window, at a quarter of its size: the painter walks the
/// same document, and a debug build fills sixteen times fewer pixels.
fn paint(doc: &DioxusDocument) -> usize {
    let _one_at_a_time = PAINTING.lock().unwrap_or_else(PoisonError::into_inner);
    anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &doc.inner, 0.25, WIDTH / 4, HEIGHT / 4),
        WIDTH / 4,
        HEIGHT / 4,
    )
    .len()
}

/// Everything the window does with a mail, on the calling thread.
fn show_here(raw: &[u8]) -> Result<Shown, String> {
    let started = Instant::now();
    let mut view = inbox_view::sample_inbox();
    view.reading = inbox_view::raw_reading(raw);

    let config = DocumentConfig {
        viewport: Some(Viewport::new(WIDTH, HEIGHT, 1.0, ColorScheme::Dark)),
        net_provider: Some(Arc::new(LocalOnlyNetProvider::default())),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = DioxusDocument::new(VirtualDom::new_with_props(App, AppProps { view }), config);
    doc.initial_build();
    doc.inner.resolve(0.0);

    // The pointer crosses the reading pane, clicks in it, and the wheel
    // turns: hover, hit test, focus and scroll all walk the document.
    let (x, y) = (1_000.0, 500.0);
    for step in 0..8_u8 {
        doc.handle_ui_event(pointer(
            x,
            200.0 + 60.0 * f32::from(step),
            MouseEventButtons::None,
        ));
    }
    doc.handle_ui_event(pointer(x, y, MouseEventButtons::Primary));
    doc.handle_ui_event(UiEvent::MouseUp(BlitzMouseButtonEvent {
        x,
        y,
        button: MouseEventButton::Main,
        buttons: MouseEventButtons::None,
        mods: Modifiers::empty(),
    }));
    while doc.poll(None) {}
    if let Some(hovered) = doc.inner.get_hover_node_id() {
        for _ in 0..5 {
            doc.inner.scroll_node_by_has_changed(hovered, 0.0, -60.0);
        }
    }
    // Blitz lays out the whole document again at every frame.
    doc.inner.resolve(10.0);
    assert_eq!(paint(&doc), (WIDTH / 4 * (HEIGHT / 4) * 4) as usize);

    let all = |selector: &str| {
        doc.inner
            .query_selector_all(selector)
            .map(|ids| ids.to_vec())
            .map_err(|_| format!("invalid selector {selector}"))
    };
    let text_of = |ids: &[usize]| {
        ids.iter()
            .filter_map(|id| doc.inner.get_node(*id))
            .map(blitz_dom::Node::text_content)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let body = all(".k-mail")?;
    let size = body
        .first()
        .and_then(|id| doc.inner.get_node(*id))
        .map(|node| node.final_layout.size)
        .ok_or("no mail body")?;
    let visible = size.height > 0.0 && size.width > 0.0;

    // Shape of the body, walked without recursion.
    let (mut depth, mut elements) = (0_usize, 0_usize);
    let mut pending: Vec<(usize, usize)> = body.iter().map(|id| (*id, 0)).collect();
    while let Some((id, level)) = pending.pop() {
        let Some(node) = doc.inner.get_node(id) else {
            continue;
        };
        if node.is_element() {
            elements += 1;
            depth = depth.max(level);
        }
        pending.extend(node.children.iter().map(|child| (*child, level + 1)));
    }

    let shown = Shown {
        formatted: text_of(&all(".k-mail__html")?),
        plain: text_of(&all(".k-mail--text")?),
        blocks: all(".k-mail__block")?.len(),
        visible,
        height: size.height,
        notices: all(".k-callout")?
            .iter()
            .map(|id| text_of(&[*id]))
            .collect(),
        depth,
        elements,
        elapsed: Duration::ZERO,
    };
    // Releasing the document is part of what must not overflow.
    drop(doc);
    Ok(Shown {
        elapsed: started.elapsed(),
        ..shown
    })
}

/// Shows a mail on a thread with a stack of `stack` bytes.
fn show(raw: String, stack: usize) -> Result<Shown, Box<dyn std::error::Error>> {
    let shown = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || show_here(raw.as_bytes()))?
        .join()
        .map_err(|_| "showing the mail panicked")??;
    assert!(shown.visible, "the body has no size on the screen");
    assert!(shown.elapsed < SHOW_TIME, "shown in {:?}", shown.elapsed);
    Ok(shown)
}

fn html_mail(body: &str) -> String {
    format!(
        "From: Sender <sender@example.org>\r\nTo: reader@example.org\r\nSubject: Hostile\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{body}\r\n"
    )
}

fn nested(open: &str, close: &str, levels: usize) -> String {
    format!("{}Deep words{}", open.repeat(levels), close.repeat(levels))
}

fn has_notice(shown: &Shown, notice: &str) -> bool {
    shown.notices.iter().any(|text| text.contains(notice))
}

#[test]
fn mails_nested_without_end_leave_the_screen_standing() -> TestResult {
    let bodies = [
        ("closed blocks", nested("<div>", "</div>", HUGE)),
        ("blocks never closed", nested("<div>", "", HUGE)),
        ("tables", nested("<table><tr><td>", "", HUGE / 3)),
        ("lists", nested("<ul><li>", "", HUGE / 2)),
        ("bold", nested("<b>", "", HUGE)),
        (
            "mixed",
            nested("<div><p><span><font><table><tr><td><ul><li>", "", HUGE / 9),
        ),
    ];
    for (name, body) in bodies {
        let shown = show(html_mail(&body), MAIN_STACK)?;
        assert!(shown.plain.contains("Deep words"), "{name}: {shown:?}");
        assert!(shown.formatted.is_empty(), "{name}");
        assert!(
            has_notice(&shown, InboxLabels::FR.html_too_complex),
            "{name}: {:?}",
            shown.notices
        );
    }
    Ok(())
}

#[test]
fn levels_beyond_the_limit_are_flattened_on_the_screen() -> TestResult {
    let bodies = [
        ("blocks", nested("<div>", "</div>", 900)),
        ("blocks never closed", nested("<div>", "", 900)),
        (
            "tables",
            nested("<table><tbody><tr><td>", "</td></tr></tbody></table>", 200),
        ),
        ("tables never closed", nested("<table><tr><td>", "", 250)),
        ("lists", nested("<ul><li>", "</li></ul>", 400)),
        ("bold", nested("<b>", "</b>", 900)),
        (
            "grids",
            nested("<div style=\"display:grid\">", "</div>", 200),
        ),
        ("quotes", nested("<blockquote>", "", 900)),
    ];
    for (name, body) in bodies {
        let shown = show(html_mail(&body), MAIN_STACK)?;
        assert!(shown.formatted.contains("Deep words"), "{name}: {shown:?}");
        assert!(shown.notices.is_empty(), "{name}: {:?}", shown.notices);
        // Counted from the body: its own two boxes, then the mail.
        assert!(
            shown.depth <= MAX_PARSED_DEPTH + 2,
            "{name}: {} levels",
            shown.depth
        );
        assert!(
            shown.depth >= MAX_DEPTH / GRID_DEPTH_COST,
            "{name}: {} levels",
            shown.depth
        );
    }
    Ok(())
}

#[test]
fn a_mail_at_the_limits_fits_in_half_the_stack() -> TestResult {
    let table = ("<table><tbody><tr><td>", "</td></tr></tbody></table>");
    let grid = "<div style=\"display:grid\">";
    let bodies = [
        ("blocks", nested("<div>", "</div>", MAX_DEPTH)),
        ("tables", nested(table.0, table.1, MAX_DEPTH / 4)),
        ("lists", nested("<ul><li>", "</li></ul>", MAX_DEPTH / 2)),
        ("grids", nested(grid, "</div>", MAX_DEPTH / GRID_DEPTH_COST)),
        (
            "flex boxes",
            nested("<div style=\"display:flex\">", "</div>", MAX_DEPTH),
        ),
        (
            "boxes in lines",
            nested(
                "<span style=\"display:inline-block\">",
                "</span>",
                MAX_DEPTH,
            ),
        ),
        (
            "tables made of blocks",
            nested(
                "<div style=\"display:table\"><div style=\"display:table-row\"><div style=\"display:table-cell\">",
                "</div></div></div>",
                MAX_DEPTH / 3,
            ),
        ),
        // Deeper mails come down to the same depth.
        ("flattened blocks", nested("<div>", "</div>", 1_000)),
        ("flattened tables", nested(table.0, table.1, 250)),
        ("flattened grids", nested(grid, "</div>", 250)),
    ];
    for (name, body) in bodies {
        let shown = show(html_mail(&body), HALF_STACK)?;
        assert!(shown.formatted.contains("Deep words"), "{name}: {shown:?}");
    }
    Ok(())
}

#[test]
fn ordinary_newsletters_with_deep_tables_are_displayed_whole() -> TestResult {
    for levels in [30, 40, 50] {
        let mut body = String::new();
        for level in 0..levels {
            let _ = write!(
                body,
                "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tbody>\
                 <tr><td style=\"padding:2px\">Row {level}.</td></tr><tr><td align=\"center\">"
            );
        }
        body.push_str(
            "<p>Hello <b>Morgan</b>, <a href=\"https://example.org/offer\">see the offer</a></p>",
        );
        body.push_str(&"</td></tr></tbody></table>".repeat(levels));

        // The deepest one must fit in half the stack too.
        let stacks: &[usize] = if levels == 50 {
            &[MAIN_STACK, HALF_STACK]
        } else {
            &[MAIN_STACK]
        };
        for stack in stacks {
            let shown = show(html_mail(&body), *stack)?;
            assert!(shown.notices.is_empty(), "{:?}", shown.notices);
            for level in 0..levels {
                let row = format!("Row {level}.");
                assert!(
                    shown.formatted.contains(&row),
                    "{levels} levels: {row} is missing"
                );
            }
            assert!(shown.formatted.contains("Hello Morgan, see the offer"));
            // Every element of the mail is there: four per table, and the
            // paragraph with its two inline elements.
            assert!(shown.depth >= 4 * levels, "{} levels", shown.depth);
            assert!(
                shown.elements >= 6 * levels + 3,
                "{} elements",
                shown.elements
            );
        }
    }
    Ok(())
}

#[test]
fn elements_multiplied_by_the_parser_never_reach_the_screen() -> TestResult {
    let opened: Vec<String> = (0..1_000)
        .map(|index| format!("<b title=\"{index}\">"))
        .collect();
    let body = format!(
        "<div>{}</div>{}",
        opened.concat(),
        "<div>Kept text </div>".repeat(1_000)
    );
    let shown = show(html_mail(&body), MAIN_STACK)?;
    assert!(shown.plain.contains("Kept text"));
    assert!(has_notice(&shown, InboxLabels::FR.html_too_complex));
    assert!(shown.elements < MAX_ELEMENTS);
    Ok(())
}

#[test]
fn very_large_flat_mails_are_displayed_in_a_bounded_time() -> TestResult {
    // Megabytes of plain text: cut, and displayed in short blocks.
    let line = "A line of plain text, forty chars long.\r\n";
    let text = format!(
        "From: Sender <sender@example.org>\r\nSubject: Long\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nFirst words\r\n{}",
        line.repeat(2 * 1024 * 1024 / line.len())
    );
    let shown = show(text, MAIN_STACK)?;
    assert!(shown.plain.starts_with("First words"));
    assert!(has_notice(&shown, InboxLabels::FR.text_truncated));
    assert!(shown.blocks > 200, "{} blocks", shown.blocks);

    // An HTML part over the size limit.
    let paragraph = "<p>Some <b>words</b> in a paragraph</p>\r\n";
    let shown = show(html_mail(&paragraph.repeat(60_000)), MAIN_STACK)?;
    assert!(shown.plain.starts_with("Some words in a paragraph"));
    assert!(has_notice(&shown, InboxLabels::FR.html_too_large));

    // Under the size limit, over the number of elements.
    let shown = show(
        html_mail(&paragraph.repeat(MAX_ELEMENTS / 2 + 1)),
        MAIN_STACK,
    )?;
    assert!(shown.plain.starts_with("Some words in a paragraph"));
    assert!(has_notice(&shown, InboxLabels::FR.html_too_complex));

    // As many elements as a mail may have: displayed formatted.
    let shown = show(
        html_mail(&paragraph.repeat(MAX_ELEMENTS / 2 - 1)),
        MAIN_STACK,
    )?;
    assert!(shown.formatted.contains("Some words in a paragraph"));
    assert!(shown.notices.is_empty(), "{:?}", shown.notices);
    assert!(
        shown.elements >= MAX_ELEMENTS - 2,
        "{} elements",
        shown.elements
    );

    // One paragraph of a hundred kilobytes, which Blitz lays out in seconds.
    let shown = show(
        html_mail(&format!("<p>{}</p>", "word ".repeat(20_000))),
        MAIN_STACK,
    )?;
    assert!(shown.plain.starts_with("word word"));
    assert!(has_notice(&shown, InboxLabels::FR.html_too_complex));
    Ok(())
}

#[test]
fn a_plain_text_in_blocks_keeps_every_line_and_blank_line() -> TestResult {
    let plain = |paragraphs: usize| {
        format!(
            "From: Sender <sender@example.org>\r\nSubject: Text\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\r\n{}Last line.",
            "A paragraph of words.\r\nIts second line.\r\n\r\n".repeat(paragraphs)
        )
    };
    // The mail body is written with lines of 25.5 px.
    let lines = |shown: &Shown| shown.height / 25.5;

    // One block: three lines a paragraph, and the last line.
    let short = show(plain(10), MAIN_STACK)?;
    assert_eq!(short.blocks, 1);
    assert!(
        (lines(&short) - 31.0).abs() < 0.1,
        "{} lines",
        lines(&short)
    );

    // Many blocks: the same lines, none added and none lost at the cuts.
    let long = show(plain(1_000), MAIN_STACK)?;
    assert!(long.blocks > 15, "{} blocks", long.blocks);
    assert!(
        (lines(&long) - 3_001.0).abs() < 0.1,
        "{} lines",
        lines(&long)
    );
    Ok(())
}

#[test]
fn nested_styles_and_parts_leave_the_screen_standing() -> TestResult {
    // Parentheses nested in a style, in every way a CSS parser follows them.
    for (open, close) in [
        ("calc(", ")"),
        ("(", ")"),
        ("a(", ")"),
        ("[", "]"),
        ("(", ""),
    ] {
        let body = format!(
            "<p style=\"color:red;width:{}1px{}\">Styled words</p>",
            open.repeat(HUGE),
            close.repeat(HUGE)
        );
        let shown = show(html_mail(&body), MAIN_STACK)?;
        assert!(
            shown.formatted.contains("Styled words"),
            "{open}: {shown:?}"
        );
    }

    // Multiparts in multiparts.
    let mut raw = String::from(
        "From: Sender <sender@example.org>\r\nSubject: Nested\r\nMIME-Version: 1.0\r\n",
    );
    let levels = 10_000;
    for level in 0..levels {
        let _ = write!(
            raw,
            "Content-Type: multipart/mixed; boundary=\"b{level}\"\r\n\r\n--b{level}\r\n\
             Content-Type: text/plain\r\n\r\nText of level {level}\r\n--b{level}\r\n"
        );
    }
    raw.push_str("Content-Type: text/plain\r\n\r\nInnermost\r\n");
    for level in (0..levels).rev() {
        let _ = write!(raw, "--b{level}--\r\n");
    }
    let shown = show(raw, MAIN_STACK)?;
    assert!(shown.plain.contains("Text of level 0"), "{shown:?}");

    // Messages in messages.
    let mut raw = String::new();
    for level in 0..2_000 {
        let _ = write!(
            raw,
            "From: sender@example.org\r\nSubject: Level {level}\r\nMIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"m{level}\"\r\n\r\n--m{level}\r\n\
             Content-Type: text/html\r\n\r\n<p>Body of level {level}</p>\r\n--m{level}\r\n\
             Content-Type: message/rfc822\r\n\r\n"
        );
    }
    raw.push_str("From: sender@example.org\r\nSubject: Last\r\n\r\nInnermost\r\n");
    let shown = show(raw, MAIN_STACK)?;
    assert!(shown.formatted.contains("Body of level 0"), "{shown:?}");
    Ok(())
}

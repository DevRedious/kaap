//! Lays out a mail in the real inbox screen and measures what a reader
//! would see: nothing wider than the reading pane, a bold title that is
//! bold, hidden text that stays hidden, and a mail too wide for the pane
//! that can still be reached.
//!
//! The mails are fictitious, with `example.org` addresses. Nothing here opens
//! a window or the network.

#[path = "../examples/inbox_view/mod.rs"]
mod inbox_view;

use std::sync::Arc;

use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{AppScreen, AppView, InboxAction, InboxView};
use kaap_ui::theme::ThemeChoice;
use parley::PositionedLayoutItem;

use crate::inbox_view::{CARD_MAIL_PREVIEW, CARD_MAIL_TITLE};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Window sizes a mail is measured at.
const WINDOWS: [(u32, u32); 2] = [(1440, 900), (1024, 640)];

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

struct Screen {
    doc: DioxusDocument,
    size: (u32, u32),
}

/// How the glyphs of a text are drawn: the font file, its variation
/// settings and whether the weight is faked.
#[derive(Debug, PartialEq)]
struct Face {
    font: u64,
    variations: Vec<i16>,
    emboldened: bool,
    width: f32,
}

impl Screen {
    fn new(raw: &[u8], size: (u32, u32)) -> Self {
        let mut view = inbox_view::sample_inbox();
        view.reading = inbox_view::raw_reading(raw);
        let config = DocumentConfig {
            viewport: Some(Viewport::new(size.0, size.1, 1.0, ColorScheme::Dark)),
            net_provider: Some(Arc::new(LocalOnlyNetProvider::default())),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            ..DocumentConfig::default()
        };
        let mut doc =
            DioxusDocument::new(VirtualDom::new_with_props(App, AppProps { view }), config);
        doc.initial_build();
        doc.inner.resolve(0.0);
        Self { doc, size }
    }

    fn html(body: &str, size: (u32, u32)) -> Self {
        let raw = format!(
            "From: Sender <sender@example.org>\r\nSubject: Layout\r\nMIME-Version: 1.0\r\n\
             Content-Type: text/html; charset=utf-8\r\n\r\n{body}\r\n"
        );
        Self::new(raw.as_bytes(), size)
    }

    fn one(&self, selector: &str) -> Result<usize, String> {
        self.doc
            .inner
            .query_selector(selector)
            .map_err(|_| format!("invalid selector {selector}"))?
            .ok_or_else(|| format!("nothing matches {selector}"))
    }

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
            current = node.layout_parent.get();
        }
        Ok([left, top, size.width, size.height])
    }

    /// Elements of the mail, the box that holds it excluded.
    fn mail_elements(&self) -> Result<Vec<usize>, String> {
        let mut elements = Vec::new();
        let mut pending = vec![self.one(".k-mail__html")?];
        while let Some(id) = pending.pop() {
            let node = self.doc.inner.get_node(id).ok_or("missing node")?;
            pending.extend(node.children.iter().copied());
            if node.is_element() {
                elements.push(id);
            }
        }
        elements.remove(0);
        Ok(elements)
    }

    /// The innermost element of the mail whose text is exactly `words`.
    fn holding(&self, words: &str) -> Result<usize, String> {
        self.mail_elements()?
            .into_iter()
            .filter(|id| {
                self.doc
                    .inner
                    .get_node(*id)
                    .is_some_and(|node| node.text_content().trim() == words)
            })
            .last()
            .ok_or_else(|| format!("no element holds \"{words}\""))
    }

    /// How the text of an element is drawn.
    fn face(&self, node_id: usize) -> Result<Face, String> {
        // The text of an element is laid out by the nearest block around it.
        let mut current = Some(node_id);
        while let Some(id) = current {
            let node = self.doc.inner.get_node(id).ok_or("missing node")?;
            if let Some(layout) = node
                .element_data()
                .and_then(|element| element.inline_layout_data.as_ref())
            {
                for line in layout.layout.lines() {
                    for item in line.items() {
                        if let PositionedLayoutItem::GlyphRun(run) = item {
                            let font = run.run().font();
                            return Ok(Face {
                                font: font.data.id(),
                                variations: run.run().normalized_coords().to_vec(),
                                emboldened: run.run().synthesis().embolden(),
                                width: layout.layout.width(),
                            });
                        }
                    }
                }
            }
            current = node.parent;
        }
        Err("no text laid out".to_string())
    }

    /// The window, as RGBA pixels.
    fn pixels(&self) -> Vec<u8> {
        anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| blitz_paint::paint_scene(scene, &self.doc.inner, 1.0, self.size.0, self.size.1),
            self.size.0,
            self.size.1,
        )
    }
}

/// The color of a pixel of the window.
fn pixel(pixels: &[u8], size: (u32, u32), x: f32, y: f32) -> [u8; 3] {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "window coordinates are small and positive"
    )]
    let index = ((y as u32).min(size.1 - 1) * size.0 + (x as u32).min(size.0 - 1)) as usize * 4;
    [pixels[index], pixels[index + 1], pixels[index + 2]]
}

/// Checks that no element of the mail is wider than the box of the mail, or
/// placed outside of it.
fn assert_nothing_sticks_out(screen: &Screen) -> TestResult {
    let [left, _, width, _] = screen.frame(screen.one(".k-mail__html")?)?;
    for id in screen.mail_elements()? {
        let [element_left, _, element_width, _] = screen.frame(id)?;
        // Blitz gives no box to rows and row groups.
        if element_width == 0.0 {
            continue;
        }
        let tag = screen
            .doc
            .inner
            .get_node(id)
            .and_then(|node| node.element_data())
            .map_or_default(|element| element.name.local.to_string());
        assert!(
            element_left >= left - 0.6 && element_left + element_width <= left + width + 0.6,
            "<{tag}> spans {element_left}..{} in a mail spanning {left}..{} ({:?} window)",
            element_left + element_width,
            left + width,
            screen.size
        );
    }
    Ok(())
}

#[test]
fn the_card_mail_fits_the_reading_pane_at_every_window_size() -> TestResult {
    for size in WINDOWS {
        let screen = Screen::new(inbox_view::CARD_MAIL.as_bytes(), size);
        assert_nothing_sticks_out(&screen)?;

        // The table of labels and values is as wide as the padded cell
        // leaves: the card, less its border and 32 px on each side.
        let [card_left, _, card_width, _] = screen.frame(
            screen
                .mail_elements()?
                .into_iter()
                .find(|id| {
                    screen.doc.inner.get_node(*id).is_some_and(|node| {
                        node.attr(blitz_dom::local_name!("style"))
                            .is_some_and(|style| style.contains("max-width:560px"))
                    })
                })
                .ok_or("no card")?,
        )?;
        assert!(card_width <= 562.5, "the card is {card_width} px wide");
        let [label_left, ..] = screen.frame(screen.holding("Order number")?)?;
        let [value_left, _, value_width, _] = screen.frame(screen.holding("4821")?)?;
        assert!(
            (label_left - (card_left + 33.0)).abs() <= 1.0,
            "labels start at {label_left}"
        );
        let table_width = value_left + value_width - label_left;
        assert!(
            (table_width - (card_width - 66.0)).abs() <= 1.0,
            "the table is {table_width} px wide in a card of {card_width}"
        );

        // Neither the title of the page nor the preview text is displayed.
        let mail = screen.one(".k-mail__html")?;
        let text = screen
            .doc
            .inner
            .get_node(mail)
            .map_or_default(blitz_dom::Node::text_content);
        assert!(!text.contains(CARD_MAIL_TITLE), "{text}");
        assert!(!text.contains("Only for Outlook"), "{text}");
        let [.., preview_height] = screen.frame(screen.holding(CARD_MAIL_PREVIEW)?)?;
        assert!(
            preview_height <= 0.6,
            "the preview text is {preview_height} px high"
        );

        // The title: 22 px, 1.3 for the line. How many lines it takes depends
        // on the fonts of the machine.
        let [.., title_height] = screen.frame(screen.holding("Your order is confirmed")?)?;
        let lines = title_height / 28.6;
        assert!(
            (1.0..=4.1).contains(&lines) && (lines - lines.round()).abs() <= 0.03,
            "the title is {title_height} px high"
        );
    }
    Ok(())
}

#[test]
fn a_weight_of_600_is_visible_when_the_first_fonts_do_not_exist() -> TestResult {
    const FAMILIES: &str = "'Marque',-apple-system,'Segoe UI',Roboto,Arial,sans-serif";
    let screen = Screen::html(
        &format!(
            "<p style=\"font:400 22px/1.3 {FAMILIES}\">Regular words here</p>\
             <p style=\"font:600 22px/1.3 {FAMILIES}\">Regular words here!</p>\
             <p style=\"font:400 22px/1.3 {FAMILIES};font-weight:700\">Regular words here?</p>"
        ),
        WINDOWS[0],
    );
    let regular = screen.face(screen.holding("Regular words here")?)?;
    for words in ["Regular words here!", "Regular words here?"] {
        let bold = screen.face(screen.holding(words)?)?;
        // Another file, another weight of a variable font, or a faked bold:
        // any of the three thickens the letters.
        assert!(
            bold.font != regular.font || bold.variations != regular.variations || bold.emboldened,
            "{words} is drawn like the regular text: {bold:?}"
        );
    }
    Ok(())
}

#[test]
fn a_mail_wider_than_the_pane_is_reachable_and_never_cut() -> TestResult {
    for size in WINDOWS {
        let screen_width = f32::from(u16::try_from(size.0)?);
        let mut screen = Screen::html(
            "<table width=\"1400\" cellpadding=\"0\" cellspacing=\"0\"><tr>\
             <td width=\"1300\">Start of the wide row</td><td width=\"100\">End words</td></tr></table>",
            size,
        );
        let mail = screen.one(".k-mail__html")?;
        let [mail_left, _, mail_width, _] = screen.frame(mail)?;
        // The box of the mail stays in the window: the mail scrolls in it.
        assert!(mail_left + mail_width <= screen_width, "{size:?}");
        let end = screen.holding("End words")?;
        let [end_left, _, end_width, _] = screen.frame(end)?;
        assert!(
            end_left + end_width > mail_left + mail_width,
            "the row is not wider than the pane"
        );

        // Scrolling sideways, as a trackpad or Shift and the wheel do,
        // brings the end of the row into the box.
        let mut moved = 0.0_f64;
        for _ in 0..200 {
            if !screen
                .doc
                .inner
                .scroll_node_by_has_changed(mail, -60.0, 0.0)
            {
                break;
            }
            moved += 60.0;
        }
        screen.doc.inner.resolve(10.0);
        let scrolled = screen
            .doc
            .inner
            .get_node(mail)
            .map_or(0.0, |node| node.scroll_offset.x);
        assert!(
            scrolled > 0.0 && moved > 0.0,
            "the mail does not scroll sideways"
        );
        #[expect(clippy::cast_possible_truncation, reason = "a scroll offset in px")]
        let end_right = end_left + end_width - scrolled as f32;
        assert!(
            end_right <= mail_left + mail_width + 0.6,
            "the end of the row stays at {end_right}, past {}",
            mail_left + mail_width
        );
    }
    Ok(())
}

#[test]
fn hidden_text_and_rounded_cells_are_painted_as_the_mail_asks() -> TestResult {
    let size = WINDOWS[0];
    let screen = Screen::html(
        "<p style=\"margin:0;font-size:40px;color:#000000;visibility:hidden\">Ghost words</p>\
         <p style=\"margin:0;font-size:40px;color:#000000;opacity:0\">Faded words</p>\
         <p style=\"margin:0;font-size:40px;color:#000000\">Solid words</p>\
         <table cellpadding=\"0\" cellspacing=\"0\"><tr>\
         <td style=\"background:#ff0000;border-radius:0 24px 24px 0;padding:30px 60px\">Rounded cell</td>\
         </tr></table>",
        size,
    );
    let pixels = screen.pixels();
    let paper = [255, 255, 255];
    // How many pixels of a line of text are not the white of the paper.
    let ink = |words: &str| -> Result<usize, String> {
        let [left, top, width, height] = screen.frame(screen.holding(words)?)?;
        let mut count = 0;
        let mut y = top + 4.0;
        while y < top + height - 4.0 {
            let mut x = left;
            while x < left + width.min(300.0) {
                if pixel(&pixels, size, x, y) != paper {
                    count += 1;
                }
                x += 1.0;
            }
            y += 1.0;
        }
        Ok(count)
    };
    assert!(ink("Solid words")? > 200, "the test does not see text");
    assert_eq!(ink("Ghost words")?, 0, "visibility:hidden is painted");
    assert_eq!(ink("Faded words")?, 0, "opacity:0 is painted");

    // The cell is red, square on the left, round on the right. Its padding
    // keeps the letters away from the pixels looked at.
    let [left, top, width, height] = screen.frame(screen.holding("Rounded cell")?)?;
    let red = [255, 0, 0];
    assert_eq!(pixel(&pixels, size, left + width / 2.0, top + 2.0), red);
    assert_eq!(pixel(&pixels, size, left + 1.0, top + 1.0), red);
    assert_eq!(pixel(&pixels, size, left + 1.0, top + height - 2.0), red);
    assert_eq!(pixel(&pixels, size, left + width - 2.0, top + 1.0), paper);
    assert_eq!(
        pixel(&pixels, size, left + width - 2.0, top + height - 2.0),
        paper
    );
    Ok(())
}

//! What a mail looks like once prepared and laid out by Blitz, compared with
//! what a browser makes of the same markup: hidden elements stay hidden, the
//! `font` shorthand keeps its size, weight and line height, and a table
//! sized in percent fits inside the padding of its parent.
//!
//! The mails are fictitious, with `example.org` addresses. Nothing here opens
//! a window or the network.

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use kaap_render::{prepare_eml, prepare_eml_embedded};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn mail(html: &str) -> String {
    format!(
        "From: Sender <sender@example.org>\r\nTo: reader@example.org\r\nSubject: Layout\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n"
    )
}

fn prepared(html: &str) -> Result<String, Box<dyn std::error::Error>> {
    Ok(prepare_eml_embedded(mail(html).as_bytes(), false)?
        .html
        .trim()
        .to_string())
}

/// A box Blitz laid out: its tag, left edge, width, height and own text.
#[derive(Debug, Clone)]
struct Laid {
    tag: String,
    left: f32,
    width: f32,
    height: f32,
    text: String,
}

/// Lays out a prepared fragment in a page `page` px wide, without margins.
fn lay_out(fragment: &str, page: u32) -> Result<Vec<Laid>, Box<dyn std::error::Error>> {
    let html = format!(
        "<!DOCTYPE html><html><body style=\"margin:0\"><div id=\"mail\">{fragment}</div></body></html>"
    );
    let mut doc = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            viewport: Some(Viewport::new(page, 600, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    doc.resolve(0.0);

    let mut boxes = Vec::new();
    let mut pending = vec![(doc.root_element().id, 0.0_f32)];
    while let Some((id, parent_left)) = pending.pop() {
        let node = doc.get_node(id).ok_or("missing node")?;
        let left = parent_left + node.final_layout.location.x;
        if let Some(element) = node.element_data() {
            boxes.push(Laid {
                tag: element.name.local.to_string(),
                left,
                width: node.final_layout.size.width,
                height: node.final_layout.size.height,
                text: element
                    .inline_layout_data
                    .as_ref()
                    .map_or_default(|layout| {
                        layout
                            .text
                            .split_ascii_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                    }),
            });
        }
        if let Some(children) = node.layout_children.borrow().as_ref() {
            pending.extend(children.iter().rev().map(|child| (*child, left)));
        }
    }
    Ok(boxes)
}

fn lay_out_mail(html: &str, page: u32) -> Result<Vec<Laid>, Box<dyn std::error::Error>> {
    lay_out(&prepared(html)?, page)
}

/// The box whose own text holds `words`.
fn holding<'a>(boxes: &'a [Laid], words: &str) -> Result<&'a Laid, String> {
    boxes
        .iter()
        .rev()
        .find(|laid| laid.text.contains(words) && laid.height > 0.0)
        .ok_or_else(|| format!("\"{words}\" is not laid out"))
}

fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 0.6
}

#[test]
fn elements_that_never_show_their_text_are_removed_with_it() -> TestResult {
    let cases = [
        (
            "<html><head><title>Page title</title><meta charset=\"utf-8\"></head><body><p>Body words</p></body></html>",
            "<p>Body words</p>",
        ),
        // Wherever the title is written, and whatever its case.
        (
            "<p>Before</p><TITLE>Late title</TITLE><p>After</p>",
            "<p>Before</p><p>After</p>",
        ),
        (
            "<p>a</p><script>var hidden = '<p>code</p>';</script><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><noscript><p>No script words</p></noscript><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><template><p>Template words</p></template><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><textarea>Typed <b>words</b></textarea><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><iframe>Frame words</iframe><noframes>No frames</noframes><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><style>p { color: red }</style><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        // Conditional comments: what Outlook alone reads is hidden, what
        // every other reader is meant to see is kept.
        (
            "<p>a</p><!--[if mso]><table><tr><td>Outlook only</td></tr></table><![endif]--><p>b</p>",
            "<p>a</p><p>b</p>",
        ),
        (
            "<p>a</p><!--[if !mso]><!--><p>Everyone else</p><!--<![endif]--><p>b</p>",
            "<p>a</p><p>Everyone else</p><p>b</p>",
        ),
        (
            "<p>a</p><![if !mso]><p>Revealed</p><![endif]><p>b</p>",
            "<p>a</p><p>Revealed</p><p>b</p>",
        ),
        // An unknown element is dropped alone: its text is body text.
        (
            "<section><p>Section words</p></section><o:p>Office words</o:p>",
            "<p>Section words</p>Office words",
        ),
    ];
    for (html, expected) in cases {
        assert_eq!(prepared(html)?, expected, "{html}");
    }
    Ok(())
}

#[test]
fn a_hidden_element_never_closed_does_not_swallow_the_body() -> TestResult {
    let cases = [
        (
            "<head><title>Broken title<body><p>Body words</p>",
            "Broken title<p>Body words</p>",
        ),
        (
            "<p>a</p><textarea>Typed<p>Body words</p>",
            "<p>a</p>Typed<p>Body words</p>",
        ),
        (
            "<p>a</p><noscript><p>Body words</p>",
            "<p>a</p><p>Body words</p>",
        ),
        (
            "<p>a</p><template><p>Body words</p>",
            "<p>a</p><p>Body words</p>",
        ),
        (
            "<p>a</p><!-- never closed <p>Body words</p>",
            "<p>a</p> never closed <p>Body words</p>",
        ),
        // A closed one before an open one: only the open one is revealed.
        (
            "<title>Real title</title><p>a</p><TITLE lang=\"en\">Broken<p>Body words</p>",
            "<p>a</p>Broken<p>Body words</p>",
        ),
        // Not the tag it looks like.
        (
            "<titles>kept</titles><p>Body words</p>",
            "kept<p>Body words</p>",
        ),
    ];
    for (html, expected) in cases {
        assert_eq!(prepared(html)?, expected, "{html}");
        // The document path, with its style sheets, hides and reveals the same.
        let document = prepare_eml(mail(html).as_bytes(), false)?;
        assert!(document.html.contains("Body words"), "{html}");
    }
    Ok(())
}

#[test]
fn the_font_shorthand_keeps_size_weight_and_line_height() -> TestResult {
    const FAMILIES: &str = "'Marque',-apple-system,'Segoe UI',Roboto,Arial,sans-serif";

    // The shorthand survives the sanitizer, in its place among the others.
    let html = prepared(&format!(
        "<h1 style=\"color:red;font:600 22px/1.3 {FAMILIES};margin:0\">Title</h1>"
    ))?;
    assert!(html.contains("color:red;font:600 22px"), "{html}");
    assert!(html.contains("sans-serif;margin:0"), "{html}");

    let height = |style: &str| -> Result<f32, Box<dyn std::error::Error>> {
        let boxes = lay_out_mail(
            &format!("<div style=\"margin:0;{style}\">Title words</div>"),
            800,
        )?;
        Ok(holding(&boxes, "Title words")?.height)
    };
    // A line height without unit multiplies the size, one in px is taken as is.
    assert!(close(
        height(&format!("font:600 22px/1.3 {FAMILIES}"))?,
        28.6
    ));
    assert!(close(
        height(&format!("font:600 22px/30px {FAMILIES}"))?,
        30.0
    ));
    assert!(close(
        height("font:italic bold 20px/2 'Segoe UI', sans-serif")?,
        40.0
    ));

    // Order and `!important` are those of the mail.
    assert!(close(
        height(&format!("font:600 22px/1.3 {FAMILIES};line-height:50px"))?,
        50.0
    ));
    assert!(close(
        height(&format!("line-height:50px;font:600 22px/1.3 {FAMILIES}"))?,
        28.6
    ));
    assert!(close(
        height(&format!(
            "line-height:50px !important;font:600 22px/1.3 {FAMILIES}"
        ))?,
        50.0
    ));
    assert!(close(
        height(&format!(
            "font:600 22px/1.3 {FAMILIES} !important;line-height:50px"
        ))?,
        28.6
    ));

    // An invalid shorthand is ignored, and what stands around it applies.
    assert!(close(
        height("font-size:10px;line-height:2;font:bogus;font:22px")?,
        20.0
    ));
    Ok(())
}

/// The mail of the report: a card with a border, a padded cell, and a table
/// as wide as what the padding leaves.
fn card(inner: &str, cell: &str) -> String {
    format!(
        "<div style=\"max-width:560px;border:1px solid #cccccc;box-sizing:border-box\">\
         <table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tr><td {cell}>{inner}</td></tr></table></div>"
    )
}

#[test]
fn a_table_sized_in_percent_fits_inside_the_padding_of_its_parent() -> TestResult {
    let label_value = |attributes: &str| {
        format!(
            "<table {attributes} cellpadding=\"0\" cellspacing=\"0\"><tr><td>Label</td><td>Value words</td></tr></table>"
        )
    };
    // Width left in a 560 px card by a 1 px border and 32 px of padding.
    let inside = 560.0 - 2.0 - 64.0;

    let cases: Vec<(&str, String, f32)> = vec![
        (
            "padding in a style",
            card(&label_value("width=\"100%\""), "style=\"padding:32px\""),
            inside,
        ),
        (
            "width in a style",
            card(
                &label_value("style=\"width:100%\""),
                "style=\"padding:32px\"",
            ),
            inside,
        ),
        (
            "half the width",
            card(&label_value("width=\"50%\""), "style=\"padding:32px\""),
            inside / 2.0,
        ),
        (
            "a width in px",
            card(&label_value("width=\"300\""), "style=\"padding:32px\""),
            300.0,
        ),
        (
            "padding on each side",
            card(
                &label_value("width=\"100%\""),
                "style=\"padding-left:40px;padding-right:24px\"",
            ),
            inside,
        ),
        (
            "padding and border on the cell",
            card(
                &label_value("width=\"100%\""),
                "style=\"padding:22px;border:10px solid #000000\"",
            ),
            inside,
        ),
        (
            "padding counted in the width of the cell",
            card(
                &label_value("width=\"100%\""),
                "style=\"padding:32px;box-sizing:border-box;width:100%\"",
            ),
            inside,
        ),
        (
            "a padded block, not a cell",
            format!(
                "<div style=\"width:558px;padding:32px;box-sizing:border-box\">{}</div>",
                label_value("width=\"100%\"")
            ),
            inside,
        ),
        (
            "a table made of blocks",
            card(
                "<div style=\"display:table;width:100%\"><div style=\"display:table-row\">\
                 <div style=\"display:table-cell\">Label</div><div style=\"display:table-cell\">Value words</div></div></div>",
                "style=\"padding:32px\"",
            ),
            inside,
        ),
    ];
    for (name, html, expected) in cases {
        let boxes = lay_out_mail(&html, 1000)?;
        let cell = holding(&boxes, "Value words")?;
        let label = holding(&boxes, "Label")?;
        let table_width = cell.left + cell.width - label.left;
        assert!(
            close(table_width, expected),
            "{name}: {table_width} px wide, {expected} expected"
        );
        // The table starts where the padding ends.
        assert!(label.left >= 1.0 + 22.0, "{name}: starts at {}", label.left);
    }
    Ok(())
}

#[test]
fn cellpadding_is_the_padding_of_every_cell_of_its_table() -> TestResult {
    // Blitz does not read the attribute: the padding is written on the cells.
    let padded = "<table width=\"560\" cellpadding=\"32\" cellspacing=\"0\"><tr><td>\
                  <table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tr><td>Label</td><td>Value words</td></tr></table>\
                  </td></tr></table>";
    let boxes = lay_out_mail(padded, 1000)?;
    let (label, cell) = (holding(&boxes, "Label")?, holding(&boxes, "Value words")?);
    assert!(
        close(cell.left + cell.width - label.left, 560.0 - 64.0),
        "{label:?} {cell:?}"
    );
    assert!(close(label.left, 32.0), "starts at {}", label.left);

    // `cellpadding="0"` removes the pixel Blitz pads every cell with, and
    // the style of a cell has the last word.
    let tight = "<table width=\"400\" cellpadding=\"0\" cellspacing=\"0\"><tr><td>Tight words</td>\
                 <td style=\"padding-left:12px\">Own words</td></tr></table>\
                 <table width=\"400\"><tr><td>Default words</td></tr></table>";
    let kept = prepared(tight)?;
    assert!(
        kept.contains("<td style=\"padding:0px\">Tight words</td>"),
        "{kept}"
    );
    assert!(
        kept.contains("<td style=\"padding:0px;padding-left:12px\">"),
        "{kept}"
    );
    assert!(kept.contains("<td>Default words</td>"), "{kept}");
    Ok(())
}

#[test]
fn nested_tables_columns_and_spans_stay_inside_their_parents() -> TestResult {
    // Three levels, each in a padded cell, then columns and a spanning cell.
    // Blitz reads the width of the columns in the first row only.
    let html = "<table width=\"600\" cellpadding=\"0\" cellspacing=\"0\"><tr><td style=\"padding:20px\">\
        <table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tr><td style=\"padding:10px 30px\">\
        <table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\">\
        <tr><td width=\"50%\">First column</td><td width=\"25%\">Second column</td><td width=\"25%\">Third column</td></tr>\
        <tr><td colspan=\"3\" style=\"padding:4px\">Spanning words</td></tr>\
        </table></td></tr></table></td></tr></table>";
    let boxes = lay_out_mail(html, 1000)?;
    // 600, less 40 of padding, less 60 of padding.
    let inner = 600.0 - 40.0 - 60.0;
    let spanning = holding(&boxes, "Spanning words")?;
    assert!(close(spanning.left, 50.0), "starts at {}", spanning.left);
    assert!(close(spanning.width, inner), "{} px wide", spanning.width);
    let (first, third) = (
        holding(&boxes, "First column")?,
        holding(&boxes, "Third column")?,
    );
    assert!(close(first.left, 50.0));
    assert!(close(first.width, inner / 2.0), "{} px wide", first.width);
    assert!(close(third.left + third.width, 50.0 + inner));

    // No box of the mail goes past the outer table.
    for laid in boxes
        .iter()
        .filter(|laid| laid.tag != "html" && laid.tag != "body")
    {
        assert!(
            laid.left + laid.width <= 1000.0 + 0.6,
            "{} goes to {}",
            laid.tag,
            laid.left + laid.width
        );
        if ["td", "table", "tr", "tbody"].contains(&laid.tag.as_str()) {
            assert!(laid.left + laid.width <= 600.6, "{laid:?}");
        }
    }
    Ok(())
}

#[test]
fn a_table_is_not_framed_where_the_frame_would_change_the_layout() -> TestResult {
    // In a flex row the table is the item: a block around it would become
    // the item in its place.
    let flex = prepared(
        "<div style=\"display:flex\"><table width=\"50%\"><tr><td>a</td></tr></table></div>",
    )?;
    assert!(!flex.contains("<div><table"), "{flex}");
    // At the top of the mail there is no padding to take away.
    let top = prepared("<table width=\"100%\"><tr><td>a</td></tr></table>")?;
    assert!(top.starts_with("<table"), "{top}");
    // A width in px needs nothing.
    let fixed = prepared("<div><table width=\"300\"><tr><td>a</td></tr></table></div>")?;
    assert!(!fixed.contains("<div><div>"), "{fixed}");
    Ok(())
}

#[test]
fn what_a_mail_hides_without_display_none_stays_hidden() -> TestResult {
    // The usual preview text: zero height, clipped, transparent.
    let html = "<div style=\"max-height:0;overflow:hidden;opacity:0;visibility:hidden;font-size:1px\">Preview words</div><p>Body words</p>";
    let kept = prepared(html)?;
    for declaration in [
        "max-height:0",
        "overflow:hidden",
        "opacity:0",
        "visibility:hidden",
    ] {
        assert!(kept.contains(declaration), "{declaration} is gone: {kept}");
    }
    let boxes = lay_out(&kept, 800)?;
    let preview = boxes
        .iter()
        .find(|laid| laid.text.contains("Preview words"))
        .ok_or("the preview text is not in the document")?;
    assert!(close(preview.height, 0.0), "{} px high", preview.height);
    assert!(holding(&boxes, "Body words")?.height > 0.0);

    // A mail gets no scroll bar of its own.
    let scrolling = prepared(
        "<div style=\"overflow:scroll;height:20px\">a</div><div style=\"overflow:auto\">b</div>",
    )?;
    assert!(!scrolling.contains("overflow"), "{scrolling}");
    Ok(())
}

#[test]
fn content_misplaced_in_a_table_is_displayed_before_it_like_in_a_browser() -> TestResult {
    // An HTML parser moves what is not in a cell before the table. This is
    // what makes html5ever write "foster parenting not implemented".
    let html = "<p>Before</p><table>Stray words<tr>Row words<td>Cell words</td><div>Block words</div></tr>\
                <p>Paragraph words</p></table><p>After</p>";
    let kept = prepared(html)?;
    let order = [
        "Before",
        "Stray words",
        "Row words",
        "Block words",
        "Paragraph words",
        "Cell words",
        "After",
    ];
    let positions: Vec<usize> = order
        .iter()
        .map(|words| {
            kept.find(words)
                .ok_or_else(|| format!("{words} is lost: {kept}"))
        })
        .collect::<Result<_, _>>()?;
    assert!(positions.is_sorted(), "{kept}");

    let boxes = lay_out(&kept, 800)?;
    for words in order {
        assert!(holding(&boxes, words)?.width > 0.0, "{words}");
    }
    Ok(())
}

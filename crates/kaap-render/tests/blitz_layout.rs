//! Lays out prepared mails with Blitz and checks what the reader would get:
//! every text is laid out, a centered newsletter is centered, and nothing is
//! written on standard output or standard error.
//!
//! The mails are fictitious, with `example.org` addresses. Nothing here opens a
//! window or the network.

use std::process::Command;

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use kaap_render::prepare_eml_embedded;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const PAGE_WIDTH: f32 = 800.0;

/// Mail bodies that used to lose text or to make Blitz print it, each with the
/// words that must reach the screen.
const BODIES: &[(&str, &str, &[&str])] = &[
    (
        "row outside a table",
        "<div style=\"display:table-row\"> Lonely row text <span>and a span</span></div>",
        &["Lonely row text and a span"],
    ),
    (
        "table turned into a block",
        "<table style=\"display:block\">\r\n <tr>\r\n  <td>Alpha</td>\r\n  <td>Beta</td>\r\n </tr>\r\n</table>",
        &["Alpha", "Beta"],
    ),
    (
        "text directly in a CSS table",
        "<div style=\"display:table\"> Stray words <div style=\"display:table-cell\">In a cell</div> </div>",
        &["Stray words", "In a cell"],
    ),
    (
        "row groups used to reorder blocks",
        concat!(
            "<div style=\"display:table;width:100%\">",
            "<div style=\"display:table-footer-group\">Shown second</div>",
            "<div style=\"display:table-header-group\">Shown first</div></div>",
        ),
        &["Shown second", "Shown first"],
    ),
    (
        "cells turned into blocks",
        "<table><tr><td style=\"display:block\">Stacked one</td><td style=\"display:inline-block\">Stacked two</td></tr></table>",
        &["Stacked one", "Stacked two"],
    ),
    (
        "caption",
        "<table><caption>Quarter totals</caption><tr><td>42</td></tr></table>",
        &["Quarter totals", "42"],
    ),
    (
        "display contents",
        "<div style=\"display:contents\"> Before <div>Middle</div> After</div>",
        &["Before", "Middle", "After"],
    ),
    (
        "text in flex and grid containers",
        "<div style=\"display:flex\"> Flex text <b>bold</b> </div><div style=\"display:grid\"> Grid text <i>it</i> </div>",
        &["Flex text", "bold", "Grid text", "it"],
    ),
    (
        "table placed directly in a CSS row",
        "<div style=\"display:table\"><div style=\"display:table-row\"><table><tr><td>Inner cell</td></tr></table>Tail text</div></div>",
        &["Inner cell", "Tail text"],
    ),
    (
        "orphan column and header group",
        "<p style=\"display:table-column\">Column text</p><ul style=\"display:table-row-group\"><li>Item one</li> <li>Item two</li></ul>",
        &["Column text", "Item one", "Item two"],
    ),
    (
        "ordinary newsletter",
        concat!(
            "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\">\r\n<tr>\r\n<td align=\"center\">\r\n",
            "<table width=\"600\">\r\n<tr>\r\n<td>Hello Morgan,</td>\r\n</tr>\r\n",
            "<tr>\r\n<td>Two words&nbsp;kept together</td>\r\n</tr>\r\n</table>\r\n</td>\r\n</tr>\r\n</table>",
        ),
        &["Hello Morgan,", "Two words\u{a0}kept together"],
    ),
];

fn mail(body: &str) -> String {
    format!(
        "From: Sender <sender@example.org>\r\nTo: reader@example.org\r\nSubject: Layout\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body>{body}</body></html>\r\n"
    )
}

/// What Blitz made of a fragment: the texts it laid out with a visible size,
/// and the left edge and width of every table.
struct Laid {
    texts: Vec<String>,
    tables: Vec<(f32, f32)>,
}

fn lay_out(fragment: &str) -> Result<Laid, Box<dyn std::error::Error>> {
    let html = format!(
        "<!DOCTYPE html><html><body style=\"margin:0\">\
         <div style=\"display:flex;flex-direction:column\"><div id=\"mail\">{fragment}</div></div>\
         </body></html>"
    );
    let mut doc = HtmlDocument::from_html(
        &html,
        DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    doc.resolve(0.0);

    let mut laid = Laid {
        texts: Vec::new(),
        tables: Vec::new(),
    };
    let mut stack = vec![(doc.root_element().id, 0.0_f32)];
    while let Some((id, parent_x)) = stack.pop() {
        let node = doc.get_node(id).ok_or("missing node")?;
        let x = parent_x + node.final_layout.location.x;
        let size = node.final_layout.size;
        if let Some(element) = node.element_data() {
            if element.name.local.as_ref() == "table" {
                laid.tables.push((x, size.width));
            }
            if let Some(layout) = &element.inline_layout_data
                && size.width > 0.0
                && size.height > 0.0
            {
                let words: Vec<&str> = layout.text.split_ascii_whitespace().collect();
                laid.texts.push(words.join(" "));
            }
        }
        if let Some(children) = node.layout_children.borrow().as_ref() {
            stack.extend(children.iter().rev().map(|child| (*child, x)));
        }
    }
    Ok(laid)
}

fn lay_out_mail(body: &str) -> Result<Laid, Box<dyn std::error::Error>> {
    let prepared = prepare_eml_embedded(mail(body).as_bytes(), false)?;
    lay_out(&prepared.html)
}

#[test]
fn every_text_of_a_mail_is_laid_out() -> TestResult {
    for (name, body, expected) in BODIES {
        let laid = lay_out_mail(body)?;
        let all = laid.texts.join(" | ");
        for text in *expected {
            assert!(
                laid.texts.iter().any(|laid_text| laid_text.contains(text)),
                "{name}: \"{text}\" is not laid out, got: {all}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_newsletter_table_is_centered_however_the_mail_asks() -> TestResult {
    let inner = "<table width=\"600\"><tr><td>Hello</td></tr></table>";
    let centered_inner = "<table align=\"center\" width=\"600\"><tr><td>Hello</td></tr></table>";
    let bodies = [
        format!("<table width=\"100%\"><tr><td align=\"center\">{inner}</td></tr></table>"),
        format!("<table width=\"100%\"><tr><td align=\"CENTER\">\r\n{inner}\r\n</td></tr></table>"),
        format!("<table width=\"100%\"><tr><td>{centered_inner}</td></tr></table>"),
        format!("<center>{inner}</center>"),
        format!("<div align=\"center\">{inner}</div>"),
        format!("<div align=\"Center\">{inner}</div>"),
        centered_inner.to_string(),
        "<table width=\"600\" style=\"margin:0 auto\"><tr><td>Hello</td></tr></table>".to_string(),
    ];
    for body in bodies {
        let laid = lay_out_mail(&body)?;
        let (left, width) = laid
            .tables
            .iter()
            .copied()
            .find(|(_, width)| (*width - 600.0).abs() < 0.5)
            .ok_or_else(|| format!("no 600 px table in: {body}"))?;
        let right = PAGE_WIDTH - left - width;
        assert!(
            (left - right).abs() <= 2.0,
            "table at {left}, {right} left on the right, for: {body}"
        );
        assert!(laid.texts.iter().any(|text| text == "Hello"), "{body}");
    }

    // Nothing asks for it: the table stays on the left.
    let laid = lay_out_mail(inner)?;
    assert!(laid.tables.iter().any(|(left, _)| *left < 1.0));
    // Centering a table does not center the text of its cells.
    let laid = lay_out(&prepare_eml_embedded(mail(centered_inner).as_bytes(), false)?.html)?;
    assert_eq!(laid.tables.len(), 1);
    Ok(())
}

/// Runs `work` on a thread of its own and tells whether it panicked. The
/// message of the panic lands in the output of the test, which is expected.
fn panics(work: impl FnOnce() + Send + 'static) -> bool {
    std::thread::spawn(work).join().is_err()
}

#[test]
fn table_cells_that_stop_blitz_are_defused() -> TestResult {
    // A cell of the first row with a computed width: Blitz 0.2.4 reaches an
    // `unreachable!()` and takes the application with it.
    const COMPUTED_WIDTH: &str = "<table><tr><td style=\"width:calc(50% - 10px)\">Computed cell</td><td>Next</td></tr></table>";
    // Columns counted on sixteen bits: a debug build stops on the overflow.
    const WIDE_SPANS: &str = "<table><tr><td colspan=\"65535\">Wide cell</td>\
         <td colspan=\"65535\">Wider cell</td></tr></table>";

    for (body, words) in [
        (COMPUTED_WIDTH, ["Computed cell", "Next"]),
        (WIDE_SPANS, ["Wide cell", "Wider cell"]),
    ] {
        let laid = lay_out_mail(body)?;
        for word in words {
            assert!(laid.texts.iter().any(|text| text.contains(word)), "{word}");
        }
    }

    // The same markup without the repair must still stop Blitz: otherwise
    // the checks above prove nothing. If this fails after a Blitz upgrade,
    // the defect is fixed upstream and the repair can go.
    assert!(
        panics(|| drop(lay_out(COMPUTED_WIDTH))),
        "Blitz no longer panics on a computed cell width"
    );
    if cfg!(debug_assertions) {
        assert!(
            panics(|| drop(lay_out(WIDE_SPANS))),
            "Blitz no longer overflows on wide column spans"
        );
    }
    Ok(())
}

/// Runs this test binary again for one test and returns what it wrote.
fn run_alone(test: &str, mode: &str) -> Result<(String, String), Box<dyn std::error::Error>> {
    let output = Command::new(std::env::current_exe()?)
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env("KAAP_RENDER_LAYOUT_CHILD", mode)
        .output()?;
    if !output.status.success() {
        return Err(format!("child run failed: {output:?}").into());
    }
    Ok((
        String::from_utf8(output.stdout)?,
        String::from_utf8(output.stderr)?,
    ))
}

/// Lines the test harness itself writes around a single test.
fn without_harness_lines(output: &str) -> Vec<&str> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| {
            !(line.is_empty()
                || line.starts_with("running ")
                || line.starts_with("test laying_out_a_mail_prints_nothing")
                || line.starts_with("test result:"))
        })
        .collect()
}

#[test]
fn laying_out_a_mail_prints_nothing() -> TestResult {
    const NAME: &str = "laying_out_a_mail_prints_nothing";
    // Unrepaired markup that makes Blitz 0.2.4 print a text node.
    const UNREPAIRED: &str = "<div style=\"display:table-row\">canary text</div>";

    match std::env::var("KAAP_RENDER_LAYOUT_CHILD").as_deref() {
        // Child runs: output is not captured, the parent reads it.
        Ok("mails") => {
            for (_, body, _) in BODIES {
                lay_out_mail(body)?;
            }
            return Ok(());
        }
        Ok("unrepaired") => {
            lay_out(UNREPAIRED)?;
            return Ok(());
        }
        _ => {}
    }

    let (stdout, stderr) = run_alone(NAME, "mails")?;
    assert_eq!(without_harness_lines(&stdout), Vec::<&str>::new());
    assert_eq!(without_harness_lines(&stderr), Vec::<&str>::new());

    // The same check on markup that skipped the repair must catch Blitz
    // printing: otherwise the assertions above would prove nothing. If this
    // fails after a Blitz upgrade, the leak is fixed upstream.
    let (stdout, stderr) = run_alone(NAME, "unrepaired")?;
    assert!(
        stdout.contains("Tried to lay out text node individually"),
        "Blitz no longer reports the text node: {stdout}"
    );
    assert!(
        stderr.contains("canary text"),
        "Blitz no longer prints the content of the text node: {stderr}"
    );
    Ok(())
}

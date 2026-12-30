//! Mails written to stop the application: nested without end, built to make
//! the HTML parser multiply elements, or simply enormous. Each one must be
//! prepared in a bounded time, on a small stack, and keep its text.
//!
//! The mails are fictitious, with `example.org` addresses. Nothing here opens
//! a window or the network.

use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use kaap_render::limits::{
    GRID_DEPTH_COST, MAX_DEPTH, MAX_ELEMENTS, MAX_HTML_BYTES, MAX_INLINED_BYTES,
    MAX_PLAIN_TEXT_BYTES, MAX_TEXT_RUN_BYTES,
};
use kaap_render::{
    EmbeddedMail, HtmlRefusal, prepare_eml, prepare_eml_embedded, sanitize_css_stylesheet,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Stack of the thread a mail is prepared on. The application prepares mails
/// on worker threads of 2 MiB; half of it must be plenty.
const PREPARATION_STACK: usize = 1024 * 1024;

/// Longest preparation accepted for one mail, in a debug build on a slow
/// machine. The slowest mail here takes about two seconds on the machine it
/// was written on, and ten times that on a shared Windows runner.
const PREPARATION_TIME: Duration = Duration::from_secs(60);

/// One preparation is timed at a time: the tests of this file run on several
/// threads, and megabytes of mail prepared side by side slow each other down
/// by what the others happen to be doing.
static TIMING: Mutex<()> = Mutex::new(());

/// Levels of the mails nested far beyond any limit.
const HUGE: usize = 100_000;

fn html_mail(body: &str) -> String {
    format!(
        "From: Sender <sender@example.org>\r\nTo: reader@example.org\r\nSubject: Limits\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{body}\r\n"
    )
}

/// Prepares a mail the way the application does, on a small stack, and
/// returns it with the time the preparation took, waiting for its turn
/// excluded.
fn timed_prepare(raw: String) -> Result<(EmbeddedMail, Duration), Box<dyn std::error::Error>> {
    let _one_at_a_time = TIMING.lock().unwrap_or_else(PoisonError::into_inner);
    let started = Instant::now();
    let mail = std::thread::Builder::new()
        .stack_size(PREPARATION_STACK)
        .spawn(move || prepare_eml_embedded(raw.as_bytes(), false))?
        .join()
        .map_err(|_| "the preparation panicked")??;
    Ok((mail, started.elapsed()))
}

/// Prepares a mail and checks it took a bounded time.
fn prepare(raw: String) -> Result<EmbeddedMail, Box<dyn std::error::Error>> {
    let (mail, elapsed) = timed_prepare(raw)?;
    assert!(elapsed < PREPARATION_TIME, "prepared in {elapsed:?}");
    Ok(mail)
}

/// Deepest nesting of elements in a sanitized fragment, a grid counting for
/// what it costs.
fn depth_of(html: &str) -> usize {
    let (mut open, mut depth, mut deepest) = (Vec::new(), 0_usize, 0_usize);
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        let tag = &rest[start..];
        let end = tag.find('>').map_or(tag.len(), |end| end + 1);
        let inner = &tag[1..end - 1];
        rest = &tag[end..];
        if inner.starts_with('/') {
            depth -= open.pop().unwrap_or(0);
        } else if !["br", "hr", "img", "col"].contains(&inner.split(' ').next().unwrap_or("")) {
            let cost = if inner.contains("display:grid") {
                GRID_DEPTH_COST
            } else {
                1
            };
            open.push(cost);
            depth += cost;
            deepest = deepest.max(depth);
        }
    }
    deepest
}

fn nested(open: &str, close: &str, levels: usize) -> String {
    format!("{}Deep words{}", open.repeat(levels), close.repeat(levels))
}

#[test]
fn mails_nested_without_end_are_shown_as_plain_text() -> TestResult {
    let bodies = [
        ("closed blocks", nested("<div>", "</div>", HUGE)),
        ("blocks never closed", nested("<div>", "", HUGE)),
        ("tables", nested("<table><tr><td>", "", HUGE / 3)),
        (
            "closed tables",
            nested(
                "<table><tbody><tr><td>",
                "</td></tr></tbody></table>",
                HUGE / 4,
            ),
        ),
        ("lists", nested("<ul><li>", "", HUGE / 2)),
        ("bold", nested("<b>", "</b>", HUGE)),
        ("bold never closed", nested("<b>", "", HUGE)),
        ("quotes", nested("<blockquote>", "", HUGE)),
        (
            "mixed",
            nested("<div><p><span><font><table><tr><td><ul><li>", "", HUGE / 9),
        ),
        (
            "grids",
            nested("<div style=\"display:grid\">", "</div>", HUGE / 2),
        ),
    ];
    for (name, body) in bodies {
        let mail = prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooComplex), "{name}");
        assert!(mail.html.is_empty(), "{name}");
        assert!(mail.plain_text.contains("Deep words"), "{name}");
    }
    Ok(())
}

#[test]
fn levels_beyond_the_limit_are_flattened_and_no_text_is_lost() -> TestResult {
    // Words at several depths, the deepest far below the limit.
    let layered = |open: &str, close: &str, levels: usize| {
        let mut body = String::new();
        for level in 0..levels {
            body.push_str(open);
            if level % 50 == 0 {
                let _ = write!(body, "word{level} ");
            }
        }
        body.push_str("deepest");
        body.push_str(&close.repeat(levels));
        body.push_str("after");
        body
    };
    let bodies = [
        ("blocks", layered("<div>", "</div>", 900), 900),
        ("blocks never closed", layered("<div>", "", 900), 900),
        (
            "tables",
            layered("<table><tbody><tr><td>", "</td></tr></tbody></table>", 200),
            200,
        ),
        ("lists", layered("<ul><li>", "</li></ul>", 400), 400),
        ("bold", layered("<b>", "</b>", 900), 900),
        (
            "spans in blocks",
            layered("<div><span>", "</span></div>", 450),
            450,
        ),
        (
            "grids",
            layered("<div style=\"display:grid\">", "</div>", 200),
            200,
        ),
    ];
    for (name, body, levels) in bodies {
        let mail = prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, None, "{name}");
        let depth = depth_of(&mail.html);
        assert!(depth <= MAX_DEPTH, "{name}: {depth} levels left");
        assert!(
            depth > MAX_DEPTH - GRID_DEPTH_COST,
            "{name}: only {depth} levels left"
        );
        for level in (0..levels).step_by(50) {
            let word = format!("word{level} ");
            assert!(mail.html.contains(&word), "{name}: {word} is lost");
        }
        assert!(mail.html.contains("deepest"), "{name}");
        assert!(mail.html.contains("after"), "{name}");
    }
    Ok(())
}

/// A newsletter as mail services write them: tables in tables, each level
/// with its own cell of text, in the form the sanitizer writes.
fn newsletter(levels: usize) -> String {
    let mut body = String::new();
    for level in 0..levels {
        let _ = write!(
            body,
            "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\"><tbody>\
             <tr><td style=\"padding:2px\">Row {level}</td></tr><tr><td align=\"center\">"
        );
    }
    body.push_str(
        "<p style=\"color:#333333\">Hello <b>Morgan</b>, <a href=\"https://example.org/offer\" \
         rel=\"noopener noreferrer\">see the offer</a></p>",
    );
    body.push_str(&"</td></tr></tbody></table>".repeat(levels));
    body
}

#[test]
fn ordinary_newsletters_with_deep_tables_only_gain_a_block_around_each_table() -> TestResult {
    for levels in [30, 40, 50] {
        let body = newsletter(levels);
        let mail = prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, None);
        // Nothing is flattened, wrapped in a cell or dropped. The only
        // changes are the two Blitz needs: a block around a table sized in
        // percent when it sits in a cell, and `cellpadding` written on the
        // cells.
        assert_eq!(mail.html.matches("<div><table").count(), levels - 1);
        let plain = mail
            .html
            .trim_end()
            .replace("<div><table", "<table")
            .replace("</table></div>", "</table>")
            .replace("padding:0px;padding:2px", "padding:2px")
            .replace(" style=\"padding:0px\"", "");
        assert_eq!(plain, body, "{levels} levels of tables");
        assert!(depth_of(&mail.html) > 5 * levels - 5);
    }
    // The deepest mail that fits is left alone.
    let body = nested("<div>", "</div>", MAX_DEPTH);
    assert_eq!(prepare(html_mail(&body))?.html.trim_end(), body);
    // So is a mail of nothing but tables, as deep as the limit allows, with
    // a block around each: it is still displayed formatted.
    let tables = nested(
        "<table width=\"100%\"><tbody><tr><td>",
        "</td></tr></tbody></table>",
        MAX_DEPTH / 4,
    );
    let mail = prepare(html_mail(&tables))?;
    assert_eq!(mail.html_refusal, None);
    assert_eq!(mail.html.matches("<div>").count(), MAX_DEPTH / 4 - 1);
    Ok(())
}

#[test]
fn formatting_tags_left_open_cannot_multiply_elements() -> TestResult {
    // The HTML parser reopens every unclosed <b> in every block that
    // follows: 27 kB of this make a million elements.
    let bomb = |tags: usize, blocks: usize| {
        let opened: Vec<String> = (0..tags)
            .map(|index| format!("<b title=\"{index}\">"))
            .collect();
        format!(
            "<div>{}</div>{}",
            opened.concat(),
            "<div>Kept text </div>".repeat(blocks)
        )
    };
    for body in [
        bomb(1_000, 1_000),
        bomb(5_000, 5_000),
        format!(
            "<p>{}{}",
            "<i>".repeat(3_000),
            "<p>Kept text ".repeat(3_000)
        ),
    ] {
        let mail = prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooComplex));
        assert!(mail.plain_text.contains("Kept text"));
    }
    // A small one is displayed, with the elements the parser added.
    let mail = prepare(html_mail(&bomb(20, 20)))?;
    assert_eq!(mail.html_refusal, None);
    assert!(mail.html.matches("<b>").count() > 20 * 20);
    assert!(mail.html.matches("<b>").count() < MAX_ELEMENTS);
    Ok(())
}

#[test]
fn oversized_and_overcrowded_mails_are_shown_as_plain_text() -> TestResult {
    let paragraph = "<p>Some <b>words</b> in a paragraph</p>\r\n";

    // Larger than the size limit.
    let large = paragraph.repeat(MAX_HTML_BYTES / paragraph.len() + 1);
    let mail = prepare(html_mail(&large))?;
    assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooLarge));
    assert!(mail.html.is_empty() && mail.links.is_empty());
    assert!(mail.plain_text.starts_with("Some words in a paragraph"));

    // Under the size limit, with too many elements.
    let crowded = paragraph.repeat(MAX_ELEMENTS / 2 + 1);
    assert!(crowded.len() < MAX_HTML_BYTES);
    let mail = prepare(html_mail(&crowded))?;
    assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooComplex));
    assert!(mail.plain_text.starts_with("Some words in a paragraph"));

    // Just under the limit of elements: displayed.
    let full = paragraph.repeat(MAX_ELEMENTS / 2 - 1);
    let mail = prepare(html_mail(&full))?;
    assert_eq!(mail.html_refusal, None);
    assert_eq!(mail.html.matches("<p>").count(), MAX_ELEMENTS / 2 - 1);

    // One paragraph Blitz would take seconds to lay out, whatever inline
    // elements cut it.
    for long in [
        format!("<p>{}</p>", "word ".repeat(MAX_TEXT_RUN_BYTES / 5 + 1)),
        format!(
            "<div>{}</div>",
            "w<b>or</b>d<br>".repeat(MAX_TEXT_RUN_BYTES / 4 + 1)
        ),
        format!(
            "<span>{}</span>",
            "word <div style=\"display:inline\">word</div> <span><p>x</p></span>"
                .repeat(MAX_TEXT_RUN_BYTES / 10 + 1)
        ),
    ] {
        let mail = prepare(html_mail(&long))?;
        assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooComplex));
    }
    // The same amount of text in separate paragraphs is displayed.
    let split = "<p>word word word word</p>".repeat(MAX_TEXT_RUN_BYTES / 10);
    assert_eq!(prepare(html_mail(&split))?.html_refusal, None);
    Ok(())
}

#[test]
fn a_very_long_plain_text_is_cut_with_a_flag() -> TestResult {
    let line = "A line of plain text, forty chars long.\r\n";
    let raw = format!(
        "From: Sender <sender@example.org>\r\nSubject: Long\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{}",
        line.repeat(5 * 1024 * 1024 / line.len())
    );
    let mail = prepare(raw)?;
    assert!(mail.plain_text_truncated);
    assert!(mail.plain_text.len() <= MAX_PLAIN_TEXT_BYTES);
    assert!(mail.plain_text.len() > MAX_PLAIN_TEXT_BYTES * 9 / 10);
    assert_eq!(mail.html_refusal, None);

    // A cut never falls inside a character.
    let raw = format!(
        "From: Sender <sender@example.org>\r\nSubject: Long\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{}",
        "é漢🙂".repeat(MAX_PLAIN_TEXT_BYTES / 4)
    );
    let mail = prepare(raw)?;
    assert!(mail.plain_text_truncated && mail.plain_text.ends_with(['é', '漢', '🙂']));

    let short = prepare(html_mail("<p>short</p>"))?;
    assert!(!short.plain_text_truncated);
    Ok(())
}

#[test]
fn styles_nested_without_end_are_dropped_and_the_text_is_kept() -> TestResult {
    let wrap = |open: &str, close: &str| {
        format!(
            "<p style=\"color:red;width:{}1px{}\">Styled words</p>",
            open.repeat(HUGE),
            close.repeat(HUGE)
        )
    };
    let bodies = [
        wrap("calc(", ")"),
        wrap("(", ")"),
        wrap("a(", ")"),
        wrap("[", "]"),
        wrap("{", "}"),
        wrap("(", ""),
        wrap("a([", "])"),
        // A closing character of the wrong kind closes nothing.
        wrap("(]", ""),
        wrap("a(')'", ""),
    ];
    for body in bodies {
        let mail = prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, None);
        assert_eq!(
            mail.html.trim_end(),
            "<p>Styled words</p>",
            "{}",
            &body[..60]
        );
    }
    // An address without quotes is one token, however many parentheses it
    // holds: nothing is nested, and the sanitizer drops the broken width.
    let mail = prepare(html_mail(&wrap("url(", ")")))?;
    assert_eq!(
        mail.html.trim_end(),
        "<p style=\"color:red\">Styled words</p>"
    );
    // A reasonable nesting is kept.
    let mail = prepare(html_mail(
        "<p style=\"width:calc((100% - (2 * 10px)) / 2)\">Styled words</p>",
    ))?;
    assert!(mail.html.contains("calc("), "{}", mail.html);

    // Style sheets: braces, parentheses and functions nested without end.
    let sheets = [
        "a{".repeat(HUGE),
        format!("@supports {} {{}}", "(".repeat(HUGE)),
        format!("p{{width:{}", "calc(".repeat(HUGE)),
        format!("@media {}", "a(b[c{".repeat(HUGE / 3)),
    ];
    for sheet in sheets {
        let css = sheet.clone();
        let filtered = std::thread::Builder::new()
            .stack_size(PREPARATION_STACK)
            .spawn(move || sanitize_css_stylesheet(&css, false))?
            .join()
            .map_err(|_| "the style sheet filter panicked")?;
        assert!(filtered.len() < 200, "{} bytes left", filtered.len());

        let raw = html_mail(&format!("<style>{sheet}</style><p>Sheet words</p>"));
        let embedded = prepare(raw.clone())?;
        assert_eq!(embedded.html.trim_end(), "<p>Sheet words</p>");
        let document = std::thread::Builder::new()
            .stack_size(PREPARATION_STACK)
            .spawn(move || prepare_eml(raw.as_bytes(), false))?
            .join()
            .map_err(|_| "the preparation panicked")??;
        assert!(document.html.contains("Sheet words"));
    }
    Ok(())
}

#[test]
fn nested_mime_parts_are_read_on_a_small_stack() -> TestResult {
    let head = "From: Sender <sender@example.org>\r\nSubject: Nested\r\nMIME-Version: 1.0\r\n";

    // Multiparts in multiparts.
    let levels = 10_000;
    let mut raw = String::from(head);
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
    let mail = prepare(raw)?;
    assert_eq!(mail.plain_text.trim(), "Text of level 0");

    // Messages in messages.
    let levels = 2_000;
    let mut raw = String::new();
    for level in 0..levels {
        let _ = write!(
            raw,
            "From: sender@example.org\r\nSubject: Level {level}\r\nMIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"m{level}\"\r\n\r\n--m{level}\r\n\
             Content-Type: text/html\r\n\r\n<p>Body of level {level}</p>\r\n--m{level}\r\n\
             Content-Type: message/rfc822\r\n\r\n"
        );
    }
    raw.push_str("From: sender@example.org\r\nSubject: Last\r\n\r\nInnermost\r\n");
    for level in (0..levels).rev() {
        let _ = write!(raw, "--m{level}--\r\n");
    }
    let mail = prepare(raw)?;
    assert_eq!(mail.html_refusal, None);
    assert!(mail.html.contains("Body of level 0"), "{}", mail.html);

    // An HTML alternative nested as deep as real mail goes.
    let mut raw = String::from(head);
    let levels = 20;
    for level in 0..levels {
        let _ = write!(
            raw,
            "Content-Type: multipart/related; boundary=\"r{level}\"\r\n\r\n--r{level}\r\n"
        );
    }
    raw.push_str("Content-Type: text/html\r\n\r\n<p>Deep alternative</p>\r\n");
    for level in (0..levels).rev() {
        let _ = write!(raw, "--r{level}--\r\n");
    }
    let mail = prepare(raw)?;
    assert!(mail.html.contains("Deep alternative"), "{}", mail.html);
    Ok(())
}

#[test]
fn an_image_referenced_a_thousand_times_is_not_written_a_thousand_times() -> TestResult {
    // A 300 kB attached image, referenced 2 000 times: 800 MB once resolved.
    let image: String = "QUJD".repeat(100_000);
    let mut raw = String::from(
        "From: Sender <sender@example.org>\r\nSubject: Images\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"rel\"\r\n\r\n--rel\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n<p>Image words</p>",
    );
    raw.push_str(&"<img src=\"cid:logo@example.org\">".repeat(2_000));
    write!(
        raw,
        "\r\n--rel\r\nContent-Type: image/png\r\nContent-ID: <logo@example.org>\r\n\
         Content-Transfer-Encoding: base64\r\n\r\n{image}\r\n--rel--\r\n"
    )?;
    let mail = prepare(raw)?;
    assert_eq!(mail.html_refusal, None);
    assert!(mail.html.contains("Image words"));
    assert!(
        mail.html.len() <= MAX_INLINED_BYTES + 100_000,
        "{} bytes",
        mail.html.len()
    );
    // The image is drawn as often as the budget allows, then left out.
    let drawn = mail.html.matches("<img src=\"data:image/png").count();
    assert!((1..2_000).contains(&drawn), "{drawn} images drawn");
    Ok(())
}

#[test]
fn the_preparation_time_grows_with_the_size_of_the_mail() {
    let block = "<table><tbody><tr><td>Cell <b>one</b></td><td><a href=\"https://example.org/\">link</a>\
                 </td></tr></tbody></table>\r\n<p style=\"color:red\">Some words</p>\r\n";
    let best_of = |blocks: usize| {
        let raw = html_mail(&block.repeat(blocks));
        (0..5)
            .map(|_| {
                let _one_at_a_time = TIMING.lock().unwrap_or_else(PoisonError::into_inner);
                let started = Instant::now();
                let mail = prepare_eml_embedded(raw.as_bytes(), false);
                assert!(mail.is_ok_and(|mail| mail.html_refusal.is_none()));
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    // 2 000 then 16 000 elements: eight times the size.
    let small = best_of(250);
    let large = best_of(2_000);
    assert!(
        large < small * 8 * 3,
        "{small:?} for one size, {large:?} for eight times as much"
    );
}

/// Time to prepare a mail whose HTML part is `fill` repeated up to `bytes`,
/// on the small stack of a worker thread.
fn time_to_prepare(prefix: &str, fill: &str, suffix: &str, bytes: usize) -> Duration {
    let body = format!("{prefix}{}{suffix}", fill.repeat(bytes / fill.len()));
    match timed_prepare(html_mail(&body)) {
        Ok((_, elapsed)) => elapsed,
        Err(error) => panic!("{fill}: {error}"),
    }
}

/// Checks that four times the bytes take about four times the time, not
/// sixteen: the fixed cost of a preparation is left out of the comparison.
fn assert_proportional(name: &str, prefix: &str, fill: &str, suffix: &str) {
    let large = MAX_HTML_BYTES - 4096;
    let small = large / 4;
    let quick = time_to_prepare(prefix, fill, suffix, small);
    let slow = time_to_prepare(prefix, fill, suffix, large);
    assert!(
        slow < quick * 4 * 3 + Duration::from_millis(500),
        "{name}: {quick:?} for {small} bytes, {slow:?} for {large}"
    );
}

#[test]
fn hidden_elements_opened_without_end_are_read_in_one_pass() {
    // Every element whose opening tag may be dropped, written in the ways
    // that made each occurrence read the rest of the mail again.
    for name in [
        "title", "textarea", "noscript", "template", "iframe", "noembed", "noframes",
    ] {
        let upper = name.to_ascii_uppercase();
        let cases = [
            // Never a `>`: nothing is a tag.
            (String::new(), format!("<{name} "), String::new()),
            (String::new(), format!("<{upper}"), String::new()),
            // A single `>`, at the very end: one tag as long as the mail.
            (
                String::new(),
                format!("<{name} "),
                ">Body words".to_string(),
            ),
            // Opened again and again, never closed.
            (String::new(), format!("<{name}>word "), String::new()),
            (
                String::new(),
                format!("<{upper} lang=\"en\">word "),
                String::new(),
            ),
            // Closed each time.
            (
                String::new(),
                format!("<{name}>word</{name}>"),
                "<p>Body words</p>".to_string(),
            ),
            // Closed once at the start, then opened without end.
            (
                format!("<{name}>a</{upper}>"),
                format!("<{name}>word "),
                String::new(),
            ),
        ];
        for (prefix, fill, suffix) in cases {
            assert_proportional(&fill, &prefix, &fill, &suffix);
        }
    }
    // Comments opened without end, with and without a closed one before.
    assert_proportional("comments", "", "<!-- word ", "");
    assert_proportional("comments after one", "<!-- a -->", "<!--", "");
    assert_proportional("comment ends", "", "-->", "");
    assert_proportional("style opened", "", "<style ", "");
    assert_proportional("styles never closed", "", "<style>a{} ", "");
    assert_proportional("images by cid", "", "<img src=\"cid:none\">", "");
}

#[test]
fn a_tag_crowded_with_attributes_never_reaches_the_parser() -> TestResult {
    // The HTML parser compares each attribute with all those before it:
    // this tag alone took it 38 seconds.
    let attributes: Vec<String> = (0..(MAX_HTML_BYTES - 4096) / 9)
        .map(|index| format!("a{index:07} "))
        .collect();
    for body in [
        format!("<div {}>Crowded words</div>", attributes.concat()),
        format!("<p>Crowded words</p></p {}>", attributes.concat()),
        format!("<xmp><i {}></xmp><p>Crowded words</p>", attributes.concat()),
        format!(
            "<title>\"</title><i {}><p>Crowded words</p>",
            attributes.concat()
        ),
    ] {
        let (mail, elapsed) = timed_prepare(html_mail(&body))?;
        assert_eq!(mail.html_refusal, Some(HtmlRefusal::TooComplex));
        assert!(mail.plain_text.contains("Crowded words"));
        assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    }
    // In a style sheet the same bytes are not a tag: the sheet is dropped
    // before the parser, and the mail is displayed.
    let sheet = format!(
        "<style><i {}></style><p>Sheet words</p>",
        attributes.concat()
    );
    let (mail, elapsed) = timed_prepare(html_mail(&sheet))?;
    assert_eq!(mail.html.trim_end(), "<p>Sheet words</p>");
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    // As many attributes as a tag may have: displayed.
    let allowed: Vec<String> = (0..120)
        .map(|index| format!("data-a{index}=\"1\" "))
        .collect();
    let mail = prepare(html_mail(&format!(
        "<p {}>Plain words</p>",
        allowed.concat()
    )))?;
    assert_eq!(mail.html_refusal, None);
    assert_eq!(mail.html.trim_end(), "<p>Plain words</p>");
    Ok(())
}

#[test]
fn cell_padding_and_table_frames_cost_what_the_mail_weighs() {
    // Many cells in padded tables, and tables sized in percent in padded
    // cells: the two rewrites made for Blitz.
    let rows = |count: usize| {
        format!(
            "<table width=\"100%\" cellpadding=\"4\">{}</table>",
            "<tr><td>a</td><td style=\"padding:0\">b</td></tr>".repeat(count)
        )
    };
    let nested = |count: usize| {
        "<div style=\"padding:4px\"><table width=\"100%\" cellpadding=\"2\"><tr><td>\
         <table style=\"width:50%\"><tr><td>a</td></tr></table></td></tr></table></div>"
            .repeat(count)
    };
    for (name, small, large) in [
        ("cells", rows(750), rows(6_000)),
        ("framed tables", nested(200), nested(1_600)),
    ] {
        let best_of = |body: &str| {
            let raw = html_mail(body);
            (0..5)
                .map(|_| {
                    let _one_at_a_time = TIMING.lock().unwrap_or_else(PoisonError::into_inner);
                    let started = Instant::now();
                    let mail = prepare_eml_embedded(raw.as_bytes(), false);
                    assert!(mail.is_ok_and(|mail| mail.html_refusal.is_none()), "{name}");
                    started.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let (quick, slow) = (best_of(&small), best_of(&large));
        assert!(
            slow < quick * 8 * 3,
            "{name}: {quick:?} for one size, {slow:?} for eight times as much"
        );
    }
}

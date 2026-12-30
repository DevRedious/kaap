//! Finds tags crowded with attributes before an HTML parser reads them.
//!
//! The tokenizer of `html5ever` compares each attribute of a tag with all
//! those before it, to drop duplicates. A single tag holding a hundred
//! thousand attributes costs it billions of comparisons: 38 seconds for
//! 2 MiB. The work is done inside the tokenizer, where nothing can stop it,
//! so such a tag must be found before.
//!
//! Counting the attributes of a tag means knowing where tags are, which
//! depends on what the parser made of everything before: the same bytes are
//! a tag in the body, and plain text inside a `<style>`, a comment or, in
//! `<svg>`, something else again. Following the parser exactly would mean
//! rewriting it. This module follows every reading at once instead: where
//! two readings are possible it keeps both, and reports the most attributes
//! any of them finds. It can be too careful, never too lenient.

/// Elements whose content a parser may read as raw text, up to their
/// closing tag.
const RAW_TEXT_TAGS: [&str; 10] = [
    "iframe",
    "noembed",
    "noframes",
    "noscript",
    "plaintext",
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
];

/// Readings followed at once before the fragment is called too intricate.
/// Well-formed mail needs one to three.
const MAX_READINGS: usize = 256;

/// Where a reading is inside a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InTag {
    Name,
    BeforeAttribute,
    AttributeName,
    AfterAttributeName,
    BeforeValue,
    DoubleQuoted,
    SingleQuoted,
    Unquoted,
    AfterQuoted,
}

/// One way of reading the fragment up to the current byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// Text: a `<` may open a tag.
    Text,
    /// In a tag.
    Tag {
        at: InTag,
        /// A closing tag, which may carry attributes too.
        closing: bool,
        /// Position of the tag name in [`RAW_TEXT_TAGS`], if it is one.
        raw: Option<u8>,
        /// Start of the tag name, while it is being read.
        name_start: usize,
        attributes: usize,
    },
    /// In a comment, up to `-->`.
    Comment,
    /// In a declaration or a broken tag, up to the next `>`.
    Bogus,
    /// In a CDATA section, up to `]]>`.
    Cdata,
    /// In raw text, up to the closing tag of the element.
    RawText(u8),
}

impl Reading {
    /// The same reading but for the number of attributes read so far.
    fn same_place(self, other: Self) -> bool {
        match (self, other) {
            (
                Self::Tag {
                    at,
                    closing,
                    raw,
                    name_start,
                    ..
                },
                Self::Tag {
                    at: other_at,
                    closing: other_closing,
                    raw: other_raw,
                    name_start: other_start,
                    ..
                },
            ) => {
                at == other_at
                    && closing == other_closing
                    && raw == other_raw
                    && (at != InTag::Name || name_start == other_start)
            }
            _ => self == other,
        }
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// Whether `bytes` starts with `</name` followed by what ends a tag name.
fn closes(bytes: &[u8], name: &str) -> bool {
    let name = name.as_bytes();
    bytes.len() > name.len() + 2
        && bytes[1] == b'/'
        && bytes[2..2 + name.len()].eq_ignore_ascii_case(name)
        && (is_space(bytes[2 + name.len()]) || matches!(bytes[2 + name.len()], b'/' | b'>'))
}

fn raw_text_index(name: &[u8]) -> Option<u8> {
    RAW_TEXT_TAGS
        .iter()
        .position(|raw| raw.as_bytes().eq_ignore_ascii_case(name))
        .and_then(|index| u8::try_from(index).ok())
}

/// Adds a reading, unless the same one is already followed: then the one
/// with the most attributes stands for both.
fn follow(readings: &mut Vec<Reading>, reading: Reading) {
    for known in readings.iter_mut() {
        if known.same_place(reading) {
            if let (
                Reading::Tag { attributes, .. },
                Reading::Tag {
                    attributes: more, ..
                },
            ) = (known, reading)
            {
                *attributes = (*attributes).max(more);
            }
            return;
        }
    }
    readings.push(reading);
}

/// Whether any tag of `html`, under any reading of it, holds more than
/// `limit` attributes. Also true for a fragment so intricate that more than
/// [`MAX_READINGS`] readings would have to be followed.
///
/// One pass over the bytes, each seen by every reading still alive.
pub(crate) fn has_crowded_tag(html: &str, limit: usize) -> bool {
    let bytes = html.as_bytes();
    let mut readings = vec![Reading::Text];
    let mut next: Vec<Reading> = Vec::new();
    for (index, byte) in bytes.iter().copied().enumerate() {
        next.clear();
        for reading in &readings {
            match *reading {
                Reading::Text => {
                    follow(&mut next, text_step(bytes, index));
                    // `<![CDATA[` is a section in `<svg>` and a comment
                    // elsewhere: both are followed.
                    if bytes[index..].starts_with(b"<![CDATA[") {
                        follow(&mut next, Reading::Cdata);
                    }
                }
                Reading::Comment => {
                    let before = &bytes[..index];
                    let ends =
                        byte == b'>' && (before.ends_with(b"--") || before.ends_with(b"--!"));
                    follow(
                        &mut next,
                        if ends {
                            Reading::Text
                        } else {
                            Reading::Comment
                        },
                    );
                }
                Reading::Bogus => follow(
                    &mut next,
                    if byte == b'>' {
                        Reading::Text
                    } else {
                        Reading::Bogus
                    },
                ),
                Reading::Cdata => {
                    let ends = byte == b'>' && bytes[..index].ends_with(b"]]");
                    follow(&mut next, if ends { Reading::Text } else { Reading::Cdata });
                }
                Reading::RawText(raw) => {
                    let name = RAW_TEXT_TAGS[usize::from(raw)];
                    if byte == b'<' && closes(&bytes[index..], name) {
                        follow(
                            &mut next,
                            Reading::Tag {
                                at: InTag::Name,
                                closing: true,
                                raw: None,
                                name_start: index + 2,
                                attributes: 0,
                            },
                        );
                        // A script may hold its own closing tag in a comment
                        // and go on; plain text never ends.
                        if matches!(name, "script" | "plaintext") {
                            follow(&mut next, Reading::RawText(raw));
                        }
                    } else {
                        follow(&mut next, Reading::RawText(raw));
                    }
                }
                Reading::Tag {
                    at,
                    closing,
                    raw,
                    name_start,
                    attributes,
                } => {
                    if attributes > limit {
                        return true;
                    }
                    tag_step(
                        bytes, index, at, closing, raw, name_start, attributes, &mut next,
                    );
                }
            }
        }
        if next.len() > MAX_READINGS {
            return true;
        }
        std::mem::swap(&mut readings, &mut next);
    }
    readings
        .iter()
        .any(|reading| matches!(reading, Reading::Tag { attributes, .. } if *attributes > limit))
}

/// What a reading in text becomes at the byte `index`.
fn text_step(bytes: &[u8], index: usize) -> Reading {
    if bytes[index] != b'<' {
        return Reading::Text;
    }
    let rest = &bytes[index + 1..];
    let tag = |closing: bool, name_start: usize| Reading::Tag {
        at: InTag::Name,
        closing,
        raw: None,
        name_start,
        attributes: 0,
    };
    match rest.first() {
        Some(first) if first.is_ascii_alphabetic() => tag(false, index + 1),
        Some(b'/') => match rest.get(1) {
            Some(second) if second.is_ascii_alphabetic() => tag(true, index + 2),
            // `</>` is nothing at all; anything else is a comment up to `>`.
            Some(b'>') | None => Reading::Text,
            Some(_) => Reading::Bogus,
        },
        Some(b'!') if rest.starts_with(b"!--") => Reading::Comment,
        Some(b'!' | b'?') => Reading::Bogus,
        _ => Reading::Text,
    }
}

/// Follows a reading inside a tag over the byte `index`.
#[expect(
    clippy::too_many_arguments,
    reason = "the fields of one reading, taken apart by the caller"
)]
fn tag_step(
    bytes: &[u8],
    index: usize,
    at: InTag,
    closing: bool,
    raw: Option<u8>,
    name_start: usize,
    attributes: usize,
    next: &mut Vec<Reading>,
) {
    let byte = bytes[index];
    // The `/` of a closing tag, before its name.
    if index < name_start {
        follow(
            next,
            Reading::Tag {
                at,
                closing,
                raw,
                name_start,
                attributes,
            },
        );
        return;
    }
    // The name is known once it ends.
    let raw = if at == InTag::Name && (is_space(byte) || matches!(byte, b'/' | b'>')) {
        raw_text_index(&bytes[name_start..index]).filter(|_| !closing)
    } else {
        raw
    };
    let mut stay = |at: InTag, attributes: usize| {
        follow(
            next,
            Reading::Tag {
                at,
                closing,
                raw,
                name_start,
                attributes,
            },
        );
    };
    let ends_tag = byte == b'>' && !matches!(at, InTag::DoubleQuoted | InTag::SingleQuoted);
    if ends_tag {
        follow(next, Reading::Text);
        // After a tag such as `<style>` or `<title>` the parser reads raw
        // text, or does not: in `<svg>` it reads tags as usual.
        if let Some(raw) = raw {
            follow(next, Reading::RawText(raw));
        }
        return;
    }
    match at {
        InTag::Name => match byte {
            _ if is_space(byte) => stay(InTag::BeforeAttribute, attributes),
            b'/' => stay(InTag::BeforeAttribute, attributes),
            _ => stay(InTag::Name, attributes),
        },
        InTag::BeforeAttribute | InTag::AfterQuoted => match byte {
            _ if is_space(byte) => stay(InTag::BeforeAttribute, attributes),
            b'/' => stay(InTag::BeforeAttribute, attributes),
            _ => stay(InTag::AttributeName, attributes + 1),
        },
        InTag::AttributeName => match byte {
            _ if is_space(byte) => stay(InTag::AfterAttributeName, attributes),
            b'/' => stay(InTag::BeforeAttribute, attributes),
            b'=' => stay(InTag::BeforeValue, attributes),
            _ => stay(InTag::AttributeName, attributes),
        },
        InTag::AfterAttributeName => match byte {
            _ if is_space(byte) => stay(InTag::AfterAttributeName, attributes),
            b'/' => stay(InTag::BeforeAttribute, attributes),
            b'=' => stay(InTag::BeforeValue, attributes),
            _ => stay(InTag::AttributeName, attributes + 1),
        },
        InTag::BeforeValue => match byte {
            _ if is_space(byte) => stay(InTag::BeforeValue, attributes),
            b'"' => stay(InTag::DoubleQuoted, attributes),
            b'\'' => stay(InTag::SingleQuoted, attributes),
            _ => stay(InTag::Unquoted, attributes),
        },
        InTag::DoubleQuoted => stay(
            if byte == b'"' {
                InTag::AfterQuoted
            } else {
                InTag::DoubleQuoted
            },
            attributes,
        ),
        InTag::SingleQuoted => stay(
            if byte == b'\'' {
                InTag::AfterQuoted
            } else {
                InTag::SingleQuoted
            },
            attributes,
        ),
        InTag::Unquoted => stay(
            if is_space(byte) {
                InTag::BeforeAttribute
            } else {
                InTag::Unquoted
            },
            attributes,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: usize = 8;

    fn attributes(count: usize) -> String {
        let names: Vec<String> = (0..count).map(|index| format!(" a{index}")).collect();
        names.concat()
    }

    #[test]
    fn ordinary_tags_are_not_crowded() {
        for html in [
            "",
            "plain text < not a tag > & more",
            "<p>one</p><img src=\"a b c d e f g h i j k l\" alt='m n o p q r s t u v'>",
            "<a href=x title = \"a > b\" data-a data-b=c d e f g>text</a>",
            "<table width=\"100%\" cellpadding=0 cellspacing=0 border=0 role=presentation align=center><tr><td>x",
            "<!-- <div a b c d e f g h i j k l m n> --><p>x</p>",
            "<!doctype html><?xml version=\"1.0\"?><![CDATA[ a b c d e f g h i j k ]]>",
        ] {
            assert!(!has_crowded_tag(html, LIMIT), "{html}");
        }
        assert!(!has_crowded_tag(
            &format!("<div{}>", attributes(LIMIT)),
            LIMIT
        ));
    }

    #[test]
    fn a_crowded_tag_is_found_wherever_a_parser_may_read_one() {
        let crowd = attributes(LIMIT + 1);
        let cases = [
            format!("<div{crowd}>x"),
            format!("<DIV{crowd}"),
            format!("</p{crowd}>"),
            format!("<p>text</p><img\n\ta=1 b='2' c=\"3\"{crowd}/>"),
            format!("<a x=\">\" y='>'{crowd}>"),
            format!("<a<b{crowd}>"),
            // After a comment, however it ends.
            format!("<!-- c --><i{crowd}>"),
            format!("<!--><i{crowd}>"),
            format!("<!-- c --!><i{crowd}>"),
            format!("<!x \"><i{crowd}>"),
            // In raw text, which is not always raw: in `<svg>`, `<style>` and
            // `<title>` hold tags like any element.
            format!("<style><i{crowd}></style>"),
            format!("<svg><title><i{crowd}>"),
            // After raw text, whatever a quote in it seemed to open.
            format!("<style><a b=\"</style><i{crowd}>"),
            format!("<title>\"</title ><i{crowd}>"),
            format!("<script><!-- <script></script> --></script><i{crowd}>"),
            format!("<textarea><b c='</textarea><i{crowd}>"),
            // On the closing tag of raw text.
            format!("<xmp>x</xmp{crowd}>"),
            // In a CDATA section, which is a comment outside `<svg>`.
            format!("<![CDATA[ > <i{crowd}> ]]>"),
            format!("<![CDATA[ x ]]><i{crowd}>"),
        ];
        for html in cases {
            assert!(has_crowded_tag(&html, LIMIT), "{html}");
        }
    }

    #[test]
    fn quoted_values_do_not_count_as_attributes() {
        let words = "word ".repeat(100);
        assert!(!has_crowded_tag(
            &format!("<img alt=\"{words}\" title='{words}'>"),
            LIMIT
        ));
        // The same words outside quotes are attributes.
        assert!(has_crowded_tag(&format!("<img alt={words}>"), LIMIT));
    }

    #[test]
    fn the_scan_is_one_pass_whatever_the_bytes() {
        let size = 2 * 1024 * 1024;
        let fill = |unit: &str| unit.repeat(size / unit.len());
        let floods = [
            fill("<"),
            fill("<a "),
            fill("<a b=\""),
            fill("<!--"),
            fill("<style>"),
            fill("<title><script><style><xmp><textarea>"),
            fill("</title <style a='"),
            fill("<![CDATA["),
            fill("<a b='\"' c=\"'\">"),
            fill("-->"),
        ];
        for flood in floods {
            let started = std::time::Instant::now();
            let _ = has_crowded_tag(&flood, 128);
            let elapsed = started.elapsed();
            assert!(
                elapsed < std::time::Duration::from_secs(20),
                "{elapsed:?} for {}",
                &flood[..40]
            );
        }
    }
}

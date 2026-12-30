//! Safe HTML email preparation and Blitz rendering pipeline for KAAP.
//!
//! Role:
//! Implements the email rendering pipeline:
//! `mail-parser` -> `cid:` to `data:` resolution -> limits ([`limits`]) -> DOM
//! and `cssparser` sanitization -> Blitz normalization -> embedded fallback font registration
//! (`Arimo`, `Tinos`, `Cousine` in `Apache-2.0`) -> `HtmlDocument::from_html`.
//! Blocks all remote network requests by default via [`LocalOnlyNetProvider`].
//!
//! Allowed dependencies:
//! `kaap-domain`, `mail-parser`, `ammonia`, `html5ever`, `cssparser`, `base64`, `data-url`,
//! `blitz-dom`, `blitz-html`, `blitz-traits`, `parley`, `thiserror`, `tracing`.
//!
//! Forbidden imports:
//! Must never import any application UI crate (`kaap-ui`, `dioxus`,
//! `dioxus-native`, `blitz-shell`), storage (`kaap-store`, `rusqlite`),
//! or secret store (`kaap-secrets`, `keyring`).

pub mod limits;
mod shape;
mod structure;
mod tags;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ammonia::Builder as AmmoniaBuilder;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use blitz_dom::DocumentConfig;
use blitz_dom::net::Resource;
use blitz_html::HtmlDocument;
use blitz_traits::net::{
    Bytes, NetCallback, NetHandler, NetProvider, Request, SharedCallback, Url,
};
use cssparser::{Parser, ParserInput, Token};
use kaap_domain::MessageId;
use mail_parser::{Message, MessageParser, MessagePart, PartKind};
use parley::FontContext;
use thiserror::Error;
use tracing::debug;

/// Embedded Apache-2.0 metric-compatible fallback fonts (`Arimo`, `Tinos`, `Cousine`).
const ARIMO_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Arimo[wght].ttf");
const ARIMO_ITALIC_TTF: &[u8] = include_bytes!("../../../assets/fonts/Arimo-Italic[wght].ttf");
const TINOS_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Tinos-Regular.ttf");
const TINOS_BOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/Tinos-Bold.ttf");
const TINOS_ITALIC_TTF: &[u8] = include_bytes!("../../../assets/fonts/Tinos-Italic.ttf");
const TINOS_BOLD_ITALIC_TTF: &[u8] = include_bytes!("../../../assets/fonts/Tinos-BoldItalic.ttf");
const COUSINE_REGULAR_TTF: &[u8] = include_bytes!("../../../assets/fonts/Cousine-Regular.ttf");
const COUSINE_BOLD_TTF: &[u8] = include_bytes!("../../../assets/fonts/Cousine-Bold.ttf");
const COUSINE_ITALIC_TTF: &[u8] = include_bytes!("../../../assets/fonts/Cousine-Italic.ttf");
const COUSINE_BOLD_ITALIC_TTF: &[u8] =
    include_bytes!("../../../assets/fonts/Cousine-BoldItalic.ttf");

/// Errors produced while parsing, sanitizing, or preparing an email for rendering.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Raw MIME payload could not be parsed by `mail-parser`.
    #[error("failed to parse MIME message")]
    InvalidMimeMessage,
}

/// Result of preparing a raw MIME email for safe display in Blitz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMail {
    /// Domain identifier associated with this rendered mail when stored.
    pub message_id: Option<MessageId>,
    /// Normalized, sanitized HTML ready for `HtmlDocument::from_html`.
    pub html: String,
    /// Whether the original message provided a `text/html` body part.
    pub had_html_body: bool,
}

/// [`NetProvider`] that allows only `data:` URIs and blocks every remote request.
pub struct LocalOnlyNetProvider {
    blocked_count: AtomicUsize,
    resource_callback: Option<SharedCallback<Resource>>,
}

impl std::fmt::Debug for LocalOnlyNetProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalOnlyNetProvider")
            .field("blocked_count", &self.blocked_count())
            .finish()
    }
}

impl Default for LocalOnlyNetProvider {
    fn default() -> Self {
        Self::new(None)
    }
}

impl LocalOnlyNetProvider {
    /// Creates a new local-only network provider with an optional Blitz resource callback.
    #[must_use]
    pub fn new(resource_callback: Option<SharedCallback<Resource>>) -> Self {
        Self {
            blocked_count: AtomicUsize::new(0),
            resource_callback,
        }
    }

    /// Returns the number of remote resource requests blocked so far.
    #[must_use]
    pub fn blocked_count(&self) -> usize {
        self.blocked_count.load(Ordering::Relaxed)
    }
}

struct NoopCallback;

impl NetCallback<Resource> for NoopCallback {
    fn call(&self, _doc_id: usize, _result: Result<Resource, Option<String>>) {}
}

impl NetProvider<Resource> for LocalOnlyNetProvider {
    fn fetch(&self, doc_id: usize, request: Request, handler: Box<dyn NetHandler<Resource>>) {
        let callback = self
            .resource_callback
            .clone()
            .unwrap_or_else(|| Arc::new(NoopCallback));

        if request.url.scheme() == "data" {
            if let Ok(data_url) = data_url::DataUrl::process(request.url.as_str())
                && let Ok((bytes, _)) = data_url.decode_to_vec()
            {
                handler.bytes(doc_id, Bytes::from(bytes), callback);
                return;
            }
            callback.call(doc_id, Err(Some("Invalid data URI".to_string())));
        } else {
            self.blocked_count.fetch_add(1, Ordering::Relaxed);
            debug!(
                scheme = request.url.scheme(),
                "blocked remote resource request"
            );
            callback.call(
                doc_id,
                Err(Some(
                    "Remote network requests are blocked by default".to_string(),
                )),
            );
        }
    }
}

/// Registers the embedded Apache-2.0 fallback fonts directly with `parley::FontContext`
/// without relying on system `fontconfig`.
pub fn register_embedded_fonts(font_ctx: &mut FontContext) {
    let font_blobs: [&[u8]; 10] = [
        ARIMO_REGULAR_TTF,
        ARIMO_ITALIC_TTF,
        TINOS_REGULAR_TTF,
        TINOS_BOLD_TTF,
        TINOS_ITALIC_TTF,
        TINOS_BOLD_ITALIC_TTF,
        COUSINE_REGULAR_TTF,
        COUSINE_BOLD_TTF,
        COUSINE_ITALIC_TTF,
        COUSINE_BOLD_ITALIC_TTF,
    ];
    for bytes in font_blobs {
        font_ctx
            .collection
            .register_fonts(bytes.to_vec().into(), None);
    }
}

/// Returns the user-agent stylesheet mapping legacy email font families to
/// embedded metric-compatible fonts (`Arimo`, `Tinos`, `Cousine`).
#[must_use]
pub const fn font_alias_stylesheet() -> &'static str {
    r"
@font-face { font-family: 'Arial'; src: local('Arimo'); }
@font-face { font-family: 'Helvetica'; src: local('Arimo'); }
@font-face { font-family: 'Times New Roman'; src: local('Tinos'); }
@font-face { font-family: 'Times'; src: local('Tinos'); }
@font-face { font-family: 'Georgia'; src: local('Tinos'); }
@font-face { font-family: 'Courier New'; src: local('Cousine'); }
@font-face { font-family: 'Courier'; src: local('Cousine'); }
"
}

/// Runs the full preparation pipeline on a raw RFC 5322 email:
/// `mail-parser` -> `cid:` resolution -> sanitization -> Blitz normalization.
///
/// # Errors
/// Returns [`RenderError::InvalidMimeMessage`] if `raw_eml` cannot be parsed.
pub fn prepare_eml(raw_eml: &[u8], allow_remote: bool) -> Result<PreparedMail, RenderError> {
    let message = MessageParser::default()
        .parse(raw_eml)
        .ok_or(RenderError::InvalidMimeMessage)?;

    let cid_map = build_cid_map(&message);
    let had_html_body = message
        .html_body()
        .any(|part| matches!(part.kind(), PartKind::Html));

    // A message beyond the limits is shown as plain text, like a message
    // without an HTML part.
    let formatted = combined_html(&message)
        .ok()
        .map(|combined| replace_cid_uris(&combined, &cid_map))
        .and_then(|html| sanitize_document(&html, allow_remote));
    let sanitized = formatted.unwrap_or_else(|| {
        let (text, _) = limited_plain_text(&message);
        let escaped = escape_html(&text);
        sanitize_document(
            &format!("<pre style=\"white-space:pre-wrap;font-family:monospace;\">{escaped}</pre>"),
            allow_remote,
        )
        .unwrap_or_else(|| empty_document(""))
    });
    let normalized = normalize_for_blitz(&sanitized);

    Ok(PreparedMail {
        message_id: None,
        html: normalized,
        had_html_body,
    })
}

/// Attachment listed by a prepared message (name and decoded size only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentInfo {
    /// File name declared by the sender, or a neutral fallback.
    pub file_name: String,
    /// Decoded size in bytes.
    pub size_bytes: u64,
}

/// Result of preparing a raw MIME email for display inside an application document.
///
/// Unlike [`PreparedMail`], the HTML is a fragment meant to be inserted in a
/// document that also holds application chrome. It therefore carries no
/// `<style>` block, no `class` and no `id`: an email must not be able to
/// restyle or imitate the interface around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedMail {
    /// Sanitized HTML fragment (inline styles only).
    pub html: String,
    /// Whether the original message provided a `text/html` body part.
    pub had_html_body: bool,
    /// Plain-text version of the body.
    pub plain_text: String,
    /// Number of remote resources (images, CSS URLs) referenced by the body.
    pub remote_resources: usize,
    /// Attachments, except the images the HTML body displays through `cid:`.
    pub attachments: Vec<AttachmentInfo>,
    /// Links of the HTML body, with the text each one shows.
    pub links: Vec<LinkInfo>,
    /// Why the HTML body is withheld, when it is beyond the [`limits`].
    /// `html` is then empty and the plain text is the only version.
    pub html_refusal: Option<HtmlRefusal>,
    /// Whether `plain_text` was cut at [`limits::MAX_PLAIN_TEXT_BYTES`].
    pub plain_text_truncated: bool,
}

/// Why the HTML body of a message is not displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HtmlRefusal {
    /// The HTML part is larger than [`limits::MAX_HTML_BYTES`].
    TooLarge,
    /// The HTML part holds more elements than [`limits::MAX_ELEMENTS`], more
    /// text than Blitz lays out in a reasonable time, or is nested deeper
    /// than what flattening can bring back under [`limits::MAX_DEPTH`].
    TooComplex,
}

/// Link found in a prepared message.
///
/// The document engine reports a clicked link by its address only. Keeping the
/// text next to the address lets the application warn the reader when a link
/// shows one address and leads to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInfo {
    /// Absolute address, normalized the way the document engine reports it.
    pub url: String,
    /// Text shown for the link, with whitespace collapsed. Empty for an image.
    pub text: String,
}

/// Prepares a raw RFC 5322 email as a fragment for an application document.
///
/// With `allow_remote == false` the fragment references no remote resource at
/// all: remote `src` attributes are dropped and remote CSS URLs are removed.
/// Links (`href`) are kept, since following one is an explicit user action.
///
/// # Errors
/// Returns [`RenderError::InvalidMimeMessage`] if `raw_eml` cannot be parsed.
pub fn prepare_eml_embedded(
    raw_eml: &[u8],
    allow_remote: bool,
) -> Result<EmbeddedMail, RenderError> {
    let message = MessageParser::default()
        .parse(raw_eml)
        .ok_or(RenderError::InvalidMimeMessage)?;

    let had_html_body = message
        .html_body()
        .any(|part| matches!(part.kind(), PartKind::Html));
    let (plain_text, plain_text_truncated) = limited_plain_text(&message);

    let cid_map = build_cid_map(&message);
    let prepared = if had_html_body {
        combined_html(&message).and_then(|combined| {
            let resolved = replace_cid_uris(&combined, &cid_map);
            let mut fragment = sanitize_fragment(&resolved, allow_remote)?;
            fragment.html = normalize_for_blitz(&fragment.html);
            Ok(fragment)
        })
    } else {
        Ok(Fragment::default())
    };
    let html_refusal = prepared.as_ref().err().copied();
    let fragment = prepared.unwrap_or_default();

    let attachments = message
        .attachments()
        .filter(|part| !is_displayed_inline_image(part, &cid_map, &fragment.displayed))
        .map(|part| AttachmentInfo {
            file_name: part
                .attachment_name()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or("attachment")
                .to_string(),
            size_bytes: u64::try_from(part.decoded().len()).unwrap_or(u64::MAX),
        })
        .collect();
    let links = extract_links(&fragment.html);

    Ok(EmbeddedMail {
        html: fragment.html,
        had_html_body,
        plain_text,
        remote_resources: fragment.remote,
        attachments,
        links,
        html_refusal,
        plain_text_truncated,
    })
}

/// The HTML parts of a message, one after the other.
fn combined_html(message: &Message<'_>) -> Result<String, HtmlRefusal> {
    let mut combined = String::new();
    for part in message.html_body() {
        if matches!(part.kind(), PartKind::Html)
            && let Some(text) = part.text()
        {
            if combined.len() + text.len() > limits::MAX_HTML_BYTES {
                return Err(HtmlRefusal::TooLarge);
            }
            combined.push_str(&text);
        }
    }
    Ok(combined)
}

/// The plain text of a message, cut at [`limits::MAX_PLAIN_TEXT_BYTES`], and
/// whether it was cut.
fn limited_plain_text(message: &Message<'_>) -> (String, bool) {
    let Some(text) = message.body_text(0) else {
        return (String::new(), false);
    };
    let mut end = text.len().min(limits::MAX_PLAIN_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].replace("\r\n", "\n"), end < text.len())
}

/// Whether `part` is an image that the sanitized HTML body really displays.
///
/// A `Content-ID` alone proves nothing: several mail services put one on
/// ordinary attachments. A part is hidden from the attachment list only when it
/// is an image and its `cid:` address survived sanitization in a place where
/// the document draws it (an `img` source or an inline style).
fn is_displayed_inline_image(
    part: &MessagePart<'_>,
    cid_map: &HashMap<String, String>,
    displayed: &HashSet<String>,
) -> bool {
    let is_image = part
        .content_type()
        .is_some_and(|content_type| content_type.ctype().eq_ignore_ascii_case("image"));
    if !is_image {
        return false;
    }
    let Some(data_uri) = part
        .content_id()
        .and_then(|raw| cid_map.get(clean_cid(raw)))
    else {
        return false;
    };
    displayed.contains(data_uri.as_str())
}

/// Adds to `drawn` the `data:` addresses found in an attribute value: the
/// whole value of an image source, or the addresses of a style.
fn note_data_addresses(value: &str, drawn: &mut HashSet<String>) {
    let mut rest = value;
    while let Some(start) = find_ascii_case_insensitive(rest, "data:") {
        let address = &rest[start..];
        let end = address
            .find(['"', '\'', ')', ' ', '\t', '\r', '\n'])
            .unwrap_or(address.len());
        drawn.insert(address[..end].to_string());
        rest = &address[end..];
    }
}

/// Sanitized fragment with what the caller needs to know about it.
#[derive(Debug, Default)]
struct Fragment {
    html: String,
    /// Number of remote resources referenced, allowed or not.
    remote: usize,
    /// `data:` addresses of the images the document draws.
    displayed: HashSet<String>,
}

/// Sanitizes HTML into a fragment without `<style>` blocks, `class` or `id`,
/// and returns it with the number of remote resources it referenced.
///
/// Remote resources are counted whether or not they are allowed, so the caller
/// can tell the reader that something was blocked.
///
/// The fragment is empty when the input is beyond the [`limits`].
#[must_use]
pub fn sanitize_html_fragment(input: &str, allow_remote: bool) -> (String, usize) {
    let fragment = sanitize_fragment(input, allow_remote).unwrap_or_default();
    (fragment.html, fragment.remote)
}

fn sanitize_fragment(input: &str, allow_remote: bool) -> Result<Fragment, HtmlRefusal> {
    if input.len() > limits::MAX_HTML_BYTES + limits::MAX_INLINED_BYTES {
        return Err(HtmlRefusal::TooLarge);
    }
    let (without_styles, _dropped_styles) = extract_style_blocks(input);
    let without_styles = reveal_unclosed_hidden_content(&without_styles);
    // The parser compares every attribute of a tag with all those before:
    // a tag crowded with attributes never reaches it.
    if tags::has_crowded_tag(&without_styles, limits::MAX_TAG_ATTRIBUTES) {
        return Err(HtmlRefusal::TooComplex);
    }
    // What the parser of the sanitizer would build, before it builds it: a
    // short fragment can make it build millions of elements.
    shape::measure(
        &without_styles,
        limits::MAX_RAW_ELEMENTS,
        limits::MAX_RAW_DEPTH,
    )
    .ok_or(HtmlRefusal::TooComplex)?;

    let remote = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&remote);
    let displayed = Arc::new(Mutex::new(HashSet::new()));
    let drawn = Arc::clone(&displayed);
    let url_schemes: HashSet<&str> = ["http", "https", "mailto", "data"].into_iter().collect();

    let html = AmmoniaBuilder::empty()
        .tags(allowed_html_tags())
        .clean_content_tags(HashSet::from(HIDDEN_CONTENT_TAGS))
        .tag_attributes(allowed_tag_attributes())
        .generic_attributes(HashSet::from(["style", "dir", "lang"]))
        .filter_style_properties(allowed_style_properties())
        .url_schemes(url_schemes)
        .link_rel(Some("noopener noreferrer"))
        .attribute_filter(move |element, attribute, value| {
            let note_drawn = |text: &str| {
                if let Ok(mut values) = drawn.lock() {
                    note_data_addresses(text, &mut values);
                }
            };
            match (element, attribute) {
                ("img", "src") => {
                    if is_data_image_url(value) {
                        note_drawn(value);
                        Some(value.into())
                    } else if is_remote_url(value) {
                        counter.fetch_add(1, Ordering::Relaxed);
                        allow_remote.then(|| value.into())
                    } else {
                        // Unresolved `cid:`, non-image `data:` and the like:
                        // nothing to draw and nothing to fetch.
                        None
                    }
                }
                // A link is followed in the system browser: only a complete
                // web or mail address is of any use there. Anything else is
                // dropped, and the link becomes plain text.
                ("a", "href") => is_followable_link(value).then(|| value.into()),
                // The sanitizer reads nested functions with one call per
                // level: a style nested too deep never reaches it.
                (_, "style") if css_nested_too_deep(value) => None,
                (_, "style") => {
                    let remote_urls = count_remote_css_urls(value);
                    let kept = if remote_urls == 0 {
                        value.to_string()
                    } else {
                        counter.fetch_add(remote_urls, Ordering::Relaxed);
                        sanitize_css_stylesheet(value, allow_remote)
                    };
                    if kept.contains("data:image/") {
                        note_drawn(&kept);
                    }
                    Some(kept.into())
                }
                _ => Some(value.into()),
            }
        })
        .clean(&without_styles)
        .to_string();

    // Blitz does not repair misplaced table parts: do it here, or their
    // text would be hidden and printed on standard output. Levels beyond
    // `MAX_DEPTH` are flattened on the way.
    let repaired = structure::repair(&html);
    if repaired.elements > limits::MAX_ELEMENTS
        || repaired.text_bytes > limits::MAX_HTML_TEXT_BYTES
        || repaired.longest_run > limits::MAX_TEXT_RUN_BYTES
    {
        return Err(HtmlRefusal::TooComplex);
    }
    // Blitz reads the fragment with an HTML parser of its own, which may
    // again build more than what is written. Measure what it will build.
    shape::measure(
        &repaired.html,
        limits::MAX_ELEMENTS + shape::OWN_ELEMENTS,
        limits::MAX_PARSED_DEPTH,
    )
    .ok_or(HtmlRefusal::TooComplex)?;

    let displayed = displayed.lock().map_or_default(|values| values.clone());
    Ok(Fragment {
        html: repaired.html,
        remote: remote.load(Ordering::Relaxed),
        displayed,
    })
}

/// Whether a style nests parentheses, brackets and braces deeper than
/// [`limits::MAX_CSS_NESTING`], read the way a CSS parser reads them.
pub(crate) fn css_nested_too_deep(css: &str) -> bool {
    fn too_deep(parser: &mut Parser<'_, '_>, levels_left: usize) -> bool {
        let mut deeper = false;
        while let Ok(token) = parser.next_including_whitespace_and_comments() {
            if matches!(
                token,
                Token::Function(_)
                    | Token::ParenthesisBlock
                    | Token::SquareBracketBlock
                    | Token::CurlyBracketBlock
            ) {
                if levels_left == 0 {
                    return true;
                }
                // Leaving the block unread is fine: the parser skips the rest
                // of it without a call per level.
                let _ =
                    parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(|inner| {
                        deeper = too_deep(inner, levels_left - 1);
                        Ok(())
                    });
                if deeper {
                    return true;
                }
            }
        }
        false
    }
    let mut input = ParserInput::new(css);
    too_deep(&mut Parser::new(&mut input), limits::MAX_CSS_NESTING)
}

/// Lists the links of a sanitized fragment with the text each one shows.
///
/// The fragment comes out of the sanitizer: tags are lower case and attribute
/// values are double quoted, which is all this reader relies on.
fn extract_links(html: &str) -> Vec<LinkInfo> {
    let mut links = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<a") {
        let tag = &rest[start..];
        let tag_len = structure::tag_length(tag);
        let is_anchor = tag[2..]
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_whitespace() || next == '>');
        if !is_anchor {
            rest = &tag[tag_len..];
            continue;
        }
        let href = attribute_value(&tag[..tag_len], "href");
        let body = &tag[tag_len..];
        let end = body.find("</a>").unwrap_or(body.len());
        if let Some(url) = href.and_then(|href| Url::parse(href.trim()).ok()) {
            links.push(LinkInfo {
                url: url.to_string(),
                text: visible_text(&body[..end]),
            });
        }
        rest = &body[end..];
    }
    links
}

/// Decoded value of the double-quoted attribute `name` in the tag `tag`.
fn attribute_value(tag: &str, name: &str) -> Option<String> {
    let needle = format!(" {name}=\"");
    let mut quoted = false;
    for (index, byte) in tag.bytes().enumerate() {
        if byte == b'"' {
            quoted = !quoted;
        } else if !quoted && tag.as_bytes()[index..].starts_with(needle.as_bytes()) {
            let value = &tag[index + needle.len()..];
            let end = value.find('"')?;
            return Some(unescape_html(&value[..end]));
        }
    }
    None
}

/// Text of an HTML fragment without its tags, with whitespace collapsed.
fn visible_text(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        text.push(' ');
        rest = &rest[start..];
        rest = &rest[structure::tag_length(rest)..];
    }
    text.push_str(rest);
    unescape_html(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn unescape_html(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

fn is_followable_link(href: &str) -> bool {
    Url::parse(href.trim()).is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "mailto"))
}

fn is_data_image_url(url: &str) -> bool {
    url.trim().to_ascii_lowercase().starts_with("data:image/")
}

fn is_remote_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("//")
}

fn count_remote_css_urls(css: &str) -> usize {
    let lower = css.to_ascii_lowercase();
    let mut count = 0;
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find("url(") {
        let after = rest[pos + 4..].trim_start_matches([' ', '"', '\'']);
        if !after.starts_with("data:image/") {
            count += 1;
        }
        rest = &rest[pos + 4..];
    }
    count
}

/// Builds a [`HtmlDocument`] using `HtmlDocument::from_html` (never `from_markup`),
/// configured with embedded fallback fonts and [`LocalOnlyNetProvider`].
#[must_use]
pub fn build_blitz_document(prepared: &PreparedMail) -> (HtmlDocument, Arc<LocalOnlyNetProvider>) {
    let net_provider = Arc::new(LocalOnlyNetProvider::new(None));
    let mut font_ctx = FontContext::default();
    register_embedded_fonts(&mut font_ctx);

    let doc = HtmlDocument::from_html(
        &prepared.html,
        DocumentConfig {
            base_url: Some("about:blank".to_string()),
            ua_stylesheets: Some(vec![font_alias_stylesheet().to_string()]),
            net_provider: Some(Arc::clone(&net_provider) as _),
            font_ctx: Some(font_ctx),
            ..Default::default()
        },
    );

    (doc, net_provider)
}

/// Elements whose text is never part of what a mail shows: the sanitizer
/// removes them with everything they hold. Any other unknown element is
/// removed alone, and its text is kept.
const HIDDEN_CONTENT_TAGS: [&str; 9] = [
    "iframe", "noembed", "noframes", "noscript", "script", "style", "template", "textarea", "title",
];

/// Hidden elements a mail may open and never close. An HTML parser then
/// hides everything up to the end of the mail. Their opening tag is dropped
/// instead, so the body that follows is displayed. `script` and `style` are
/// not in the list: what follows them is code, not text to read.
const REOPENED_TAGS: [&str; 7] = [
    "iframe", "noembed", "noframes", "noscript", "template", "textarea", "title",
];

/// Drops the opening tag of hidden elements that are never closed, and the
/// opening of a comment that is never closed.
///
/// Each search starts where the previous one ended and none is repeated: the
/// time is proportional to the size of the mail, times the handful of names
/// looked for.
fn reveal_unclosed_hidden_content(html: &str) -> std::borrow::Cow<'_, str> {
    let lower = html.to_ascii_lowercase();
    // Without a `>` there is no tag to drop at all.
    let last_tag_end = lower.rfind('>');
    // Byte ranges to drop, found on the lower-case copy: ASCII case changes
    // keep every position.
    let mut dropped: Vec<(usize, usize)> = Vec::new();
    for name in REOPENED_TAGS {
        let closed_until = lower.rfind(&format!("</{name}")).unwrap_or(0);
        let opening = format!("<{name}");
        let mut from = closed_until;
        while last_tag_end.is_some_and(|last| from < last)
            && let Some(found) = lower[from..].find(&opening)
        {
            let start = from + found;
            let after = start + opening.len();
            from = after;
            let is_tag = lower[after..]
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_whitespace() || next == '>' || next == '/');
            if !is_tag {
                continue;
            }
            let Some(end) = lower[after..].find('>') else {
                break;
            };
            dropped.push((start, after + end + 1));
            // What lies before that `>` is inside the tag just dropped: the
            // search never comes back to it.
            from = after + end + 1;
        }
    }
    let commented_until = lower.rfind("-->").unwrap_or(0);
    if let Some(found) = lower[commented_until..].find("<!--") {
        let start = commented_until + found;
        dropped.push((start, start + 4));
    }
    if dropped.is_empty() {
        return html.into();
    }
    dropped.sort_unstable();
    let mut out = String::with_capacity(html.len());
    let mut position = 0;
    for (start, end) in dropped {
        if start >= position {
            out.push_str(&html[position..start]);
            position = end;
        }
    }
    out.push_str(&html[position..]);
    out.into()
}

fn allowed_html_tags() -> HashSet<&'static str> {
    [
        "a",
        "abbr",
        "b",
        "blockquote",
        "br",
        "caption",
        "center",
        "code",
        "col",
        "colgroup",
        "dd",
        "del",
        "div",
        "dl",
        "dt",
        "em",
        "figcaption",
        "figure",
        "font",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "i",
        "img",
        "ins",
        "kbd",
        "li",
        "mark",
        "ol",
        "p",
        "pre",
        "q",
        "s",
        "samp",
        "small",
        "span",
        "strong",
        "sub",
        "sup",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "tr",
        "u",
        "ul",
    ]
    .into_iter()
    .collect()
}

fn allowed_style_properties() -> HashSet<&'static str> {
    [
        "align-items",
        "background",
        "background-color",
        "border",
        "border-bottom",
        "border-collapse",
        "border-color",
        "border-left",
        "border-radius",
        "border-right",
        "border-spacing",
        "border-style",
        "border-top",
        "border-width",
        "box-sizing",
        "color",
        "display",
        "flex-direction",
        // The shorthand is kept whole: Blitz reads it, and it carries the
        // size, the weight and the line height of most mails.
        "font",
        "font-family",
        "font-size",
        "font-style",
        "font-weight",
        "gap",
        "height",
        "justify-content",
        "letter-spacing",
        "line-height",
        "list-style-type",
        "margin",
        "margin-bottom",
        "margin-left",
        "margin-right",
        "margin-top",
        "max-height",
        "max-width",
        "min-height",
        "min-width",
        // With `overflow` and `visibility`, what a mail hides without
        // `display: none`, such as its preview text, stays hidden.
        "opacity",
        "overflow",
        "padding",
        "padding-bottom",
        "padding-left",
        "padding-right",
        "padding-top",
        "text-align",
        "text-decoration",
        "text-transform",
        "vertical-align",
        "visibility",
        "white-space",
        "width",
    ]
    .into_iter()
    .collect()
}

fn allowed_tag_attributes() -> HashMap<&'static str, HashSet<&'static str>> {
    let mut tag_attrs: HashMap<&str, HashSet<&str>> = HashMap::new();
    tag_attrs.insert("a", HashSet::from(["href", "title", "target"]));
    tag_attrs.insert("img", HashSet::from(["src", "alt", "width", "height"]));
    tag_attrs.insert(
        "table",
        HashSet::from([
            "width",
            "height",
            "cellpadding",
            "cellspacing",
            "border",
            "bgcolor",
            "align",
            "role",
        ]),
    );
    tag_attrs.insert(
        "td",
        HashSet::from([
            "width", "height", "colspan", "rowspan", "bgcolor", "align", "valign",
        ]),
    );
    tag_attrs.insert(
        "th",
        HashSet::from([
            "width", "height", "colspan", "rowspan", "bgcolor", "align", "valign", "scope",
        ]),
    );
    tag_attrs.insert("tr", HashSet::from(["bgcolor", "align", "valign"]));
    for tag in ["thead", "tbody", "tfoot"] {
        tag_attrs.insert(tag, HashSet::from(["align", "valign"]));
    }
    for tag in ["div", "p", "h1", "h2", "h3", "h4", "h5", "h6"] {
        tag_attrs.insert(tag, HashSet::from(["align"]));
    }
    tag_attrs
}

/// Sanitizes HTML structure with `ammonia` and filters `<style>` blocks with `cssparser`.
///
/// The document is empty when the input is beyond the [`limits`].
#[must_use]
pub fn sanitize_html_and_css(input: &str, allow_remote: bool) -> String {
    sanitize_document(input, allow_remote).unwrap_or_else(|| empty_document(""))
}

fn empty_document(body: &str) -> String {
    format!("<!DOCTYPE html><html><head><meta charset=\"utf-8\"></head><body>{body}</body></html>")
}

/// Sanitizes a whole document, or returns nothing when it is beyond the
/// [`limits`]. Nothing is flattened here: a document nested deeper than
/// [`limits::MAX_DEPTH`] is refused.
fn sanitize_document(input: &str, allow_remote: bool) -> Option<String> {
    if input.len() > limits::MAX_HTML_BYTES + limits::MAX_INLINED_BYTES {
        return None;
    }
    let (without_styles, extracted_styles) = extract_style_blocks(input);
    let without_styles = reveal_unclosed_hidden_content(&without_styles);
    if tags::has_crowded_tag(&without_styles, limits::MAX_TAG_ATTRIBUTES) {
        return None;
    }
    shape::measure(&without_styles, limits::MAX_RAW_ELEMENTS, limits::MAX_DEPTH)?;
    let filtered_styles: Vec<String> = extracted_styles
        .into_iter()
        .map(|css| sanitize_css_stylesheet(&css, allow_remote))
        .filter(|css| !css.trim().is_empty())
        .collect();

    let url_schemes: HashSet<&str> = ["http", "https", "mailto", "data"].into_iter().collect();

    let cleaned_body = AmmoniaBuilder::empty()
        .tags(allowed_html_tags())
        .clean_content_tags(HashSet::from(HIDDEN_CONTENT_TAGS))
        .tag_attributes(allowed_tag_attributes())
        .generic_attributes(HashSet::from(["class", "id", "style", "dir", "lang"]))
        .filter_style_properties(allowed_style_properties())
        .url_schemes(url_schemes)
        .attribute_filter(|_element, attribute, value| {
            (attribute != "style" || !css_nested_too_deep(value)).then(|| value.into())
        })
        .clean(&without_styles)
        .to_string();
    shape::measure(
        &cleaned_body,
        limits::MAX_ELEMENTS + shape::OWN_ELEMENTS,
        limits::MAX_DEPTH,
    )?;

    Some(if filtered_styles.is_empty() {
        empty_document(&cleaned_body)
    } else {
        let joined = filtered_styles.join("\n");
        format!(
            "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{joined}</style></head><body>{cleaned_body}</body></html>"
        )
    })
}

/// Filters `<style>` CSS content using `cssparser`, removing `@import`,
/// `mix-blend-mode`, and remote `url(...)` references when `allow_remote` is false.
#[must_use]
pub fn sanitize_css_stylesheet(css: &str, allow_remote: bool) -> String {
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    let mut out = String::new();
    filter_css_tokens(&mut parser, allow_remote, limits::MAX_CSS_NESTING, &mut out);
    out
}

/// Copies the tokens it keeps to `out`. `levels_left` is the number of nested
/// blocks still read: a block nested deeper is written empty.
fn filter_css_tokens(
    parser: &mut Parser<'_, '_>,
    allow_remote: bool,
    levels_left: usize,
    out: &mut String,
) {
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        match token {
            Token::AtKeyword(name) if name.eq_ignore_ascii_case("import") => {
                skip_until_semicolon(parser);
            }
            Token::AtKeyword(name) if name.eq_ignore_ascii_case("supports") => {
                skip_at_rule_block_if_mix_blend(parser, allow_remote, levels_left, out);
            }
            Token::Function(fn_name) if fn_name.eq_ignore_ascii_case("url") => {
                filter_url_function(parser, allow_remote, out);
            }
            Token::Ident(ident) if ident.eq_ignore_ascii_case("mix-blend-mode") => {
                skip_until_semicolon_or_brace(parser);
            }
            Token::CurlyBracketBlock => {
                write_nested_block(parser, '{', '}', allow_remote, levels_left, out);
            }
            Token::ParenthesisBlock => {
                write_nested_block(parser, '(', ')', allow_remote, levels_left, out);
            }
            Token::SquareBracketBlock => {
                write_nested_block(parser, '[', ']', allow_remote, levels_left, out);
            }
            Token::Function(fn_name) => {
                out.push_str(fn_name.as_ref());
                write_nested_block(parser, '(', ')', allow_remote, levels_left, out);
            }
            other => write_simple_css_token(other, allow_remote, out),
        }
    }
}

fn write_nested_block(
    parser: &mut Parser<'_, '_>,
    open: char,
    close: char,
    allow_remote: bool,
    levels_left: usize,
    out: &mut String,
) {
    out.push(open);
    let _ = parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(|inner| {
        // Too deep: the parser skips the block without a call per level.
        if levels_left > 0 {
            filter_css_tokens(inner, allow_remote, levels_left - 1, out);
        }
        Ok(())
    });
    out.push(close);
}

fn filter_url_function(parser: &mut Parser<'_, '_>, allow_remote: bool, out: &mut String) {
    let mut kept: Option<String> = None;
    let mut blocked = false;
    let _ = parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(|inner| {
        while let Ok(tok) = inner.next() {
            if let Token::QuotedString(s) | Token::UnquotedUrl(s) = tok {
                if is_allowed_css_url(s.as_ref(), allow_remote) {
                    kept = Some(s.as_ref().to_string());
                } else {
                    blocked = true;
                }
            }
        }
        Ok(())
    });
    // An allowed address is written back whole. A refused or empty one leaves
    // nothing behind: an empty `url()` would resolve to the document itself.
    if let (false, Some(url)) = (blocked, kept) {
        out.push_str("url(\"");
        out.push_str(&url.replace('\\', "\\\\").replace('"', "\\\""));
        out.push_str("\")");
    }
}

fn write_simple_css_token(token: &Token<'_>, allow_remote: bool, out: &mut String) {
    match token {
        Token::UnquotedUrl(url) if !is_allowed_css_url(url.as_ref(), allow_remote) => {}
        Token::Ident(ident) => out.push_str(ident.as_ref()),
        Token::AtKeyword(name) => {
            out.push('@');
            out.push_str(name.as_ref());
        }
        Token::Hash(h) | Token::IDHash(h) => {
            out.push('#');
            out.push_str(h.as_ref());
        }
        Token::QuotedString(s) => {
            out.push('"');
            out.push_str(&s.replace('"', "\\\""));
            out.push('"');
        }
        Token::UnquotedUrl(u) => {
            out.push_str("url(\"");
            out.push_str(u.as_ref());
            out.push_str("\")");
        }
        Token::Number {
            value, int_value, ..
        } => {
            if let Some(iv) = int_value {
                out.push_str(&iv.to_string());
            } else {
                out.push_str(&value.to_string());
            }
        }
        Token::Percentage { unit_value, .. } => {
            out.push_str(&(unit_value * 100.0).to_string());
            out.push('%');
        }
        Token::Dimension {
            value,
            int_value,
            unit,
            ..
        } => {
            if let Some(iv) = int_value {
                out.push_str(&iv.to_string());
            } else {
                out.push_str(&value.to_string());
            }
            out.push_str(unit.as_ref());
        }
        Token::WhiteSpace(ws) => out.push_str(ws),
        Token::Colon => out.push(':'),
        Token::Semicolon => out.push(';'),
        Token::Comma => out.push(','),
        Token::Delim(ch) => out.push(*ch),
        Token::IncludeMatch => out.push_str("~="),
        Token::DashMatch => out.push_str("|="),
        Token::PrefixMatch => out.push_str("^="),
        Token::SuffixMatch => out.push_str("$="),
        Token::SubstringMatch => out.push_str("*="),
        Token::CDO => out.push_str("<!--"),
        Token::CDC => out.push_str("-->"),
        _ => {}
    }
}

fn skip_until_semicolon(parser: &mut Parser<'_, '_>) {
    while let Ok(tok) = parser.next_including_whitespace_and_comments() {
        if matches!(tok, Token::Semicolon) {
            break;
        }
    }
}

fn skip_until_semicolon_or_brace(parser: &mut Parser<'_, '_>) {
    while let Ok(tok) = parser.next_including_whitespace_and_comments() {
        if matches!(tok, Token::Semicolon | Token::CurlyBracketBlock) {
            break;
        }
    }
}

fn skip_at_rule_block_if_mix_blend(
    parser: &mut Parser<'_, '_>,
    allow_remote: bool,
    levels_left: usize,
    out: &mut String,
) {
    let mut header = String::new();
    while let Ok(tok) = parser.next_including_whitespace_and_comments() {
        match tok {
            Token::CurlyBracketBlock => {
                if header.to_ascii_lowercase().contains("mix-blend-mode") {
                    let _ = parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(
                        |_inner| Ok(()),
                    );
                } else {
                    out.push_str("@supports");
                    out.push_str(&header);
                    out.push('{');
                    let _ = parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(
                        |inner| {
                            if levels_left > 0 {
                                filter_css_tokens(inner, allow_remote, levels_left - 1, out);
                            }
                            Ok(())
                        },
                    );
                    out.push('}');
                }
                break;
            }
            Token::ParenthesisBlock => {
                header.push('(');
                let _ =
                    parser.parse_nested_block::<_, (), cssparser::BasicParseError<'_>>(|inner| {
                        if levels_left > 0 {
                            filter_css_tokens(inner, allow_remote, levels_left - 1, &mut header);
                        }
                        Ok(())
                    });
                header.push(')');
            }
            Token::WhiteSpace(ws) => header.push_str(ws),
            Token::Ident(id) => header.push_str(id.as_ref()),
            Token::Colon => header.push(':'),
            Token::Delim(ch) => header.push(*ch),
            _ => {}
        }
    }
}

fn is_allowed_css_url(url: &str, allow_remote: bool) -> bool {
    let trimmed = url.trim().to_ascii_lowercase();
    trimmed.starts_with("data:image/")
        || (allow_remote && (trimmed.starts_with("http://") || trimmed.starts_with("https://")))
}

/// Normalizes Blitz-incompatible email HTML/CSS patterns by priority:
/// 1. Spacer `<td>` elements with `height` + `max-height:1px`.
/// 2. `display: table-cell` CTA buttons with small fixed `height`.
/// 3. Table separator/border rules (`<tr>` borders, 3-column separators).
/// 4. `mix-blend-mode` removal.
#[must_use]
pub fn normalize_for_blitz(html: &str) -> String {
    let step1 = normalize_td_spacers(html);
    let step2 = normalize_table_cell_buttons(&step1);
    let step3 = normalize_table_separators(&step2);
    step3.replace("mix-blend-mode", "data-kaap-ignored-blend")
}

fn normalize_td_spacers(html: &str) -> String {
    if html.contains("<td") && html.contains("max-height:1px") || html.contains("max-height: 1px") {
        html.replace("max-height:1px", "max-height:none")
            .replace("max-height: 1px", "max-height: none")
    } else {
        html.to_string()
    }
}

fn normalize_table_cell_buttons(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    for segment in html.split_inclusive('>') {
        if segment.contains("display:table-cell") || segment.contains("display: table-cell") {
            let fixed = segment
                .replace("height:5px", "min-height:5px")
                .replace("height: 5px", "min-height: 5px");
            out.push_str(&fixed);
        } else {
            out.push_str(segment);
        }
    }
    out
}

fn normalize_table_separators(html: &str) -> String {
    html.replace(
        "border-collapse:collapse",
        "border-collapse:separate;border-spacing:0",
    )
    .replace(
        "border-collapse: collapse",
        "border-collapse: separate; border-spacing: 0",
    )
}

fn extract_style_blocks(html: &str) -> (String, Vec<String>) {
    let mut cleaned = String::with_capacity(html.len());
    let mut styles = Vec::new();
    let mut rest = html;

    while let Some(start) = find_ascii_case_insensitive(rest, "<style") {
        cleaned.push_str(&rest[..start]);
        let after_open = &rest[start..];
        let Some(tag_end) = after_open.find('>') else {
            cleaned.push_str(after_open);
            return (cleaned, styles);
        };
        let content_start = &after_open[tag_end + 1..];
        if let Some(close_idx) = find_ascii_case_insensitive(content_start, "</style>") {
            styles.push(content_start[..close_idx].to_string());
            rest = &content_start[close_idx + 8..];
        } else {
            cleaned.push_str(after_open);
            return (cleaned, styles);
        }
    }

    cleaned.push_str(rest);
    (cleaned, styles)
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn build_cid_map(message: &Message<'_>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in message.parts() {
        let Some(raw_cid) = part.content_id() else {
            continue;
        };
        let cid = clean_cid(raw_cid);
        if cid.is_empty() {
            continue;
        }
        let mime = match part.content_type() {
            Some(ct) => match ct.subtype() {
                Some(sub) => format!("{}/{}", ct.ctype(), sub),
                None => ct.ctype().to_string(),
            },
            None => "application/octet-stream".to_string(),
        };
        let decoded = part.decoded();
        let encoded = BASE64.encode(decoded.as_ref());
        let data_uri = format!("data:{mime};base64,{encoded}");
        map.insert(cid.to_string(), data_uri.clone());
        map.insert(cid.to_ascii_lowercase(), data_uri);
    }
    map
}

fn clean_cid(raw: &str) -> &str {
    raw.trim().trim_start_matches('<').trim_end_matches('>')
}

fn replace_cid_uris(html: &str, cid_map: &HashMap<String, String>) -> String {
    if cid_map.is_empty() {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    // An image is written once per reference: without a budget, a thousand
    // references to one large image make gigabytes.
    let mut inlined = 0_usize;

    while let Some(pos) = find_ascii_case_insensitive(rest, "cid:") {
        out.push_str(&rest[..pos]);
        let after_prefix = &rest[pos + 4..];
        let end = after_prefix
            .find(['"', '\'', ')', ' ', '\t', '\r', '\n', '<', '>'])
            .unwrap_or(after_prefix.len());
        let raw_cid = &after_prefix[..end];
        let clean_cid = raw_cid.trim_start_matches('<').trim_end_matches('>');

        if let Some(data_uri) = cid_map
            .get(clean_cid)
            .or_else(|| cid_map.get(&clean_cid.to_ascii_lowercase()))
            .filter(|data_uri| inlined + data_uri.len() <= limits::MAX_INLINED_BYTES)
        {
            inlined += data_uri.len();
            out.push_str(data_uri);
        } else {
            out.push_str("cid:");
            out.push_str(raw_cid);
        }
        rest = &after_prefix[end..];
    }

    out.push_str(rest);
    out
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizer_fixes_spacer_max_height() {
        let html = r#"<table width="600"><tr><td height="32" style="height:32px;max-height:1px;font-size:1px;">&nbsp;</td></tr></table>"#;
        let out = normalize_for_blitz(html);
        assert!(!out.contains("max-height:1px"));
        assert!(out.contains("max-height:none"));
    }

    #[test]
    fn normalizer_fixes_table_cell_button_height() {
        let html = r#"<a style="display:table-cell;height:5px;padding:16px 40px;">Action</a>"#;
        let out = normalize_for_blitz(html);
        assert!(out.contains("min-height:5px"));
    }

    #[test]
    fn normalizer_rewrites_border_collapse_and_mix_blend() {
        let html = r#"<table style="border-collapse:collapse;"><tr><td style="border-top:1px solid #000;">A</td></tr></table>"#;
        let out = normalize_for_blitz(html);
        assert!(out.contains("border-collapse:separate"));

        let css = "@supports (mix-blend-mode: difference) { .logo { display: block; } } .ok { color: #111; }";
        let sanitized_css = sanitize_css_stylesheet(css, false);
        assert!(!sanitized_css.contains("mix-blend-mode"));
        assert!(sanitized_css.contains(".ok"));
    }

    #[test]
    fn sanitizer_strips_scripts_and_remote_css_import() {
        let html = r#"<style>@import url("https://tracker.invalid/a.css"); p { color: red; }</style><script>alert(1)</script><p onclick="evil()">Hi</p>"#;
        let cleaned = sanitize_html_and_css(html, false);
        assert!(!cleaned.contains("<script"));
        assert!(!cleaned.contains("onclick"));
        assert!(!cleaned.contains("tracker.invalid"));
        assert!(cleaned.contains("color"));
    }

    #[test]
    fn prepare_eml_resolves_cid_and_xhtml_doctype_uses_from_html() -> Result<(), RenderError> {
        let raw = concat!(
            "From: a@example.org\r\n",
            "To: b@example.org\r\n",
            "Subject: Test\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/related; boundary=\"b1\"\r\n\r\n",
            "--b1\r\n",
            "Content-Type: text/html; charset=utf-8\r\n\r\n",
            "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Transitional//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd\">",
            "<html><body><img src=\"cid:logo1\"></body></html>\r\n",
            "--b1\r\n",
            "Content-Type: image/png\r\n",
            "Content-ID: <logo1>\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "AAAA\r\n",
            "--b1--\r\n"
        );
        let prepared = prepare_eml(raw.as_bytes(), false)?;
        assert!(prepared.had_html_body);
        assert!(prepared.html.contains("data:image/png;base64,"));
        let (_doc, net) = build_blitz_document(&prepared);
        assert_eq!(net.blocked_count(), 0);
        Ok(())
    }
    const REMOTE_MAIL: &str = concat!(
        "From: Sender <sender@example.org>\r\n",
        "To: reader@example.org\r\n",
        "Subject: Remote content\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: text/html; charset=utf-8\r\n\r\n",
        "<html><head><style>.k-banner{display:none} p{background:url(https://tracker.example.org/s.png)}</style>",
        "<link rel=\"stylesheet\" href=\"https://tracker.example.org/a.css\"></head>",
        "<body><p class=\"k-button\" id=\"x\" style=\"color:red;background:url('https://tracker.example.org/bg.png')\">Hello</p>",
        "<img src=\"https://tracker.example.org/pixel.gif\" alt=\"logo\" width=\"1\" height=\"1\">",
        "<a href=\"https://example.org/page\">link</a>",
        "<script src=\"https://tracker.example.org/x.js\"></script></body></html>\r\n"
    );

    #[test]
    fn embedded_mail_references_nothing_remote_until_allowed() -> Result<(), RenderError> {
        let blocked = prepare_eml_embedded(REMOTE_MAIL.as_bytes(), false)?;
        assert!(blocked.had_html_body);
        assert_eq!(blocked.remote_resources, 2);
        assert!(!blocked.html.contains("tracker.example.org"));
        assert!(blocked.html.contains("https://example.org/page"));
        assert!(blocked.html.contains("alt=\"logo\""));

        let allowed = prepare_eml_embedded(REMOTE_MAIL.as_bytes(), true)?;
        assert_eq!(allowed.remote_resources, 2);
        assert!(allowed.html.contains("https://tracker.example.org/bg.png"));
        assert!(!allowed.html.contains("url()"));
        assert!(
            allowed
                .html
                .contains("https://tracker.example.org/pixel.gif")
        );
        assert!(!allowed.html.contains("x.js"));
        assert!(!allowed.html.contains("a.css"));
        Ok(())
    }

    #[test]
    fn allowed_css_addresses_are_kept_whole_and_refused_ones_leave_nothing() {
        let css = "a{background:url('https://img.example.org/a.png')} \
                   b{background:url(data:image/png;base64,AAAA)} c{background:url()}";
        let blocked = sanitize_css_stylesheet(css, false);
        assert!(!blocked.contains("img.example.org"));
        assert!(blocked.contains("url(\"data:image/png;base64,AAAA\")"));
        assert!(!blocked.contains("url()"));

        let allowed = sanitize_css_stylesheet(css, true);
        assert!(allowed.contains("url(\"https://img.example.org/a.png\")"));
        assert!(!allowed.contains("url()"));
    }

    #[test]
    fn embedded_mail_cannot_restyle_the_application() -> Result<(), RenderError> {
        let mail = prepare_eml_embedded(REMOTE_MAIL.as_bytes(), true)?;
        assert!(!mail.html.contains("<style"));
        assert!(!mail.html.contains("k-banner"));
        assert!(!mail.html.contains("class="));
        assert!(!mail.html.contains("id="));
        assert!(!mail.html.contains("<html"));
        assert!(mail.html.contains("color:red"));
        Ok(())
    }

    #[test]
    fn embedded_mail_exposes_plain_text_and_attachments() -> Result<(), RenderError> {
        let raw = concat!(
            "From: sender@example.org\r\n",
            "To: reader@example.org\r\n",
            "Subject: Files\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"b1\"\r\n\r\n",
            "--b1\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n\r\n",
            "Plain <b>body</b>\r\n",
            "--b1\r\n",
            "Content-Type: application/pdf; name=\"report.pdf\"\r\n",
            "Content-Disposition: attachment; filename=\"report.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\n",
            "AAAA\r\n",
            "--b1--\r\n"
        );
        let mail = prepare_eml_embedded(raw.as_bytes(), false)?;
        assert!(!mail.had_html_body);
        assert_eq!(mail.html, "");
        assert!(mail.plain_text.contains("Plain <b>body</b>"));
        assert!(!mail.plain_text.contains('\r'));
        assert_eq!(mail.remote_resources, 0);
        assert_eq!(
            mail.attachments,
            vec![AttachmentInfo {
                file_name: "report.pdf".to_string(),
                size_bytes: 3,
            }]
        );
        Ok(())
    }

    /// Builds a message with an HTML body and four parts carrying a `Content-ID`.
    fn mail_with_content_ids(html: &str) -> String {
        let mut raw = String::from(concat!(
            "From: sender@example.org\r\n",
            "To: reader@example.org\r\n",
            "Subject: Parts\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/related; boundary=\"b1\"\r\n\r\n",
            "--b1\r\n",
            "Content-Type: text/html; charset=utf-8\r\n\r\n",
        ));
        raw.push_str(html);
        raw.push_str("\r\n");
        let parts: Vec<String> = [
            ("application/pdf", "unreferenced.pdf", "pdf-free", "AAAA"),
            ("application/pdf", "referenced.pdf", "pdf-used", "AAAB"),
            ("image/png", "shown.png", "img-used", "AAAC"),
            ("image/png", "unreferenced.png", "img-free", "AAAD"),
        ]
        .iter()
        .map(|(content_type, name, cid, payload)| {
            format!(
                "--b1\r\nContent-Type: {content_type}; name=\"{name}\"\r\n\
                 Content-Disposition: attachment; filename=\"{name}\"\r\n\
                 Content-ID: <{cid}>\r\n\
                 Content-Transfer-Encoding: base64\r\n\r\n{payload}\r\n"
            )
        })
        .collect();
        raw.push_str(&parts.concat());
        raw.push_str("--b1--\r\n");
        raw
    }

    fn attachment_names(mail: &EmbeddedMail) -> Vec<&str> {
        mail.attachments
            .iter()
            .map(|attachment| attachment.file_name.as_str())
            .collect()
    }

    #[test]
    fn a_content_id_alone_does_not_hide_an_attachment() -> Result<(), RenderError> {
        let raw = mail_with_content_ids(concat!(
            "<html><body><p>Report attached.</p>",
            "<img src=\"cid:img-used\" alt=\"chart\">",
            "<a href=\"cid:pdf-used\">the report</a>",
            "<img src=\"cid:pdf-used\"></body></html>",
        ));
        let mail = prepare_eml_embedded(raw.as_bytes(), false)?;
        // Listed: a PDF nobody references, a PDF referenced through `cid:`
        // (a PDF is never drawn in the body) and an image nobody references.
        // Hidden: the one image the body displays.
        assert_eq!(
            attachment_names(&mail),
            vec!["unreferenced.pdf", "referenced.pdf", "unreferenced.png"]
        );
        assert!(mail.html.contains("data:image/png;base64,AAAC"));
        assert!(!mail.html.contains("data:application/pdf"));
        assert_eq!(mail.remote_resources, 0);
        Ok(())
    }

    #[test]
    fn an_image_referenced_where_nothing_draws_it_stays_listed() -> Result<(), RenderError> {
        // Linked, not displayed: the reader would otherwise never see the file.
        let raw = mail_with_content_ids(
            "<html><body><a href=\"cid:img-used\">see the picture</a></body></html>",
        );
        let mail = prepare_eml_embedded(raw.as_bytes(), false)?;
        assert_eq!(mail.attachments.len(), 4);
        assert!(!mail.html.contains("data:image/png"));

        // Without an HTML body nothing is displayed inline at all.
        let text_only = raw.replace("text/html", "text/plain");
        let mail = prepare_eml_embedded(text_only.as_bytes(), false)?;
        assert_eq!(mail.attachments.len(), 4);
        Ok(())
    }

    #[test]
    fn links_are_listed_with_their_real_address_and_shown_text() -> Result<(), RenderError> {
        let raw = concat!(
            "From: sender@example.org\r\n",
            "Subject: Links\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: text/html; charset=utf-8\r\n\r\n",
            "<p><a href=\"https://login.example.net/a?x=1&amp;y=2\" title=\"a > b\">",
            "https://bank.example.org/ <b>secure</b>\r\n area</a>",
            "<a href=\"HTTPS://Example.ORG\"><img src=\"https://example.org/i.png\" alt=\"x>y\"></a>",
            "<a href=\"relative/page\">relative</a>",
            "<abbr title=\"not a link\">abbr</abbr>",
            "<a href=\"mailto:someone@example.org\">write &amp; ask</a></p>\r\n"
        );
        let mail = prepare_eml_embedded(raw.as_bytes(), false)?;
        assert_eq!(
            mail.links,
            vec![
                LinkInfo {
                    url: "https://login.example.net/a?x=1&y=2".to_string(),
                    text: "https://bank.example.org/ secure area".to_string(),
                },
                LinkInfo {
                    url: "https://example.org/".to_string(),
                    text: String::new(),
                },
                LinkInfo {
                    url: "mailto:someone@example.org".to_string(),
                    text: "write & ask".to_string(),
                },
            ]
        );
        Ok(())
    }
}

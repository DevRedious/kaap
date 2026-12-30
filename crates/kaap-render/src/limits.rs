//! Limits a message must fit in to be displayed formatted.
//!
//! A message comes from a stranger. Without limits, a few kilobytes are
//! enough to stop the application: Blitz, like most layout engines, walks a
//! document with one function call per level, and a stack overflow cannot be
//! caught. The figures behind each limit are in ADR 0015.
//!
//! A message beyond a limit is not lost: its plain text is displayed, with a
//! notice.

/// Size of the HTML part of a message, in bytes. Beyond it the plain text is
/// displayed.
pub const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;

/// Number of elements the HTML parser may build from the raw HTML part,
/// before the sanitizer removes anything.
///
/// The count is taken on what the parser builds, not on the tags written: a
/// few hundred unclosed formatting tags make it build millions of elements.
pub const MAX_RAW_ELEMENTS: usize = 40_000;

/// Depth the HTML parser may reach on the raw HTML part. The parser itself
/// needs no stack, but its work grows with the depth times the size.
pub const MAX_RAW_DEPTH: usize = 1_024;

/// Attributes of a single tag of the raw HTML part. The HTML parser compares
/// each attribute with all those before it: a tag with a hundred thousand
/// attributes takes it half a minute.
pub const MAX_TAG_ATTRIBUTES: usize = 128;

/// Number of elements of a displayed message.
pub const MAX_ELEMENTS: usize = 20_000;

/// Depth of a displayed message, in nested elements. Deeper levels are
/// flattened: their elements are dropped and their text is kept.
pub const MAX_DEPTH: usize = 256;

/// What a grid counts for in [`MAX_DEPTH`]: Blitz needs about four times
/// more stack to lay out a grid than a block.
pub const GRID_DEPTH_COST: usize = 4;

/// Depth Blitz may reach when it reads the displayed fragment again. The
/// repairs made for Blitz add levels: cells around what is lost in a broken
/// table, and a block around each table sized in percent. A fragment that
/// would go beyond this is not displayed formatted.
pub const MAX_PARSED_DEPTH: usize = 384;

/// Text of a displayed HTML message, in bytes, markup excluded.
pub const MAX_HTML_TEXT_BYTES: usize = 256 * 1024;

/// Text Blitz lays out in one piece, in bytes: a paragraph, with the inline
/// elements it holds. The time Blitz needs grows with the square of it.
pub const MAX_TEXT_RUN_BYTES: usize = 16 * 1024;

/// Plain text displayed, in bytes. A longer text is cut, with a notice.
pub const MAX_PLAIN_TEXT_BYTES: usize = 512 * 1024;

/// Nesting of parentheses, brackets and braces in a style. Deeper styles
/// are dropped: the CSS parsers behind the sanitizer and Blitz use one
/// function call per level.
pub const MAX_CSS_NESTING: usize = 8;

/// Columns a table row may span, and rows or columns a single cell may span.
pub const MAX_TABLE_SPAN: usize = 1_000;

/// Bytes of attached images written into the HTML in place of `cid:`
/// addresses. An image referenced a thousand times is written a thousand
/// times; beyond this budget the references are left unresolved.
pub const MAX_INLINED_BYTES: usize = 16 * 1024 * 1024;

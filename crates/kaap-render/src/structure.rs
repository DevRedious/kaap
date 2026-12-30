//! Structural repairs applied to a sanitized mail fragment before Blitz sees it.
//!
//! Blitz (`blitz-dom 0.2.4`) does not build the anonymous boxes CSS requires
//! around misplaced table parts. Three consequences matter for mail:
//!
//! - a row, row group or column that is not inside a table has its text
//!   children laid out one by one: Blitz hides them and prints their content
//!   on standard output;
//! - inside a table, anything that is not a row, a row group or a cell is
//!   ignored, text included: it never reaches the screen;
//! - `align="center"` centers the content of a table, not the table.
//!
//! This module rewrites the fragment so none of these situations remains, and
//! never drops a text that is not blank.
//!
//! It reads the output of the sanitizer, not arbitrary HTML: tags are lower
//! case, attribute values are double quoted and escaped, text is escaped.

use std::collections::HashMap;

use crate::limits;

/// Elements that never have content nor a closing tag.
const VOID_TAGS: &[&str] = &["br", "hr", "img", "col"];

/// Tags whose native display Blitz relies on to build a table.
const TABLE_TAGS: &[&str] = &[
    "table", "thead", "tbody", "tfoot", "tr", "td", "th", "col", "colgroup",
];

/// Elements whose text joins the paragraph around them, unless a `display`
/// says otherwise.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "b", "br", "code", "del", "em", "font", "i", "img", "ins", "kbd", "mark", "q",
    "s", "samp", "small", "span", "strong", "sub", "sup", "u",
];

/// Values of the legacy `align` attribute that mean something.
const ALIGN_VALUES: &[&str] = &["left", "right", "center", "justify"];

/// A node of the fragment. Nodes live in one flat list and name their
/// children by position: nothing here is nested, so reading, rewriting,
/// writing and releasing a fragment never depend on how deep it is.
#[derive(Debug)]
enum Node {
    /// Escaped text, exactly as the sanitizer wrote it.
    Text(String),
    Element(Element, Vec<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Element {
    name: String,
    /// Attribute names with their values, escaped as the sanitizer wrote
    /// them. The style is the exception: it is read as CSS, where a quote
    /// written `&quot;` would hide what follows, so it is kept unescaped.
    attrs: Vec<(String, String)>,
}

/// Reads an attribute value the sanitizer escaped.
fn unescape_attribute(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

/// Writes an attribute value the way the sanitizer does.
fn escape_attribute(value: &str, out: &mut String) {
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            other => out.push(other),
        }
    }
}

/// Part an element plays in a table, as far as Blitz is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Table,
    RowGroup,
    Row,
    Cell,
    ColumnGroup,
    Column,
    /// `display: none`: no box at all.
    Hidden,
    /// Anything else: block, inline, flex, grid...
    Flow,
}

/// How an element takes part in the text layout around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    /// Its text joins the paragraph it sits in.
    Inline,
    /// It sits in a paragraph, with a text layout of its own inside.
    Atomic,
    /// It starts a text layout of its own and splits the one around it.
    Block,
}

/// A repaired fragment, with what the caller needs to decide to show it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Repaired {
    /// The fragment, ready for Blitz.
    pub(crate) html: String,
    /// Number of elements.
    pub(crate) elements: usize,
    /// Bytes of text, markup excluded.
    pub(crate) text_bytes: usize,
    /// Bytes of the longest text Blitz lays out in one piece.
    pub(crate) longest_run: usize,
    /// Whether levels beyond [`limits::MAX_DEPTH`] were flattened.
    pub(crate) flattened: bool,
}

/// Position of the node standing for the fragment itself.
const ROOT: usize = 0;

struct Tree {
    nodes: Vec<Node>,
    flattened: bool,
}

impl Tree {
    /// Ends the line being written in `parent`, in place of a block that was
    /// dropped. Does nothing at the start of the parent or after a break.
    fn break_line(&mut self, parent: usize) {
        let last = match self.nodes.get(parent) {
            Some(Node::Element(_, children)) => children.last().copied(),
            _ => None,
        };
        let after_break = last
            .and_then(|id| self.element(id))
            .is_some_and(|element| element.name == "br");
        if last.is_some() && !after_break {
            self.add_child(parent, Node::Element(Element::new("br", ""), Vec::new()));
        }
    }

    fn add(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn add_child(&mut self, parent: usize, node: Node) -> usize {
        let id = self.add(node);
        if let Some(Node::Element(_, children)) = self.nodes.get_mut(parent) {
            children.push(id);
        }
        id
    }

    fn element(&self, id: usize) -> Option<&Element> {
        match self.nodes.get(id) {
            Some(Node::Element(element, _)) => Some(element),
            _ => None,
        }
    }

    fn element_mut(&mut self, id: usize) -> Option<&mut Element> {
        match self.nodes.get_mut(id) {
            Some(Node::Element(element, _)) => Some(element),
            _ => None,
        }
    }

    fn take_children(&mut self, id: usize) -> Vec<usize> {
        match self.nodes.get_mut(id) {
            Some(Node::Element(_, children)) => std::mem::take(children),
            _ => Vec::new(),
        }
    }

    fn set_children(&mut self, id: usize, list: Vec<usize>) {
        if let Some(Node::Element(_, children)) = self.nodes.get_mut(id) {
            *children = list;
        }
    }

    fn is_blank_text(&self, id: usize) -> bool {
        matches!(self.nodes.get(id), Some(Node::Text(text)) if is_blank(text))
    }

    fn role(&self, id: usize) -> Role {
        self.element(id).map_or(Role::Flow, Element::role)
    }
}

/// Rewrites a sanitized fragment so Blitz lays out all of its text, on a
/// stack that does not grow with the fragment.
///
/// Levels beyond [`limits::MAX_DEPTH`] are flattened: the elements are
/// dropped and what they hold moves up to the last level kept.
pub(crate) fn repair(html: &str) -> Repaired {
    let mut tree = parse(html);
    fix(&mut tree);
    apply_cell_padding(&mut tree);
    frame_percent_tables(&mut tree);
    write(&tree, html.len())
}

/// An element whose opening tag was read and whose closing tag is expected.
struct Open {
    name: String,
    /// Its node, or nothing when the element is too deep to be kept.
    node: Option<usize>,
    /// What it adds to the depth.
    cost: usize,
    /// Whether it is a block that was dropped: its text must not run into
    /// the text around it.
    dropped_block: bool,
}

fn parse(html: &str) -> Tree {
    let mut tree = Tree {
        nodes: vec![Node::Element(
            Element {
                name: String::new(),
                attrs: Vec::new(),
            },
            Vec::new(),
        )],
        flattened: false,
    };
    // Elements still open, the innermost last, and how many bear each name.
    let mut open: Vec<Open> = Vec::new();
    let mut open_names: HashMap<String, usize> = HashMap::new();
    // Nodes of the open elements that were kept: the last one receives what
    // comes next.
    let mut kept: Vec<usize> = vec![ROOT];
    let mut depth = 0_usize;

    let mut rest = html;
    while !rest.is_empty() {
        let parent = kept.last().copied().unwrap_or(ROOT);
        let Some(start) = rest.find('<') else {
            tree.add_child(parent, Node::Text(rest.to_string()));
            break;
        };
        if start > 0 {
            tree.add_child(parent, Node::Text(rest[..start].to_string()));
        }
        let tag = &rest[start..];
        let len = tag_length(tag);
        let inner = tag[1..len].trim_end_matches('>');
        rest = &tag[len..];
        if let Some(name) = inner.strip_prefix('/') {
            // A closing tag without its opening tag is ignored.
            let name = name.trim();
            if open_names.get(name).copied().unwrap_or(0) == 0 {
                continue;
            }
            while let Some(done) = open.pop() {
                if let Some(count) = open_names.get_mut(&done.name) {
                    *count = count.saturating_sub(1);
                }
                if done.node.is_some() {
                    kept.pop();
                    depth = depth.saturating_sub(done.cost);
                }
                if done.dropped_block {
                    tree.break_line(kept.last().copied().unwrap_or(ROOT));
                }
                if done.name == name {
                    break;
                }
            }
        } else if let Some(mut element) = parse_open_tag(inner) {
            // Blitz reads nested functions with one call per level.
            if element
                .attr("style")
                .is_some_and(|style| style.trim().is_empty() || crate::css_nested_too_deep(style))
            {
                element.remove_attr("style");
            }
            if VOID_TAGS.contains(&element.name.as_str()) {
                tree.add_child(parent, Node::Element(element, Vec::new()));
                continue;
            }
            let name = element.name.clone();
            let cost = element.depth_cost();
            let too_deep = depth + cost > limits::MAX_DEPTH;
            let dropped_block = too_deep && element.flow() == Flow::Block;
            let node = if too_deep {
                // Too deep: the element is dropped and its content moves up.
                // A line break keeps the words of two blocks apart.
                tree.flattened = true;
                if dropped_block {
                    tree.break_line(parent);
                }
                None
            } else {
                depth += cost;
                let id = tree.add_child(parent, Node::Element(element, Vec::new()));
                kept.push(id);
                Some(id)
            };
            *open_names.entry(name.clone()).or_insert(0) += 1;
            open.push(Open {
                name,
                node,
                cost,
                dropped_block,
            });
        }
    }
    tree
}

/// Length of the tag starting at the beginning of `html`, closing `>` included.
/// A `>` inside a quoted attribute value does not end the tag.
pub(crate) fn tag_length(html: &str) -> usize {
    let mut quoted = false;
    for (index, byte) in html.bytes().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'>' if !quoted => return index + 1,
            _ => {}
        }
    }
    html.len()
}

fn parse_open_tag(inner: &str) -> Option<Element> {
    let inner = inner.trim_end_matches('/').trim();
    let name_end = inner
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(inner.len());
    let name = &inner[..name_end];
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let mut attrs = Vec::new();
    let mut rest = inner[name_end..].trim_start();
    while !rest.is_empty() {
        let key_end = rest
            .find(|c: char| c == '=' || c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let key = rest[..key_end].to_string();
        rest = &rest[key_end..];
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix("=\"") {
            let end = after.find('"').unwrap_or(after.len());
            value = after[..end].to_string();
            rest = after.get(end + 1..).unwrap_or_default();
        }
        if key == "style" {
            value = unescape_attribute(&value);
        }
        if !key.is_empty() {
            attrs.push((key, value));
        }
        rest = rest.trim_start();
    }
    Some(Element {
        name: name.to_string(),
        attrs,
    })
}

/// A step of the writing of a fragment.
enum Step {
    /// Write the node; `in_paragraph` tells whether its parent is inline.
    Enter(usize, bool),
    /// Write the closing tag of an element, and give the paragraph around it
    /// its length back when the element did not split it.
    Leave(usize, Option<usize>),
}

/// Writes the fragment and measures it on the way.
fn write(tree: &Tree, capacity: usize) -> Repaired {
    let mut repaired = Repaired {
        html: String::with_capacity(capacity),
        flattened: tree.flattened,
        ..Repaired::default()
    };
    // Bytes of text in the paragraph being written.
    let mut run = 0_usize;
    let mut steps: Vec<Step> = Vec::new();
    if let Some(Node::Element(_, children)) = tree.nodes.get(ROOT) {
        steps.extend(
            children
                .iter()
                .rev()
                .map(|child| Step::Enter(*child, false)),
        );
    }
    while let Some(step) = steps.pop() {
        match step {
            Step::Enter(id, in_paragraph) => match tree.nodes.get(id) {
                Some(Node::Text(text)) => {
                    repaired.html.push_str(text);
                    repaired.text_bytes += text.len();
                    run += text.len();
                    repaired.longest_run = repaired.longest_run.max(run);
                }
                Some(Node::Element(element, children)) => {
                    repaired.elements += 1;
                    element.write_open_tag(&mut repaired.html);
                    if VOID_TAGS.contains(&element.name.as_str()) {
                        continue;
                    }
                    let flow = element.flow();
                    let resume = match flow {
                        Flow::Inline => None,
                        // A box inside a paragraph has its own text, and the
                        // paragraph goes on after it.
                        Flow::Atomic => Some(run),
                        // A block splits the text of a block around it, not
                        // the text of an inline element.
                        Flow::Block => Some(if in_paragraph { run } else { 0 }),
                    };
                    if resume.is_some() {
                        run = 0;
                    }
                    steps.push(Step::Leave(id, resume));
                    let inline = flow == Flow::Inline;
                    steps.extend(
                        children
                            .iter()
                            .rev()
                            .map(|child| Step::Enter(*child, inline)),
                    );
                }
                None => {}
            },
            Step::Leave(id, resume) => {
                if let Some(element) = tree.element(id) {
                    repaired.html.push_str("</");
                    repaired.html.push_str(&element.name);
                    repaired.html.push('>');
                }
                if let Some(resume) = resume {
                    run = resume;
                }
            }
        }
    }
    repaired
}

impl Element {
    fn new(name: &str, style: &str) -> Self {
        let attrs = if style.is_empty() {
            Vec::new()
        } else {
            vec![("style".to_string(), style.to_string())]
        };
        Self {
            name: name.to_string(),
            attrs,
        }
    }

    fn write_open_tag(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (key, value) in &self.attrs {
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            if key == "style" {
                escape_attribute(value, out);
            } else {
                out.push_str(value);
            }
            out.push('"');
        }
        out.push('>');
    }

    /// What the element adds to the depth of the fragment. Blitz needs about
    /// four times more stack for a grid than for a block.
    fn depth_cost(&self) -> usize {
        match self.display().as_deref() {
            Some("grid" | "inline-grid") => limits::GRID_DEPTH_COST,
            _ => 1,
        }
    }

    fn flow(&self) -> Flow {
        match self.display().as_deref() {
            Some("inline") => Flow::Inline,
            Some("inline-block" | "inline-flex" | "inline-grid" | "inline-table") => Flow::Atomic,
            None if INLINE_TAGS.contains(&self.name.as_str()) => Flow::Inline,
            Some(_) | None => Flow::Block,
        }
    }

    /// Declarations of the inline style named `property`.
    fn declared(&self, property: &str) -> Vec<&str> {
        declarations(self.attr("style").unwrap_or_default())
            .into_iter()
            .filter_map(|declaration| {
                let (name, value) = declaration.split_once(':')?;
                name.trim().eq_ignore_ascii_case(property).then_some(value)
            })
            .collect()
    }

    /// Removes the declarations of `property` that `keep` refuses.
    fn retain_declarations(&mut self, property: &str, keep: impl Fn(&str) -> bool) {
        let Some(style) = self.attr("style") else {
            return;
        };
        let kept: Vec<&str> = declarations(style)
            .into_iter()
            .filter(|declaration| {
                declaration.split_once(':').is_none_or(|(name, value)| {
                    !name.trim().eq_ignore_ascii_case(property) || keep(value)
                })
            })
            .map(str::trim)
            .filter(|declaration| !declaration.is_empty())
            .collect();
        if kept.is_empty() {
            self.remove_attr("style");
        } else {
            let joined = kept.join(";");
            self.set_attr("style", joined);
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|(key, _)| key != name);
    }

    fn set_attr(&mut self, name: &str, value: String) {
        if let Some(slot) = self.attrs.iter_mut().find(|(key, _)| key == name) {
            slot.1 = value;
        } else {
            self.attrs.push((name.to_string(), value));
        }
    }

    /// Last valid `display` keyword of the inline style, lower case.
    fn display(&self) -> Option<String> {
        self.declared("display")
            .into_iter()
            .filter_map(display_keyword)
            .next_back()
    }

    /// Removes every `display` declaration, then adds `display` if given.
    fn set_display(&mut self, display: Option<&str>) {
        let mut kept: Vec<String> = declarations(self.attr("style").unwrap_or_default())
            .into_iter()
            .filter(|declaration| {
                declaration
                    .split_once(':')
                    .is_none_or(|(name, _)| !name.trim().eq_ignore_ascii_case("display"))
            })
            .map(|declaration| declaration.trim().to_string())
            .filter(|declaration| !declaration.is_empty())
            .collect();
        if let Some(display) = display {
            kept.push(format!("display:{display}"));
        }
        if kept.is_empty() {
            self.remove_attr("style");
        } else {
            self.set_attr("style", kept.join(";"));
        }
    }

    fn add_declaration(&mut self, declaration: &str) {
        let style = self.attr("style").unwrap_or_default().trim().to_string();
        let joined = if style.is_empty() {
            declaration.to_string()
        } else {
            format!("{};{declaration}", style.trim_end_matches(';'))
        };
        self.set_attr("style", joined);
    }

    fn role(&self) -> Role {
        match self.display().as_deref() {
            Some("none") => Role::Hidden,
            Some("table" | "inline-table") => Role::Table,
            Some("table-row-group" | "table-header-group" | "table-footer-group") => Role::RowGroup,
            Some("table-row") => Role::Row,
            Some("table-cell") => Role::Cell,
            Some("table-column-group") => Role::ColumnGroup,
            Some("table-column") => Role::Column,
            Some(_) => Role::Flow,
            None => match self.name.as_str() {
                "table" => Role::Table,
                "thead" | "tbody" | "tfoot" => Role::RowGroup,
                "tr" => Role::Row,
                "td" | "th" => Role::Cell,
                "colgroup" => Role::ColumnGroup,
                "col" => Role::Column,
                _ => Role::Flow,
            },
        }
    }
}

/// The keyword of a `display` value, lower case, if it is one this module
/// knows. `!important` is accepted after it.
fn display_keyword(value: &str) -> Option<String> {
    let value = value.to_ascii_lowercase();
    let (keyword, priority) = value.split_once('!').unwrap_or((&value, "important"));
    let keyword = keyword.trim();
    (is_display_keyword(keyword) && priority.trim() == "important").then(|| keyword.to_string())
}

fn is_display_keyword(keyword: &str) -> bool {
    matches!(
        keyword,
        "none"
            | "contents"
            | "block"
            | "inline"
            | "inline-block"
            | "flow-root"
            | "list-item"
            | "flex"
            | "inline-flex"
            | "grid"
            | "inline-grid"
            | "table"
            | "inline-table"
            | "table-row-group"
            | "table-header-group"
            | "table-footer-group"
            | "table-row"
            | "table-cell"
            | "table-column-group"
            | "table-column"
            | "table-caption"
    )
}

/// Splits an inline style into declarations, the way a CSS parser does: a
/// `;` inside a string, or inside parentheses, brackets or braces, as in
/// `url(data:image/png;base64,...)`, does not end a declaration. A block
/// that is never closed runs to the end of the style.
///
/// The style comes out of the sanitizer, which writes strings between double
/// quotes and escapes with a backslash.
fn declarations(style: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    // Closing characters expected, the innermost last.
    let mut closers: Vec<u8> = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut start = 0;
    for (index, byte) in style.bytes().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'(' => closers.push(b')'),
            b'[' => closers.push(b']'),
            b'{' => closers.push(b'}'),
            b')' | b']' | b'}' if closers.last() == Some(&byte) => {
                closers.pop();
            }
            b';' if closers.is_empty() => {
                parts.push(&style[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&style[start..]);
    parts
}

fn is_blank(text: &str) -> bool {
    text.replace("&nbsp;", "\u{a0}")
        .chars()
        .all(|c| c.is_ascii_whitespace())
}

/// Gives the element the display Blitz can lay out in its place, given the
/// role of its parent.
fn settle_display(element: &mut Element, parent: Role) {
    let display = element.display();
    // Several `display`, or one this module cannot read: Blitz might not pick
    // the one read here. Leave a single declaration, and no doubt.
    let declared = element.declared("display").len();
    if declared > usize::from(display.is_some()) || (declared == 1 && display.is_none()) {
        element.set_display(display.as_deref());
    }
    let native_table_part = TABLE_TAGS.contains(&element.name.as_str());
    match display.as_deref() {
        // A table part keeps its native display: Blitz ignores a cell or a
        // row that was turned into a block, with everything in it.
        Some(value) if native_table_part && value != "none" => element.set_display(None),
        // Blitz does not flatten `display: contents` reliably.
        Some("contents") => element.set_display(None),
        // A caption is ignored by the table layout: show it as a block.
        Some("table-caption") => element.set_display(Some("block")),
        _ => {}
    }
    // A row, group or column outside a table has no box to live in. Blitz
    // would lay out its text nodes individually, hidden and printed.
    let orphan = match element.role() {
        Role::RowGroup | Role::ColumnGroup => parent != Role::Table,
        Role::Row => !matches!(parent, Role::Table | Role::RowGroup),
        Role::Column => !matches!(parent, Role::Table | Role::ColumnGroup),
        Role::Table | Role::Cell | Role::Hidden | Role::Flow => false,
    };
    if orphan {
        element.set_display(Some("block"));
    }
}

/// Legacy alignment: Blitz only reads lower-case values, and centers the
/// content of an aligned table instead of the table itself.
fn settle_alignment(element: &mut Element) {
    let Some(align) = element
        .attr("align")
        .map(|value| value.trim().to_ascii_lowercase())
    else {
        return;
    };
    if !ALIGN_VALUES.contains(&align.as_str()) {
        element.remove_attr("align");
        return;
    }
    if element.name == "table" {
        element.remove_attr("align");
        if align == "center" {
            element.add_declaration("margin-left:auto;margin-right:auto");
        }
    } else {
        element.set_attr("align", align);
    }
}

/// Blitz stops the whole application on a cell whose width is computed, as
/// in `width: calc(50% - 10px)`: such a width is dropped, and the cell takes
/// the width of its content.
fn settle_cell(element: &mut Element) {
    if element.role() == Role::Cell {
        element.retain_declarations("width", |value| !value.contains('('));
    }
}

/// Settles what an element says about itself, given the role of its parent.
fn settle(element: &mut Element, parent: Role) {
    // A mail may clip or show what it holds, not put scroll bars in itself.
    element.retain_declarations("overflow", |value| {
        matches!(
            value.split('!').next().unwrap_or_default().trim(),
            "hidden" | "visible" | "clip"
        )
    });
    settle_display(element, parent);
    settle_alignment(element);
    settle_cell(element);
    // A link without an address is not a link. Blitz prints the attributes
    // of such an element when it is clicked.
    if element.name == "a" && element.attr("href").is_none() {
        element.name = "span".to_string();
        element
            .attrs
            .retain(|(key, _)| matches!(key.as_str(), "style" | "dir" | "lang"));
    }
}

/// Repairs the whole fragment, one element after the other.
fn fix(tree: &mut Tree) {
    // Elements whose children are still to be looked at. Each one was
    // settled when its parent was.
    let mut pending = vec![ROOT];
    while let Some(id) = pending.pop() {
        let (role, native) = tree.element(id).map_or((Role::Flow, false), |element| {
            (
                if id == ROOT {
                    Role::Flow
                } else {
                    element.role()
                },
                matches!(
                    element.name.as_str(),
                    "table" | "thead" | "tbody" | "tfoot" | "tr"
                ),
            )
        });
        let children = tree.take_children(id);
        let fixed = fix_children(tree, children, role, native, &mut pending);
        if role == Role::Row {
            limit_spans(tree, &fixed);
        }
        tree.set_children(id, fixed);
    }
}

/// Blitz does not read `cellpadding`: its cells keep the padding of one
/// pixel of its style sheet, even for `cellpadding="0"`. The padding is
/// written on each cell of the table, before the style of the cell, which
/// keeps the last word.
fn apply_cell_padding(tree: &mut Tree) {
    for table in 1..tree.nodes.len() {
        let Some(padding) = tree
            .element(table)
            .filter(|element| element.name == "table")
            .and_then(|element| element.attr("cellpadding"))
            .and_then(|value| value.trim().parse::<u32>().ok())
        else {
            continue;
        };
        // The cells of this table: under its rows, themselves under the
        // table or one of its row groups. Never those of a table inside.
        let mut cells = Vec::new();
        let mut parts = vec![table];
        while let Some(part) = parts.pop() {
            let Some(Node::Element(_, children)) = tree.nodes.get(part) else {
                continue;
            };
            for child in children {
                match tree.element(*child).map(|element| element.name.as_str()) {
                    Some("thead" | "tbody" | "tfoot" | "tr") => parts.push(*child),
                    Some("td" | "th") => cells.push(*child),
                    _ => {}
                }
            }
        }
        for cell in cells {
            if let Some(element) = tree.element_mut(cell) {
                let style = element.attr("style").unwrap_or_default();
                let padded = format!("padding:{padding}px;{style}");
                element.set_attr("style", padded.trim_end_matches(';').to_string());
            }
        }
    }
}

/// Whether the element is a table whose width is a percentage.
fn is_percent_table(element: &Element) -> bool {
    element.role() == Role::Table
        && (element
            .attr("width")
            .is_some_and(|width| width.trim().ends_with('%'))
            || element
                .declared("width")
                .last()
                .is_some_and(|width| width.contains('%')))
}

/// Whether the element lays out its children as blocks, one under the other.
fn stacks_blocks(element: &Element) -> bool {
    match element.display().as_deref() {
        None => element.flow() == Flow::Block,
        Some("block" | "list-item" | "flow-root" | "table-cell" | "inline-block") => true,
        Some(_) => false,
    }
}

/// Blitz measures the percentage width of a table against the whole box of
/// its parent, padding and borders included: a `width="100%"` table in a
/// padded cell is wider than the cell. A plain block around the table takes
/// the width left inside the parent, and the percentage is measured against
/// that block.
fn frame_percent_tables(tree: &mut Tree) {
    for parent in 1..tree.nodes.len() {
        let framed = tree
            .element(parent)
            .is_some_and(|element| stacks_blocks(element) && element.role() != Role::Hidden);
        if !framed {
            continue;
        }
        let children = tree.take_children(parent);
        let children = children
            .into_iter()
            .map(|child| {
                if tree.element(child).is_some_and(is_percent_table) {
                    tree.add(Node::Element(Element::new("div", ""), vec![child]))
                } else {
                    child
                }
            })
            .collect();
        tree.set_children(parent, children);
    }
}

/// Keeps the columns of a row countable: Blitz counts them on sixteen bits
/// and stops the application when the count overflows.
fn limit_spans(tree: &mut Tree, cells: &[usize]) {
    let mut columns = 0_usize;
    for id in cells {
        let Some(cell) = tree.element_mut(*id) else {
            continue;
        };
        let left = limits::MAX_TABLE_SPAN.saturating_sub(columns).max(1);
        for (name, most) in [("colspan", left), ("rowspan", limits::MAX_TABLE_SPAN)] {
            match cell.attr(name).map(|value| value.trim().parse::<usize>()) {
                None | Some(Ok(1)) => {}
                Some(Ok(span)) if span > 1 => cell.set_attr(name, span.min(most).to_string()),
                Some(_) => cell.remove_attr(name),
            }
        }
        columns += cell
            .attr("colspan")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(1);
    }
}

/// Whether a child may sit directly in a parent of role `parent`.
fn fits(child: Role, parent: Role) -> bool {
    match parent {
        Role::Table => matches!(
            child,
            Role::RowGroup | Role::Row | Role::ColumnGroup | Role::Column | Role::Hidden
        ),
        Role::RowGroup => matches!(child, Role::Row | Role::Hidden),
        Role::Row => matches!(child, Role::Cell | Role::Hidden),
        Role::ColumnGroup => matches!(child, Role::Column | Role::Hidden),
        Role::Cell | Role::Column | Role::Hidden | Role::Flow => true,
    }
}

/// Wraps nodes that Blitz would ignore in the table part `parent` in a cell,
/// and in a row when the parent is not one.
fn wrap(tree: &mut Tree, run: Vec<usize>, parent: Role, native: bool) -> usize {
    let cell = if native {
        Element::new("td", "")
    } else {
        Element::new("div", "display:table-cell")
    };
    let cell = tree.add(Node::Element(cell, run));
    if parent == Role::Row {
        return cell;
    }
    let row = if native {
        Element::new("tr", "")
    } else {
        Element::new("div", "display:table-row")
    };
    tree.add(Node::Element(row, vec![cell]))
}

/// Repairs the children of one element. `native` tells whether the element
/// is a table part by its tag. The children that are elements are settled
/// and added to `pending`, for their own children to be repaired in turn.
fn fix_children(
    tree: &mut Tree,
    children: Vec<usize>,
    parent: Role,
    native: bool,
    pending: &mut Vec<usize>,
) -> Vec<usize> {
    let in_table = matches!(parent, Role::Table | Role::RowGroup | Role::Row);
    let mut fixed: Vec<usize> = Vec::with_capacity(children.len());
    // Consecutive nodes that do not fit in the table part, waiting for a cell.
    let mut run: Vec<usize> = Vec::new();
    let flush = |tree: &mut Tree, run: &mut Vec<usize>, fixed: &mut Vec<usize>| {
        while run.last().is_some_and(|last| tree.is_blank_text(*last)) {
            run.pop();
        }
        if !run.is_empty() {
            fixed.push(wrap(tree, std::mem::take(run), parent, native));
        }
    };

    for child in children {
        let Some(name) = tree.element(child).map(|element| element.name.clone()) else {
            if !in_table {
                fixed.push(child);
            } else if !tree.is_blank_text(child) || !run.is_empty() {
                // Blank text between table parts means nothing. Real text
                // gets a cell of its own, or Blitz would not draw it.
                run.push(child);
            }
            continue;
        };
        // A caption is ignored by the table layout of Blitz: it is shown
        // above the table instead.
        let mut nodes = if name == "table" {
            hoist_captions(tree, child)
        } else {
            Vec::new()
        };
        for caption in &nodes {
            if let Some(element) = tree.element_mut(*caption) {
                settle(element, Role::Flow);
            }
        }
        if let Some(element) = tree.element_mut(child) {
            settle(element, parent);
        }
        nodes.push(child);
        pending.extend(&nodes);
        if !in_table || fits(tree.role(child), parent) {
            flush(tree, &mut run, &mut fixed);
            fixed.extend(nodes);
        } else {
            run.extend(nodes);
        }
    }
    flush(tree, &mut run, &mut fixed);
    fixed
}

/// Takes the captions out of a table and turns them into centered blocks.
fn hoist_captions(tree: &mut Tree, table: usize) -> Vec<usize> {
    let children = tree.take_children(table);
    let mut captions = Vec::new();
    let mut kept = Vec::with_capacity(children.len());
    for child in children {
        match tree.element_mut(child) {
            Some(caption) if caption.name == "caption" => {
                caption.name = "div".to_string();
                caption.set_display(None);
                if !caption
                    .attr("style")
                    .is_some_and(|style| style.to_ascii_lowercase().contains("text-align"))
                {
                    caption.add_declaration("text-align:center");
                }
                captions.push(child);
            }
            _ => kept.push(child),
        }
    }
    tree.set_children(table, kept);
    captions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(html: &str) -> String {
        repair(html).html
    }

    #[test]
    fn well_formed_fragments_come_back_unchanged() {
        for html in [
            "",
            "plain text &amp; more",
            "<p style=\"color:red\">Hello <b>you</b><br>next</p>",
            "<table width=\"600\"><tbody><tr><td align=\"center\">A</td><td>B</td></tr></tbody></table>",
            "<div style=\"background:url(&quot;data:image/png;base64,AA;BB&quot;);color:red\">x</div>",
            "<a href=\"https://example.org/?a=1&amp;b=2\" title=\"a > b\">link</a>",
            "<div style=\"display:table\"><div style=\"display:table-row\"><div style=\"display:table-cell\">c</div></div></div>",
        ] {
            assert_eq!(fixed(html), html);
        }
    }

    #[test]
    fn rows_and_groups_outside_a_table_become_blocks() {
        assert_eq!(
            fixed("<div style=\"display:table-row\"> hello <span>x</span></div>"),
            "<div style=\"display:block\"> hello <span>x</span></div>"
        );
        assert_eq!(
            fixed("<p style=\"color:red;display:table-header-group\">top</p>"),
            "<p style=\"color:red;display:block\">top</p>"
        );
        assert_eq!(
            fixed("<div style=\"display:table-column\">kept</div>"),
            "<div style=\"display:block\">kept</div>"
        );
    }

    #[test]
    fn table_parts_keep_their_native_display() {
        // A table turned into a block leaves its rows without a table.
        assert_eq!(
            fixed(
                "<table style=\"display:block;width:100%\"><tbody><tr><td style=\"display:inline-block\">a</td></tr></tbody></table>"
            ),
            "<table style=\"width:100%\"><tbody><tr><td>a</td></tr></tbody></table>"
        );
        // Hidden parts stay hidden.
        let hidden = "<table><tbody><tr style=\"display:none\"><td>a</td></tr></tbody></table>";
        assert_eq!(fixed(hidden), hidden);
    }

    #[test]
    fn text_and_blocks_lost_in_a_table_get_a_cell() {
        assert_eq!(
            fixed(
                "<div style=\"display:table\"> hello <div style=\"display:table-cell\">c</div> </div>"
            ),
            concat!(
                "<div style=\"display:table\">",
                "<div style=\"display:table-row\"><div style=\"display:table-cell\"> hello <div style=\"display:table-cell\">c</div></div></div>",
                "</div>"
            )
        );
        assert_eq!(
            fixed("<table><tbody><tr>stray<td>a</td><div>block</div></tr></tbody></table>"),
            "<table><tbody><tr><td>stray</td><td>a</td><td><div>block</div></td></tr></tbody></table>"
        );
        assert_eq!(
            fixed("<table><tbody>words<tr><td>a</td></tr></tbody></table>"),
            "<table><tbody><tr><td>words</td></tr><tr><td>a</td></tr></tbody></table>"
        );
        // Blank text between table parts is dropped, never real text.
        assert_eq!(
            fixed("<table> <tbody> <tr> <td> a b </td> </tr> </tbody> </table>"),
            "<table><tbody><tr><td> a b </td></tr></tbody></table>"
        );
    }

    #[test]
    fn captions_are_shown_above_their_table() {
        assert_eq!(
            fixed("<table><caption>Totals</caption><tbody><tr><td>1</td></tr></tbody></table>"),
            "<div style=\"text-align:center\">Totals</div><table><tbody><tr><td>1</td></tr></tbody></table>"
        );
        assert_eq!(
            fixed(
                "<div style=\"display:table\"><span style=\"display:table-caption\">Cap</span></div>"
            ),
            "<div style=\"display:table\"><div style=\"display:table-row\"><div style=\"display:table-cell\"><span style=\"display:block\">Cap</span></div></div></div>"
        );
    }

    #[test]
    fn display_contents_is_dropped() {
        assert_eq!(
            fixed("<div style=\"display:contents;color:red\"> hi <div>b</div></div>"),
            "<div style=\"color:red\"> hi <div>b</div></div>"
        );
    }

    #[test]
    fn legacy_alignment_is_translated() {
        assert_eq!(
            fixed(
                "<table align=\"center\" width=\"600\"><tbody><tr><td align=\"CENTER\">a</td></tr></tbody></table>"
            ),
            "<table width=\"600\" style=\"margin-left:auto;margin-right:auto\"><tbody><tr><td align=\"center\">a</td></tr></tbody></table>"
        );
        assert_eq!(
            fixed("<table align=\"Center\" style=\"color:red;\"></table>"),
            "<table style=\"color:red;margin-left:auto;margin-right:auto\"></table>"
        );
        assert_eq!(
            fixed("<div align=\" Center \"><p align=\"bogus\">x</p></div>"),
            "<div align=\"center\"><p>x</p></div>"
        );
    }

    #[test]
    fn a_link_without_address_becomes_plain_text() {
        assert_eq!(
            fixed("<a title=\"private note\" style=\"color:red\">text</a>"),
            "<span style=\"color:red\">text</span>"
        );
    }

    #[test]
    fn a_display_hidden_behind_a_string_or_a_bracket_is_still_read() {
        // Blitz reads the row here; missing it would leave the text hidden.
        assert_eq!(
            fixed("<div style=\"font-family:&quot;(&quot;;display:table-row\">text</div>"),
            "<div style=\"font-family:&quot;(&quot;;display:block\">text</div>"
        );
        assert_eq!(
            fixed("<div style=\"font-family:\\(;display:table-row\">text</div>"),
            "<div style=\"font-family:\\(;display:block\">text</div>"
        );
        // A parenthesis never closed takes the rest of the style with it,
        // for Blitz as for this module: no row here.
        let swallowed = "<div style=\"width:(;display:table-row\">text</div>";
        assert_eq!(fixed(swallowed), swallowed);
        // A bracket of another kind does not close it.
        let mixed = "<div style=\"width:(];display:table-row\">text</div>";
        assert_eq!(fixed(mixed), mixed);
    }

    #[test]
    fn a_doubtful_display_leaves_a_single_declaration() {
        // Blitz gives the last word to `!important`: say it once.
        assert_eq!(
            fixed("<p style=\"display:grid ! important;color:red;display:block\">x</p>"),
            "<p style=\"color:red;display:block\">x</p>"
        );
        // Values this module does not know are not left for Blitz to read.
        assert_eq!(
            fixed("<p style=\"display:inline grid;color:red\">x</p>"),
            "<p style=\"color:red\">x</p>"
        );
        let important = "<p style=\"display:flex ! important\">x</p>";
        assert_eq!(fixed(important), important);
    }

    #[test]
    fn a_computed_cell_width_is_dropped() {
        assert_eq!(
            fixed(
                "<table><tbody><tr><td style=\"width:calc(50% - 10px);color:red\">a</td>\
                 <td style=\"width:120px\">b</td></tr></tbody></table>"
            ),
            "<table><tbody><tr><td style=\"color:red\">a</td>\
             <td style=\"width:120px\">b</td></tr></tbody></table>"
        );
        assert_eq!(
            fixed("<div style=\"display:table-cell;width:min(10px, 5%)\">a</div>"),
            "<div style=\"display:table-cell\">a</div>"
        );
        // Anywhere else Blitz computes it.
        let block = "<div style=\"width:calc(50% - 10px)\">a</div>";
        assert_eq!(fixed(block), block);
    }

    #[test]
    fn spans_stay_countable() {
        assert_eq!(
            fixed(
                "<table><tbody><tr><td colspan=\"65535\">a</td><td colspan=\"65535\">b</td>\
                 <td colspan=\"2\" rowspan=\"99999\">c</td><td colspan=\"-3\">d</td>\
                 <td colspan=\"x\">e</td></tr><tr><td colspan=\"3\">f</td></tr></tbody></table>"
            ),
            "<table><tbody><tr><td colspan=\"1000\">a</td><td colspan=\"1\">b</td>\
             <td colspan=\"1\" rowspan=\"1000\">c</td><td>d</td>\
             <td>e</td></tr><tr><td colspan=\"3\">f</td></tr></tbody></table>"
        );
    }

    #[test]
    fn levels_too_deep_are_flattened_with_their_text() {
        let levels = limits::MAX_DEPTH + 3;
        let html = format!(
            "{}<p>one</p><p>two</p>tail{}",
            "<div>".repeat(levels),
            "</div>".repeat(levels)
        );
        let repaired = repair(&html);
        assert!(repaired.flattened);
        assert_eq!(repaired.elements, limits::MAX_DEPTH + 3);
        // The paragraphs are gone, a line break keeps their words apart.
        assert_eq!(
            repaired.html,
            format!(
                "{}one<br>two<br>tail<br>{}",
                "<div>".repeat(limits::MAX_DEPTH),
                "</div>".repeat(limits::MAX_DEPTH)
            )
        );
        // An inline element too deep leaves its text where it was.
        let html = format!(
            "{}a<b>b</b>c{}",
            "<div>".repeat(limits::MAX_DEPTH),
            "</div>".repeat(limits::MAX_DEPTH)
        );
        assert!(repair(&html).html.contains("<div>abc</div>"));
        // A grid counts for more than one level.
        let grids = "<div style=\"display:grid\">".repeat(limits::MAX_DEPTH);
        let kept = repair(&grids).html.matches("<div").count();
        assert_eq!(kept, limits::MAX_DEPTH / limits::GRID_DEPTH_COST);
    }

    #[test]
    fn the_text_laid_out_in_one_piece_is_measured() {
        let run = |html: &str| repair(html).longest_run;
        assert_eq!(run("<p>abcd</p><p>ab</p>"), 4);
        // Inline elements and line breaks do not cut a paragraph.
        assert_eq!(run("<p>ab<b>cd</b><br>ef<span>gh</span></p>"), 8);
        // A block cuts the text of the block around it...
        assert_eq!(run("<div>abc<p>de</p>fgh</div>"), 3);
        // ... but not the text of an inline element around it.
        assert_eq!(run("<span>abc<p>de</p>fgh</span>"), 6);
        // A box in a paragraph has its own text and the paragraph goes on.
        assert_eq!(
            run("<p>abc<span style=\"display:inline-block\">defgh</span>ij</p>"),
            5
        );
        assert_eq!(
            run("<p>abc<span style=\"display:inline-block\">d</span>ijk</p>"),
            6
        );
        // A block made inline joins the paragraph.
        assert_eq!(run("<p>abc</p><div style=\"display:inline\">de</div>fg"), 4);
        let counted = repair("<p>ab<b>cd</b></p><br>");
        assert_eq!((counted.elements, counted.text_bytes), (3, 4));
    }

    #[test]
    fn a_closing_tag_of_another_element_costs_nothing() {
        // Not what the sanitizer writes, but nothing here may depend on it:
        // every closing tag is looked up once, whatever is open.
        let html = format!("{}{}text", "<div>".repeat(50_000), "</b>".repeat(50_000));
        let started = std::time::Instant::now();
        assert!(repair(&html).html.contains("text"));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn broken_markup_does_not_lose_text() {
        assert_eq!(fixed("a</b>b<i>c"), "ab<i>c</i>");
        assert_eq!(fixed("<p>one<b>two</p>three"), "<p>one<b>two</b></p>three");
        assert_eq!(fixed("x<"), "x");
    }
}

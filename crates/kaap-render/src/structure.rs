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

/// Elements that never have content nor a closing tag.
const VOID_TAGS: &[&str] = &["br", "hr", "img", "col"];

/// Tags whose native display Blitz relies on to build a table.
const TABLE_TAGS: &[&str] = &[
    "table", "thead", "tbody", "tfoot", "tr", "td", "th", "col", "colgroup",
];

/// Values of the legacy `align` attribute that mean something.
const ALIGN_VALUES: &[&str] = &["left", "right", "center", "justify"];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    /// Escaped text, exactly as the sanitizer wrote it.
    Text(String),
    Element(Element),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Element {
    name: String,
    /// Attribute names with their escaped values.
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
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

/// Rewrites a sanitized fragment so Blitz lays out all of its text.
pub(crate) fn repair(html: &str) -> String {
    let nodes = parse(html);
    let fixed = fix_children(nodes, Role::Flow, "");
    let mut out = String::with_capacity(html.len());
    for node in &fixed {
        write_node(node, &mut out);
    }
    out
}

fn parse(html: &str) -> Vec<Node> {
    // Stack of open elements; the first entry collects the top-level nodes.
    let mut stack: Vec<Element> = vec![Element {
        name: String::new(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];
    let mut rest = html;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            push_text(&mut stack, rest);
            break;
        };
        push_text(&mut stack, &rest[..open]);
        let tag = &rest[open..];
        let len = tag_length(tag);
        let inner = tag[1..len].trim_end_matches('>');
        rest = &tag[len..];
        if let Some(name) = inner.strip_prefix('/') {
            close(&mut stack, name.trim());
        } else if let Some(element) = parse_open_tag(inner) {
            if VOID_TAGS.contains(&element.name.as_str()) {
                push_node(&mut stack, Node::Element(element));
            } else {
                stack.push(element);
            }
        }
    }
    while stack.len() > 1 {
        close_last(&mut stack);
    }
    stack.pop().map_or_default(|root| root.children)
}

fn push_node(stack: &mut [Element], node: Node) {
    if let Some(top) = stack.last_mut() {
        top.children.push(node);
    }
}

fn push_text(stack: &mut [Element], text: &str) {
    if !text.is_empty() {
        push_node(stack, Node::Text(text.to_string()));
    }
}

fn close_last(stack: &mut Vec<Element>) {
    if stack.len() > 1
        && let Some(done) = stack.pop()
    {
        push_node(stack, Node::Element(done));
    }
}

fn close(stack: &mut Vec<Element>, name: &str) {
    // A closing tag without its opening tag is ignored.
    if !stack.iter().skip(1).any(|open| open.name == name) {
        return;
    }
    while stack.len() > 1 {
        let matched = stack.last().is_some_and(|open| open.name == name);
        close_last(stack);
        if matched {
            break;
        }
    }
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
        if !key.is_empty() {
            attrs.push((key, value));
        }
        rest = rest.trim_start();
    }
    Some(Element {
        name: name.to_string(),
        attrs,
        children: Vec::new(),
    })
}

fn write_node(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(text),
        Node::Element(element) => {
            out.push('<');
            out.push_str(&element.name);
            for (key, value) in &element.attrs {
                out.push(' ');
                out.push_str(key);
                out.push_str("=\"");
                out.push_str(value);
                out.push('"');
            }
            out.push('>');
            if VOID_TAGS.contains(&element.name.as_str()) {
                return;
            }
            for child in &element.children {
                write_node(child, out);
            }
            out.push_str("</");
            out.push_str(&element.name);
            out.push('>');
        }
    }
}

impl Element {
    fn new(name: &str, style: &str, children: Vec<Node>) -> Self {
        let attrs = if style.is_empty() {
            Vec::new()
        } else {
            vec![("style".to_string(), style.to_string())]
        };
        Self {
            name: name.to_string(),
            attrs,
            children,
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
        declarations(self.attr("style").unwrap_or_default())
            .into_iter()
            .filter_map(|declaration| {
                let (name, value) = declaration.split_once(':')?;
                if !name.trim().eq_ignore_ascii_case("display") {
                    return None;
                }
                let value = value.to_ascii_lowercase();
                let keyword = value.split('!').next().unwrap_or_default().trim();
                is_display_keyword(keyword).then(|| keyword.to_string())
            })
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

/// Splits an inline style into declarations. A `;` inside parentheses, as in
/// `url(data:image/png;base64,...)`, does not end a declaration.
fn declarations(style: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    for (index, byte) in style.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b';' if depth == 0 => {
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

fn fix_element(mut element: Element, parent: Role) -> Element {
    settle_display(&mut element, parent);
    settle_alignment(&mut element);
    // A link without an address is not a link. Blitz prints the attributes
    // of such an element when it is clicked.
    if element.name == "a" && element.attr("href").is_none() {
        element.name = "span".to_string();
        element
            .attrs
            .retain(|(key, _)| matches!(key.as_str(), "style" | "dir" | "lang"));
    }
    let role = element.role();
    let children = std::mem::take(&mut element.children);
    element.children = fix_children(children, role, &element.name);
    element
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
fn wrap(run: Vec<Node>, parent: Role, parent_tag: &str) -> Node {
    let native = matches!(parent_tag, "table" | "thead" | "tbody" | "tfoot" | "tr");
    let cell = if native {
        Element::new("td", "", run)
    } else {
        Element::new("div", "display:table-cell", run)
    };
    if parent == Role::Row {
        return Node::Element(cell);
    }
    let row = if native {
        Element::new("tr", "", vec![Node::Element(cell)])
    } else {
        Element::new("div", "display:table-row", vec![Node::Element(cell)])
    };
    Node::Element(row)
}

fn fix_children(children: Vec<Node>, parent: Role, parent_tag: &str) -> Vec<Node> {
    let in_table = matches!(parent, Role::Table | Role::RowGroup | Role::Row);
    let mut fixed: Vec<Node> = Vec::with_capacity(children.len());
    // Consecutive nodes that do not fit in the table part, waiting for a cell.
    let mut run: Vec<Node> = Vec::new();
    let flush = |run: &mut Vec<Node>, fixed: &mut Vec<Node>| {
        while matches!(run.last(), Some(Node::Text(text)) if is_blank(text)) {
            run.pop();
        }
        if !run.is_empty() {
            fixed.push(wrap(std::mem::take(run), parent, parent_tag));
        }
    };

    for child in children {
        match child {
            Node::Text(text) => {
                if !in_table {
                    fixed.push(Node::Text(text));
                } else if !is_blank(&text) || !run.is_empty() {
                    // Blank text between table parts means nothing. Real text
                    // gets a cell of its own, or Blitz would not draw it.
                    run.push(Node::Text(text));
                }
            }
            Node::Element(element) if element.name == "table" => {
                // A caption is ignored by the table layout of Blitz: it is
                // shown above the table instead.
                let (table, captions) = hoist_captions(element);
                let mut nodes: Vec<Node> = captions
                    .into_iter()
                    .map(|caption| Node::Element(fix_element(caption, Role::Flow)))
                    .collect();
                let table = fix_element(table, parent);
                let fits_here = !in_table || fits(table.role(), parent);
                nodes.push(Node::Element(table));
                if fits_here {
                    flush(&mut run, &mut fixed);
                    fixed.extend(nodes);
                } else {
                    run.extend(nodes);
                }
            }
            Node::Element(element) => {
                let element = fix_element(element, parent);
                if !in_table || fits(element.role(), parent) {
                    flush(&mut run, &mut fixed);
                    fixed.push(Node::Element(element));
                } else {
                    run.push(Node::Element(element));
                }
            }
        }
    }
    flush(&mut run, &mut fixed);
    fixed
}

/// Takes the captions out of a table and turns them into centered blocks.
fn hoist_captions(mut table: Element) -> (Element, Vec<Element>) {
    let mut captions = Vec::new();
    let mut kept = Vec::with_capacity(table.children.len());
    for child in std::mem::take(&mut table.children) {
        match child {
            Node::Element(mut caption) if caption.name == "caption" => {
                caption.name = "div".to_string();
                caption.set_display(None);
                if !caption
                    .attr("style")
                    .is_some_and(|style| style.to_ascii_lowercase().contains("text-align"))
                {
                    caption.add_declaration("text-align:center");
                }
                captions.push(caption);
            }
            other => kept.push(other),
        }
    }
    table.children = kept;
    (table, captions)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(repair(html), html);
        }
    }

    #[test]
    fn rows_and_groups_outside_a_table_become_blocks() {
        assert_eq!(
            repair("<div style=\"display:table-row\"> hello <span>x</span></div>"),
            "<div style=\"display:block\"> hello <span>x</span></div>"
        );
        assert_eq!(
            repair("<p style=\"color:red;display:table-header-group\">top</p>"),
            "<p style=\"color:red;display:block\">top</p>"
        );
        assert_eq!(
            repair("<div style=\"display:table-column\">kept</div>"),
            "<div style=\"display:block\">kept</div>"
        );
    }

    #[test]
    fn table_parts_keep_their_native_display() {
        // A table turned into a block leaves its rows without a table.
        assert_eq!(
            repair(
                "<table style=\"display:block;width:100%\"><tbody><tr><td style=\"display:inline-block\">a</td></tr></tbody></table>"
            ),
            "<table style=\"width:100%\"><tbody><tr><td>a</td></tr></tbody></table>"
        );
        // Hidden parts stay hidden.
        let hidden = "<table><tbody><tr style=\"display:none\"><td>a</td></tr></tbody></table>";
        assert_eq!(repair(hidden), hidden);
    }

    #[test]
    fn text_and_blocks_lost_in_a_table_get_a_cell() {
        assert_eq!(
            repair(
                "<div style=\"display:table\"> hello <div style=\"display:table-cell\">c</div> </div>"
            ),
            concat!(
                "<div style=\"display:table\">",
                "<div style=\"display:table-row\"><div style=\"display:table-cell\"> hello <div style=\"display:table-cell\">c</div></div></div>",
                "</div>"
            )
        );
        assert_eq!(
            repair("<table><tbody><tr>stray<td>a</td><div>block</div></tr></tbody></table>"),
            "<table><tbody><tr><td>stray</td><td>a</td><td><div>block</div></td></tr></tbody></table>"
        );
        assert_eq!(
            repair("<table><tbody>words<tr><td>a</td></tr></tbody></table>"),
            "<table><tbody><tr><td>words</td></tr><tr><td>a</td></tr></tbody></table>"
        );
        // Blank text between table parts is dropped, never real text.
        assert_eq!(
            repair("<table> <tbody> <tr> <td> a b </td> </tr> </tbody> </table>"),
            "<table><tbody><tr><td> a b </td></tr></tbody></table>"
        );
    }

    #[test]
    fn captions_are_shown_above_their_table() {
        assert_eq!(
            repair("<table><caption>Totals</caption><tbody><tr><td>1</td></tr></tbody></table>"),
            "<div style=\"text-align:center\">Totals</div><table><tbody><tr><td>1</td></tr></tbody></table>"
        );
        assert_eq!(
            repair(
                "<div style=\"display:table\"><span style=\"display:table-caption\">Cap</span></div>"
            ),
            "<div style=\"display:table\"><div style=\"display:table-row\"><div style=\"display:table-cell\"><span style=\"display:block\">Cap</span></div></div></div>"
        );
    }

    #[test]
    fn display_contents_is_dropped() {
        assert_eq!(
            repair("<div style=\"display:contents;color:red\"> hi <div>b</div></div>"),
            "<div style=\"color:red\"> hi <div>b</div></div>"
        );
    }

    #[test]
    fn legacy_alignment_is_translated() {
        assert_eq!(
            repair(
                "<table align=\"center\" width=\"600\"><tbody><tr><td align=\"CENTER\">a</td></tr></tbody></table>"
            ),
            "<table width=\"600\" style=\"margin-left:auto;margin-right:auto\"><tbody><tr><td align=\"center\">a</td></tr></tbody></table>"
        );
        assert_eq!(
            repair("<table align=\"Center\" style=\"color:red;\"></table>"),
            "<table style=\"color:red;margin-left:auto;margin-right:auto\"></table>"
        );
        assert_eq!(
            repair("<div align=\" Center \"><p align=\"bogus\">x</p></div>"),
            "<div align=\"center\"><p>x</p></div>"
        );
    }

    #[test]
    fn a_link_without_address_becomes_plain_text() {
        assert_eq!(
            repair("<a title=\"private note\" style=\"color:red\">text</a>"),
            "<span style=\"color:red\">text</span>"
        );
    }

    #[test]
    fn broken_markup_does_not_lose_text() {
        assert_eq!(repair("a</b>b<i>c"), "ab<i>c</i>");
        assert_eq!(repair("<p>one<b>two</p>three"), "<p>one<b>two</b></p>three");
        assert_eq!(repair("x<"), "x");
    }
}

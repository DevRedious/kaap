//! Measures what the HTML parser builds from a fragment, without keeping it.
//!
//! The number of tags written in a fragment says little about the document
//! a parser builds from it. HTML asks parsers to reopen the formatting
//! elements (`<b>`, `<font>`...) left open by a block that closes: a
//! thousand unclosed `<b>` followed by a thousand paragraphs make a million
//! elements, from 27 kilobytes. The only reliable count is the one the
//! parser makes.
//!
//! This module runs the parser of the sanitizer on a sink that counts and
//! keeps nothing but the depth of each node. The fragment is fed in small
//! pieces, so the measure stops soon after a limit is passed.

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{Attribute, ExpandedName, ParseOpts, QualName, local_name, ns, parse_fragment};

use crate::limits;

/// Bytes given to the parser between two looks at the counters.
const PIECE: usize = 32;

/// Elements the parser creates for itself whatever the fragment: the `<div>`
/// the fragment is read in, and the root it hangs the result on.
pub(crate) const OWN_ELEMENTS: usize = 2;

/// What the parser built from a fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shape {
    /// Number of elements, with the [`OWN_ELEMENTS`] of the parser.
    pub(crate) elements: usize,
    /// Deepest element, a grid counting for [`limits::GRID_DEPTH_COST`].
    pub(crate) depth: usize,
}

#[derive(Default)]
struct Tally {
    elements: Cell<usize>,
    depth: Cell<usize>,
}

/// A node as the measure sees it: a name, because the parser asks for it,
/// and a depth.
struct Probe {
    name: QualName,
    /// What the node adds to the depth of its parent.
    cost: usize,
    depth: Cell<usize>,
    attached: Cell<bool>,
}

struct Sink {
    document: Rc<Probe>,
    tally: Rc<Tally>,
}

fn probe(name: QualName, cost: usize) -> Rc<Probe> {
    Rc::new(Probe {
        name,
        cost,
        depth: Cell::new(0),
        attached: Cell::new(false),
    })
}

fn nameless() -> QualName {
    QualName::new(None, ns!(), local_name!(""))
}

impl Sink {
    fn place(&self, node: &Probe, depth: usize) {
        node.depth.set(depth);
        node.attached.set(true);
        if depth > self.tally.depth.get() {
            self.tally.depth.set(depth);
        }
    }
}

impl TreeSink for Sink {
    type Handle = Rc<Probe>;
    type Output = ();
    type ElemName<'a> = ExpandedName<'a>;

    fn finish(self) -> Self::Output {}

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Self::Handle {
        Rc::clone(&self.document)
    }

    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        target.name.expanded()
    }

    fn create_element(
        &self,
        name: QualName,
        attrs: Vec<Attribute>,
        _flags: ElementFlags,
    ) -> Self::Handle {
        self.tally.elements.set(self.tally.elements.get() + 1);
        // Any style naming a grid counts as one: too careful is fine here.
        let grid = attrs.iter().any(|attr| {
            &*attr.name.local == "style" && attr.value.to_ascii_lowercase().contains("grid")
        });
        probe(name, if grid { limits::GRID_DEPTH_COST } else { 1 })
    }

    fn create_comment(&self, _text: StrTendril) -> Self::Handle {
        probe(nameless(), 0)
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> Self::Handle {
        probe(nameless(), 0)
    }

    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        if let NodeOrText::AppendNode(node) = child {
            self.place(&node, parent.depth.get() + node.cost);
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        if element.attached.get() {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        _name: StrTendril,
        _public_id: StrTendril,
        _system_id: StrTendril,
    ) {
    }

    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        Rc::clone(target)
    }

    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        Rc::ptr_eq(x, y)
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        if let NodeOrText::AppendNode(node) = new_node {
            let parent_depth = sibling.depth.get().saturating_sub(sibling.cost);
            self.place(&node, parent_depth + node.cost);
        }
    }

    fn add_attrs_if_missing(&self, _target: &Self::Handle, _attrs: Vec<Attribute>) {}

    fn remove_from_parent(&self, target: &Self::Handle) {
        target.attached.set(false);
    }

    // The children keep the depth they had: the parser moves them to an
    // element it has just created at the same level.
    fn reparent_children(&self, _node: &Self::Handle, _new_parent: &Self::Handle) {}
}

/// Measures the document the HTML parser builds from `html`, read as the
/// sanitizer and Blitz read it: as the content of a `<div>`.
///
/// Returns nothing as soon as the parser has built more than `max_elements`
/// elements or gone deeper than `max_depth`.
pub(crate) fn measure(html: &str, max_elements: usize, max_depth: usize) -> Option<Shape> {
    let tally = Rc::new(Tally::default());
    let sink = Sink {
        document: probe(nameless(), 0),
        tally: Rc::clone(&tally),
    };
    let mut parser = parse_fragment(
        sink,
        ParseOpts::default(),
        QualName::new(None, ns!(html), local_name!("div")),
        Vec::new(),
        false,
    );
    let within =
        |tally: &Tally| tally.elements.get() <= max_elements && tally.depth.get() <= max_depth;

    let mut start = 0;
    while start < html.len() {
        let mut end = (start + PIECE).min(html.len());
        while !html.is_char_boundary(end) {
            end += 1;
        }
        parser.process(StrTendril::from_slice(&html[start..end]));
        if !within(&tally) {
            return None;
        }
        start = end;
    }
    parser.finish();
    within(&tally).then(|| Shape {
        elements: tally.elements.get(),
        depth: tally.depth.get(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_LIMIT: usize = usize::MAX;

    #[test]
    fn a_plain_fragment_has_the_shape_it_shows() {
        // The root the parser adds counts for one level.
        let shape = measure("<div><p>a<b>b</b></p><p>c</p></div>", NO_LIMIT, NO_LIMIT);
        assert_eq!(
            shape,
            Some(Shape {
                elements: 4 + OWN_ELEMENTS,
                depth: 4
            })
        );
        assert_eq!(
            measure("just text", NO_LIMIT, NO_LIMIT),
            Some(Shape {
                elements: OWN_ELEMENTS,
                depth: 1
            })
        );
    }

    #[test]
    fn elements_the_parser_adds_are_counted() {
        // `tbody` and `tr` are never written here.
        let shape = measure("<table><td>a</td></table>", NO_LIMIT, NO_LIMIT);
        assert_eq!(
            shape,
            Some(Shape {
                elements: 4 + OWN_ELEMENTS,
                depth: 5
            })
        );
    }

    #[test]
    fn reopened_formatting_elements_are_counted() {
        // Thirty unclosed <b>, each with its own attribute, then thirty
        // paragraphs: the parser reopens every <b> in every paragraph.
        let opened: Vec<String> = (0..30)
            .map(|index| format!("<b title=\"{index}\">"))
            .collect();
        let mut html = format!("<div>{}</div>", opened.concat());
        html.push_str(&"<div>x</div>".repeat(30));
        let written = html.matches('<').count() / 2;
        let shape = measure(&html, NO_LIMIT, NO_LIMIT).map_or(0, |shape| shape.elements);
        assert!(
            shape > 30 * 30,
            "{shape} elements built from {written} written"
        );
        // The measure gives up instead of following the parser all the way.
        assert_eq!(measure(&html, 500, NO_LIMIT), None);
    }

    #[test]
    fn depth_is_limited_and_a_grid_weighs_more() {
        let nested = format!("{}x{}", "<div>".repeat(40), "</div>".repeat(40));
        assert_eq!(
            measure(&nested, NO_LIMIT, NO_LIMIT).map(|shape| shape.depth),
            Some(41)
        );
        assert_eq!(measure(&nested, NO_LIMIT, 40), None);
        let grids = format!(
            "{}x{}",
            "<div style=\"display:grid\">".repeat(10),
            "</div>".repeat(10)
        );
        assert_eq!(
            measure(&grids, NO_LIMIT, NO_LIMIT).map(|shape| shape.depth),
            Some(1 + 10 * limits::GRID_DEPTH_COST)
        );
    }

    #[test]
    fn text_cut_anywhere_is_read_whole() {
        let html = "<p>é漢字🙂</p>".repeat(50);
        assert_eq!(
            measure(&html, NO_LIMIT, NO_LIMIT).map(|shape| shape.elements),
            Some(50 + OWN_ELEMENTS)
        );
    }
}

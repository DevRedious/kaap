//! Builds the component gallery without a window and checks its DOM: accessible
//! names, focusability, and keyboard behavior, within what Blitz implements.
//!
//! Nothing here opens a profile, a keyring, or the network.

#[path = "../examples/gallery_view/mod.rs"]
mod gallery_view;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use blitz_dom::{Document, LocalName};
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_ui::ThemeRoot;
use kaap_ui::components::{Button, ButtonVariant};
use kaap_ui::theme::{ThemeChoice, ThemeMode, Token};
use keyboard_types::{Code, Key, Location, Modifiers};

use crate::gallery_view::Gallery;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn build(vdom: VirtualDom) -> DioxusDocument {
    let config = DocumentConfig {
        viewport: Some(Viewport::new(1440, 900, 1.0, ColorScheme::Dark)),
        net_provider: Some(Arc::new(LocalOnlyNetProvider::default())),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let mut doc = DioxusDocument::new(vdom, config);
    doc.initial_build();
    doc.inner.resolve(0.0);
    doc
}

#[component]
fn GalleryApp(theme: ThemeChoice) -> Element {
    rsx! {
        Gallery { theme: theme }
    }
}

fn gallery(theme: ThemeChoice) -> DioxusDocument {
    build(VirtualDom::new_with_props(
        GalleryApp,
        GalleryAppProps { theme },
    ))
}

fn attr(doc: &DioxusDocument, node_id: usize, name: &str) -> Option<String> {
    doc.inner
        .get_node(node_id)?
        .element_data()?
        .attr(LocalName::from(name))
        .map(str::to_string)
}

fn has_class(doc: &DioxusDocument, node_id: usize, class: &str) -> bool {
    attr(doc, node_id, "class")
        .is_some_and(|classes| classes.split_whitespace().any(|item| item == class))
}

fn select(doc: &DioxusDocument, selector: &str) -> Result<Vec<usize>, String> {
    doc.inner
        .query_selector_all(selector)
        .map(|ids| ids.to_vec())
        .map_err(|_| format!("invalid selector {selector}"))
}

fn key_down(key: Key, code: Code, text: Option<&str>) -> UiEvent {
    UiEvent::KeyDown(BlitzKeyEvent {
        key,
        code,
        modifiers: Modifiers::empty(),
        location: Location::Standard,
        is_auto_repeating: false,
        is_composing: false,
        state: KeyState::Pressed,
        text: text.map(Into::into),
    })
}

#[test]
fn gallery_builds_and_carries_the_chosen_theme() -> TestResult {
    for theme in ThemeChoice::ALL {
        let doc = gallery(theme);
        let roots = select(&doc, ".kaap-root")?;
        assert_eq!(roots.len(), 1);
        assert_eq!(
            attr(&doc, roots[0], "data-theme").as_deref(),
            Some(theme.id())
        );
        assert!(select(&doc, "button")?.len() > 60, "{theme:?}");
    }
    Ok(())
}

#[test]
fn every_button_has_a_text_name_and_every_input_a_label() -> TestResult {
    let doc = gallery(ThemeChoice::Dark);
    for id in select(&doc, "button")? {
        let node = doc.inner.get_node(id).ok_or("missing button node")?;
        assert!(
            !node.text_content().trim().is_empty(),
            "button without text: class {:?}",
            attr(&doc, id, "class")
        );
    }
    let inputs = select(&doc, "input")?;
    assert_ne!(inputs.len(), 0);
    for id in inputs {
        let label = attr(&doc, id, "aria-label").unwrap_or_default();
        assert!(!label.trim().is_empty(), "input without a label");
    }
    Ok(())
}

#[test]
fn enabled_controls_are_focusable_and_disabled_ones_are_not() -> TestResult {
    let doc = gallery(ThemeChoice::Dark);
    let mut enabled = 0;
    for id in select(&doc, "button, input")? {
        let node = doc.inner.get_node(id).ok_or("missing control node")?;
        assert!(
            !has_class(&doc, id, "is-disabled"),
            "{:?}",
            attr(&doc, id, "class")
        );
        assert!(node.is_focussable(), "{:?}", attr(&doc, id, "class"));
        enabled += 1;
    }
    assert!(enabled > 60);

    // Blitz keeps every `button` and `input` focusable, so disabled controls are
    // rendered with another tag and leave the Tab order.
    let disabled = select(&doc, ".is-disabled")?;
    assert!(disabled.len() >= 10);
    for id in disabled {
        let node = doc.inner.get_node(id).ok_or("missing disabled node")?;
        assert!(!node.is_focussable(), "{:?}", attr(&doc, id, "class"));
    }
    Ok(())
}

#[test]
fn tab_moves_focus_to_the_next_enabled_control() -> TestResult {
    let mut doc = gallery(ThemeChoice::Dark);
    let controls = select(&doc, "button, input")?;
    let first = *controls.first().ok_or("no control")?;

    assert!(doc.inner.set_focus_to(first));
    let mut visited = vec![first];
    for _ in 0..6 {
        doc.handle_ui_event(key_down(Key::Tab, Code::Tab, None));
        visited.push(doc.inner.get_focussed_node_id().ok_or("focus was lost")?);
    }

    assert_eq!(visited, controls[..7].to_vec());
    Ok(())
}

static PRESSES: AtomicUsize = AtomicUsize::new(0);

#[component]
fn PressApp() -> Element {
    rsx! {
        ThemeRoot {
            Button { label: "Enabled", onpress: move |()| { PRESSES.fetch_add(1, Ordering::SeqCst); } }
            Button {
                label: "Disabled",
                variant: ButtonVariant::Secondary,
                disabled: true,
                onpress: move |()| { PRESSES.fetch_add(100, Ordering::SeqCst); },
            }
        }
    }
}

#[test]
fn enter_and_space_activate_the_focused_button_only_when_enabled() -> TestResult {
    let mut doc = build(VirtualDom::new(PressApp));
    let buttons = select(&doc, "button")?;
    assert_eq!(buttons.len(), 1);
    assert_eq!(select(&doc, ".k-btn.is-disabled")?.len(), 1);

    assert!(doc.inner.set_focus_to(buttons[0]));
    doc.handle_ui_event(key_down(Key::Enter, Code::Enter, None));
    assert_eq!(PRESSES.load(Ordering::SeqCst), 1);
    doc.handle_ui_event(key_down(
        Key::Character(" ".to_string()),
        Code::Space,
        Some(" "),
    ));
    assert_eq!(PRESSES.load(Ordering::SeqCst), 2);
    doc.handle_ui_event(key_down(
        Key::Character("a".to_string()),
        Code::KeyA,
        Some("a"),
    ));
    assert_eq!(PRESSES.load(Ordering::SeqCst), 2);

    // Tab leaves the only enabled button and never lands on the disabled one.
    doc.handle_ui_event(key_down(Key::Tab, Code::Tab, None));
    doc.handle_ui_event(key_down(Key::Enter, Code::Enter, None));
    assert!(PRESSES.load(Ordering::SeqCst) < 100);
    Ok(())
}

fn pixel(doc: &DioxusDocument, x: u32, y: u32) -> [u8; 3] {
    const SIZE: u32 = 120;
    let buffer = anyrender::render_to_buffer::<anyrender_vello_cpu::VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &doc.inner, 1.0, SIZE, SIZE),
        SIZE,
        SIZE,
    );
    let offset = ((y * SIZE + x) * 4) as usize;
    [buffer[offset], buffer[offset + 1], buffer[offset + 2]]
}

fn rgb(mode: ThemeMode, token: Token) -> [u8; 3] {
    let color = mode.color(token);
    [color.r, color.g, color.b]
}

#[test]
fn hovering_a_button_transitions_to_the_hover_token() {
    let mut doc = build(VirtualDom::new(PressApp));
    let accent = rgb(ThemeMode::Dark, Token::AccentDefault);
    let hover = rgb(ThemeMode::Dark, Token::AccentHover);
    assert_eq!(pixel(&doc, 14, 6), accent);

    doc.inner.set_hover_to(20.0, 20.0);
    doc.inner.resolve(0.0);
    doc.inner.resolve(0.06);
    let midway = pixel(&doc, 14, 6);
    doc.inner.resolve(1.0);
    let settled = pixel(&doc, 14, 6);

    // The background fades: halfway through it is neither the start nor the end color.
    assert_ne!(midway, accent);
    assert_ne!(midway, hover);
    assert_eq!(settled, hover);
}

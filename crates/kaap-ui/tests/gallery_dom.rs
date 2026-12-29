//! Builds the component gallery without a window and checks its DOM: accessible
//! names, focusability, and keyboard behavior, within what Blitz implements.
//!
//! Nothing here opens a profile, a keyring, or the network.

#[path = "../examples/gallery_view/mod.rs"]
mod gallery_view;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use blitz_dom::{Document, LocalName};
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use kaap_render::LocalOnlyNetProvider;
use kaap_ui::ThemeRoot;
use kaap_ui::components::{Button, ButtonVariant, ForcedState, Switch, TextField};
use kaap_ui::theme::{Color, ThemeChoice, ThemeMode, Token};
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
    key_down_with(key, code, text, Modifiers::empty())
}

/// Control, Super and Meta together: the shortcut modifier on every platform
/// (Blitz reads Control, or Super on macOS).
fn shortcut(letter: &str, code: Code) -> UiEvent {
    key_down_with(
        Key::Character(letter.to_string()),
        code,
        None,
        Modifiers::CONTROL | Modifiers::SUPER | Modifiers::META,
    )
}

fn key_down_with(key: Key, code: Code, text: Option<&str>, modifiers: Modifiers) -> UiEvent {
    UiEvent::KeyDown(BlitzKeyEvent {
        key,
        code,
        modifiers,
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

const FRAME: u32 = 400;

/// `blitz-paint` keeps its layer accounting in process-wide counters, so two
/// tests must not paint at the same time.
static PAINT: Mutex<()> = Mutex::new(());

/// Paints the top-left 400 by 400 pixels of the document at scale 1.
fn frame(doc: &DioxusDocument) -> Vec<u8> {
    let _guard = PAINT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    anyrender::render_to_buffer::<anyrender_vello_cpu::VelloCpuImageRenderer, _>(
        |scene| blitz_paint::paint_scene(scene, &doc.inner, 1.0, FRAME, FRAME),
        FRAME,
        FRAME,
    )
}

fn pixel_of(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let offset = ((y * FRAME + x) * 4) as usize;
    [frame[offset], frame[offset + 1], frame[offset + 2]]
}

fn pixel(doc: &DioxusDocument, x: u32, y: u32) -> [u8; 3] {
    pixel_of(&frame(doc), x, y)
}

/// Tells whether two colors match within the rounding of anti-aliased edges.
fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(left, right)| left.abs_diff(right) <= 3)
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let color = |rgb: [u8; 3]| Color {
        r: rgb[0],
        g: rgb[1],
        b: rgb[2],
    };
    color(a).contrast_ratio(color(b))
}

/// Top-left corner of a node in document coordinates.
fn origin(doc: &DioxusDocument, node_id: usize) -> Result<(u32, u32), String> {
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut current = Some(node_id);
    while let Some(id) = current {
        let node = doc.inner.get_node(id).ok_or("missing node")?;
        x += node.final_layout.location.x;
        y += node.final_layout.location.y;
        current = node.parent;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "laid out positions are small positive pixel values"
    )]
    Ok((x.round() as u32, y.round() as u32))
}

/// Lets Dioxus apply pending state changes, then lays the document out again.
fn settle(doc: &mut DioxusDocument) {
    while doc.poll(None) {}
    doc.inner.resolve(10.0);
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

// ---- Secret field ---------------------------------------------------------

static TYPED_A: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TYPED_B: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Clone, Props)]
struct SecretAppProps {
    initial: String,
    log: &'static Mutex<Vec<String>>,
    #[props(default)]
    theme: ThemeChoice,
}

impl PartialEq for SecretAppProps {
    fn eq(&self, other: &Self) -> bool {
        self.initial == other.initial
            && self.theme == other.theme
            && std::ptr::eq(self.log, other.log)
    }
}

#[allow(
    non_snake_case,
    clippy::needless_pass_by_value,
    reason = "a Dioxus component takes its props by value"
)]
fn SecretApp(props: SecretAppProps) -> Element {
    let mut value = use_signal(|| props.initial.clone());
    let log = props.log;
    rsx! {
        ThemeRoot { theme: props.theme,
            div { style: "width: 320px; padding: 24px;",
                TextField {
                    label: "Label",
                    value: value(),
                    secret: true,
                    oninput: move |typed: String| {
                        if let Ok(mut entries) = log.lock() {
                            entries.push(typed.clone());
                        }
                        value.set(typed);
                    },
                }
            }
        }
    }
}

fn secret_doc(initial: &str, log: &'static Mutex<Vec<String>>) -> DioxusDocument {
    themed_secret_doc(initial, log, ThemeChoice::Dark)
}

fn themed_secret_doc(
    initial: &str,
    log: &'static Mutex<Vec<String>>,
    theme: ThemeChoice,
) -> DioxusDocument {
    build(VirtualDom::new_with_props(
        SecretApp,
        SecretAppProps {
            initial: initial.to_string(),
            log,
            theme,
        },
    ))
}

fn last_typed(log: &Mutex<Vec<String>>) -> Result<Option<String>, String> {
    Ok(log.lock().map_err(|err| err.to_string())?.last().cloned())
}

/// The secret must be in no text node, so in nothing Blitz hands to the text
/// painter or to the accessibility tree (which only reads text nodes).
fn assert_not_in_text(doc: &DioxusDocument, secret: &str) {
    let text = doc.inner.root_node().text_content();
    assert!(!text.contains(secret), "secret found in a text node");
}

#[test]
fn two_secrets_of_the_same_length_render_the_same_pixels() -> TestResult {
    // Same number of characters, very different glyph widths.
    let narrow = "il1.il1.il1.";
    let wide = "WM@WM@WM@WM@";
    assert_eq!(narrow.chars().count(), wide.chars().count());
    let mut a = secret_doc(narrow, &TYPED_A);
    let mut b = secret_doc(wide, &TYPED_B);

    // At rest.
    let rest = frame(&a);
    assert_eq!(rest, frame(&b), "at rest");
    assert_not_in_text(&a, narrow);
    assert_not_in_text(&b, wide);

    // With the focus: the drawn caret appears, at the same place for both.
    let input_a = *select(&a, "input")?.first().ok_or("no input")?;
    let input_b = *select(&b, "input")?.first().ok_or("no input")?;
    assert!(a.inner.set_focus_to(input_a));
    assert!(b.inner.set_focus_to(input_b));
    settle(&mut a);
    settle(&mut b);
    let focused = frame(&a);
    assert_eq!(focused, frame(&b), "with the focus");
    assert_ne!(focused, rest, "the focus ring and the caret must show");

    // With everything selected: Blitz would paint the selection from the real
    // glyph widths if the text had a size.
    a.handle_ui_event(shortcut("a", Code::KeyA));
    b.handle_ui_event(shortcut("a", Code::KeyA));
    settle(&mut a);
    settle(&mut b);
    assert_eq!(frame(&a), focused, "selection must not show");
    assert_eq!(frame(&b), focused, "selection must not show");

    // While typing: a narrow and a wide character replace the selection.
    a.handle_ui_event(key_down(
        Key::Character("i".to_string()),
        Code::KeyI,
        Some("i"),
    ));
    b.handle_ui_event(key_down(
        Key::Character("W".to_string()),
        Code::KeyW,
        Some("W"),
    ));
    settle(&mut a);
    settle(&mut b);
    assert_eq!(last_typed(&TYPED_A)?.as_deref(), Some("i"));
    assert_eq!(last_typed(&TYPED_B)?.as_deref(), Some("W"));
    let one = frame(&a);
    assert_eq!(one, frame(&b), "after one character");
    assert_ne!(one, focused, "the dots must follow the typed length");

    a.handle_ui_event(key_down(
        Key::Character("l".to_string()),
        Code::KeyL,
        Some("l"),
    ));
    b.handle_ui_event(key_down(
        Key::Character("M".to_string()),
        Code::KeyM,
        Some("M"),
    ));
    settle(&mut a);
    settle(&mut b);
    assert_eq!(last_typed(&TYPED_A)?.as_deref(), Some("il"));
    assert_eq!(last_typed(&TYPED_B)?.as_deref(), Some("WM"));
    let two = frame(&a);
    assert_eq!(two, frame(&b), "after two characters");
    assert_ne!(two, one);
    assert_not_in_text(&a, "il");
    assert_not_in_text(&b, "WM");
    Ok(())
}

static TYPED_CUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[test]
fn a_secret_cannot_be_cut_or_copied_but_can_be_replaced() -> TestResult {
    let secret = "do-not-copy";
    let mut doc = secret_doc(secret, &TYPED_CUT);
    let input = *select(&doc, "input")?.first().ok_or("no input")?;
    assert!(doc.inner.set_focus_to(input));

    // Select all then cut: without the guard, Blitz would empty the field and
    // put the secret on the clipboard.
    doc.handle_ui_event(shortcut("a", Code::KeyA));
    doc.handle_ui_event(shortcut("x", Code::KeyX));
    doc.handle_ui_event(shortcut("c", Code::KeyC));
    settle(&mut doc);
    assert_eq!(
        last_typed(&TYPED_CUT)?,
        None,
        "cut must not change the field"
    );

    // Typing still replaces the selection.
    doc.handle_ui_event(key_down(
        Key::Character("n".to_string()),
        Code::KeyN,
        Some("n"),
    ));
    settle(&mut doc);
    assert_eq!(last_typed(&TYPED_CUT)?.as_deref(), Some("n"));
    Ok(())
}

// ---- Focus ring and pressed state ------------------------------------------

#[derive(Clone, PartialEq, Props)]
struct RingAppProps {
    theme: ThemeChoice,
}

#[allow(
    non_snake_case,
    clippy::needless_pass_by_value,
    reason = "a Dioxus component takes its props by value"
)]
fn RingApp(props: RingAppProps) -> Element {
    rsx! {
        ThemeRoot { theme: props.theme,
            div { style: "display: flex; flex-direction: column; align-items: flex-start; gap: 24px; padding: 24px;",
                Button { label: "Primary" }
                Button { label: "Secondary", variant: ButtonVariant::Secondary }
                Switch { label: "Setting", checked: true }
                Button { label: "Pressed", forced: ForcedState::Pressed }
                Button { label: "Hovered", forced: ForcedState::Hover }
                div { style: "width: 240px;",
                    TextField { label: "Label", value: "" }
                }
            }
        }
    }
}

#[test]
fn focus_ring_is_separated_from_the_control_and_contrasts_with_the_page() -> TestResult {
    for (theme, mode) in [
        (ThemeChoice::Dark, ThemeMode::Dark),
        (ThemeChoice::Light, ThemeMode::Light),
    ] {
        let mut doc = build(VirtualDom::new_with_props(RingApp, RingAppProps { theme }));
        let controls = select(&doc, "button")?;
        // Primary button, secondary button, switch.
        for (index, name) in ["primary", "secondary", "switch"].into_iter().enumerate() {
            let id = controls[index];
            assert!(doc.inner.set_focus_to(id));
            settle(&mut doc);
            let shot = frame(&doc);
            let (x, y) = origin(&doc, id)?;
            let middle = x + 20;

            let fill = pixel_of(&shot, middle, y + 3);
            let gap = pixel_of(&shot, middle, y - 1);
            let ring = pixel_of(&shot, middle, y - 3);
            let page = pixel_of(&shot, middle, y - 8);
            let label = format!("{name} ({})", mode.id());

            assert_eq!(page, rgb(mode, Token::BgApp), "{label}: page");
            let gap_token = rgb(mode, Token::FocusGap);
            let ring_token = rgb(mode, Token::AccentDefault);
            assert!(close(gap, gap_token), "{label}: gap {gap:?}");
            assert!(
                close(pixel_of(&shot, middle, y - 2), gap_token),
                "{label}: the gap must be 2 px wide"
            );
            assert!(close(ring, ring_token), "{label}: ring {ring:?}");
            assert!(
                close(pixel_of(&shot, middle, y - 4), ring_token),
                "{label}: the ring must be 2 px wide"
            );

            assert!(contrast(ring, page) >= 3.0, "{label}: ring on the page");
            assert!(
                contrast(gap, fill) >= 3.0 || contrast(ring, fill) >= 3.0,
                "{label}: the control must stand out from its ring (fill {fill:?})"
            );
        }
    }
    Ok(())
}

#[test]
fn focused_field_has_a_ring_that_contrasts_with_the_field_and_the_page() -> TestResult {
    for (theme, mode) in [
        (ThemeChoice::Dark, ThemeMode::Dark),
        (ThemeChoice::Light, ThemeMode::Light),
    ] {
        let mut doc = build(VirtualDom::new_with_props(RingApp, RingAppProps { theme }));
        let input = *select(&doc, "input")?.first().ok_or("no input")?;
        assert!(doc.inner.set_focus_to(input));
        settle(&mut doc);
        let shot = frame(&doc);
        let (x, y) = origin(&doc, input)?;
        let middle = x + 60;

        // A field is never accent-filled: its ring is a 2 px outline on its edge.
        let fill = pixel_of(&shot, middle, y + 8);
        let ring = pixel_of(&shot, middle, y - 1);
        let page = pixel_of(&shot, middle, y - 8);
        let accent = rgb(mode, Token::AccentDefault);
        assert!(close(ring, accent), "{}: ring {ring:?}", mode.id());
        assert!(
            close(pixel_of(&shot, middle, y - 2), accent),
            "{}",
            mode.id()
        );
        assert_eq!(page, rgb(mode, Token::BgApp), "{}", mode.id());
        assert!(contrast(ring, page) >= 3.0, "{}", mode.id());
        assert!(contrast(ring, fill) >= 3.0, "{}", mode.id());
    }
    Ok(())
}

#[test]
fn pressed_primary_button_differs_from_normal_and_hovered() -> TestResult {
    for (theme, mode) in [
        (ThemeChoice::Dark, ThemeMode::Dark),
        (ThemeChoice::Light, ThemeMode::Light),
    ] {
        let doc = build(VirtualDom::new_with_props(RingApp, RingAppProps { theme }));
        let shot = frame(&doc);
        let buttons = select(&doc, "button")?;
        let (normal_x, normal_y) = origin(&doc, buttons[0])?;
        let (pressed_x, pressed_y) = origin(&doc, buttons[3])?;
        let (hover_x, hover_y) = origin(&doc, buttons[4])?;

        // Top edge: the pressed state has a 2 px border in the text color.
        let edge = |x: u32, y: u32| pixel_of(&shot, x + 20, y + 1);
        // Fill, away from the label.
        let fill = |x: u32, y: u32| pixel_of(&shot, x + 8, y + 22);

        assert_eq!(fill(normal_x, normal_y), rgb(mode, Token::AccentDefault));
        assert_eq!(fill(pressed_x, pressed_y), rgb(mode, Token::AccentHover));
        assert_eq!(edge(pressed_x, pressed_y), rgb(mode, Token::TextOnAccent));
        assert_ne!(edge(pressed_x, pressed_y), edge(hover_x, hover_y));
        assert_ne!(edge(pressed_x, pressed_y), edge(normal_x, normal_y));
        assert!(
            contrast(edge(pressed_x, pressed_y), fill(pressed_x, pressed_y)) >= 3.0,
            "{}",
            mode.id()
        );
    }
    Ok(())
}

static TYPED_CARET: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[test]
fn secret_field_draws_its_own_dots_and_caret_and_hides_the_real_caret() -> TestResult {
    for (theme, mode) in [
        (ThemeChoice::Dark, ThemeMode::Dark),
        (ThemeChoice::Light, ThemeMode::Light),
    ] {
        let mut doc = themed_secret_doc("abcd", &TYPED_CARET, theme);
        let input = *select(&doc, "input")?.first().ok_or("no input")?;
        let (x, y) = origin(&doc, input)?;
        let ink = rgb(mode, Token::TextPrimary);
        let field = rgb(mode, Token::BgApp);
        // Text starts 15 px from the left edge, each dot advances by 10 px.
        let dot = |shot: &[u8], index: u32| pixel_of(shot, x + 15 + index * 10 + 3, y + 22);
        let caret = |shot: &[u8]| pixel_of(shot, x + 15 + 4 * 10, y + 22);

        let rest = frame(&doc);
        for index in 0..4 {
            assert!(close(dot(&rest, index), ink), "{} dot {index}", mode.id());
        }
        assert_eq!(dot(&rest, 4), field, "{}: no fifth dot", mode.id());
        assert_eq!(caret(&rest), field, "{}: no caret without focus", mode.id());

        assert!(doc.inner.set_focus_to(input));
        settle(&mut doc);
        let focused = frame(&doc);
        assert!(close(caret(&focused), ink), "{}: drawn caret", mode.id());

        // Blitz paints its own caret in black, 1.5 px wide, where the text starts
        // (15 px from the left). It must not show above or below the dot row.
        for dx in 12..20 {
            for dy in (6..17).chain(27..38) {
                assert_eq!(
                    pixel_of(&focused, x + dx, y + dy),
                    field,
                    "{}: stray pixel at {dx},{dy}",
                    mode.id()
                );
            }
        }
    }
    Ok(())
}

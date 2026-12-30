# 0014: Interface components, theme tokens and Blitz limits

- **Status**: Accepted
- **Date**: 2026-12-29

## Context and problem

The KAAP desktop interface is built from Figma mockups ([docs/design/mockups](../design/mockups/)) with Dioxus Native ([ADR-0002](0002-dioxus-native-ui.md)). Dioxus Native relies on Blitz, whose CSS and DOM support is partial. Building screens on a missing property would give a wrong interface with no compile error.

Three things must therefore be fixed before the screens: where the colors come from, how the components are written, and which Blitz limits apply to the locked version (`dioxus-native 0.7.10`, `blitz-dom 0.2.4`, `blitz-paint 0.2.1`, `stylo 0.8.0`, `taffy 0.9.2`).

## Decision

### Typed theme tokens, a single source

- The palette lives in `crates/kaap-ui/src/theme.rs` (`Token`, `ThemeMode`, `ThemeChoice`). The `--kaap-*` CSS properties and the `assets/brand/colors/kaap-tokens.css` and `kaap-tokens.json` files are generated from it (`cargo run -p kaap-ui --example export_tokens`). A test fails if the files diverge.
- Three theme choices: dark, light, system. The system choice relies on `@media (prefers-color-scheme)`, which Blitz evaluates from the theme of the window.
- The `components.css` sheet only uses tokens: a test refuses any hard-coded color and any unknown property.
- Every text and background pair used is declared in `CONTRAST_PAIRS`. A test checks that it reaches 7:1 in both themes. A disabled control also keeps 7:1 (`text-muted` on `bg-hover`).
- Tokens added to the brand palette: backgrounds and borders of the error and warning banners (values from the mockups), `bg-on-accent-tint` for the shortcut capsule (computed by compositing) and `focus-gap` for the gap of the focus ring.

### Components

- `kaap-ui` exposes presentation components: they receive values and emit callbacks. No access to storage, to the keyring or to the network.
- Each interactive state also exists as a class (`is-hover`, `is-pressed`, `is-focus`), which lets the gallery show all the states without a pointer.
- The gallery is a cargo example (`gallery`, windowed, and `gallery_snapshot`, rendered to PNG without a window), with neutral labels. It opens neither a profile nor a keyring.
- Phosphor icons (MIT), only the SVGs used are embedded.

### Blitz limits and workarounds

Each row was verified in the source code of the locked version, then by rendering or by test.

| Subject | Finding | Workaround |
|---|---|---|
| CSS grid | Supported (`taffy` with `grid`). A `1fr` column does not shrink below its content. A row left implicit takes the height of its content, even if the grid has a fixed height: the columns then stop before the bottom of the window. | `minmax(0, 1fr)` for the columns, and `grid-template-rows: minmax(0, 1fr)` for a grid that must fill its height. A test measures the three columns of the inbox with 0, 1 and 50 messages. |
| Ellipsis | `text-overflow` does not exist: a line that is too long is only cut. | `overflow: hidden` and shortening in Rust on a character budget (`ellipsize`). |
| Pseudo-classes | `:hover`, `:active`, `:focus` and `:checked` work. `:focus-visible`, `:focus-within`, `:disabled` and `:placeholder-shown` never match. | Focus ring on `:focus`, states by classes. |
| Focus events | Blitz emits neither `focus` nor `blur` to Dioxus. | The `input` field itself carries the border and the ring, the icons are placed around it. |
| Focusability | It is computed when the element is created, before Dioxus sets the attributes. `tabindex` and `disabled` therefore have no effect: only `button`, `input` and links are focusable, and they stay so. | A disabled control is rendered with another tag (`span`), which takes it out of the tab order. |
| Tabbing | `Tab` moves to the next control in document order. A control must already have the focus. `Shift+Tab` does not exist. | The `autofocus` feature of `dioxus-native` will give the initial focus with the screens. `Shift+Tab` remains a debt. |
| Keyboard activation | `Enter` and `Space` do not trigger a click on a button. | Each button-like component handles these two keys. |
| Placeholder text | The `placeholder` attribute is not drawn, and `pointer-events` does not exist. | The component draws its placeholder text under a transparent `input`, so that the click reaches the field. |
| Secret field | `type="password"` is not masked: the text is drawn in clear. The caret is drawn in black, and the selection follows the real width of the characters. `Ctrl+C` and `Ctrl+X` copy from any field, password included. | The real text is never given to the drawing: the field has a zero font size and line height and a transparent color, which also removes the caret and the selection of Blitz. The component draws one fixed-width dot per character and its own caret after the last dot. Copy and cut are cancelled, paste stays possible. The secret is in no text node. A test compares the pixels of two secrets of the same length, at rest, with the focus, with everything selected and during typing. |
| Field caret | The text caret is always black, whatever the color of the text. | A field being typed in takes a light background in both themes (`field-active-bg`, `field-active-text` and `field-active-muted` tokens), applied to the search field: the black caret is visible on it. The placeholder text, the magnifying glass and the shortcut capsule take `field-active-muted`, at 7:1 on this background. Since Blitz has no `:focus-within`, these elements follow the field in the document and a sibling selector (`:focus ~`) recolors them. A rendering test checks it in the dark theme. The other ordinary fields will follow with their screens. The secret field draws its own caret. |
| Field font | An `input` only receives the size, the line height and the color. The family and the weight are ignored. | None: the typed text uses the sans-serif font of the system. |
| Embedded fonts | `@font-face` is only loaded from a linked sheet, not from a `<style>`. The declared family is ignored, the font keeps its internal name. The format must be written `format("ttf")`. | Font sheet as a `<link>` with a `data:` URL, and one font stack per weight (`--kaap-font-sans-semibold`, etc.). |
| SVG | Inline SVG is rendered by `usvg`, with no link to the CSS: `currentColor` is not resolved. | Each icon is emitted twice, once per theme, with its color. The sheet shows the right one. |
| Focus ring | `outline` is drawn on the edge of the element, `outline-offset` is ignored. A shadow without blur is not drawn at all. An inset shadow with spread fills the whole element. An `input` and an element with `overflow: hidden` cut their own shadows. | Ring made of two outer shadows with a blur of 0.3 px: 2 px of `focus-gap`, then 2 px of accent. Fields and message rows, never filled with accent, keep a 2 px `outline`. The pressed state of the primary button uses a border. Rendering tests check the gap, the thickness and the 3:1 contrast. |
| Painting | `blitz-paint` keeps its layer counters in global variables: two simultaneous paints in the same process corrupt each other. | The tests paint under a lock. The application has a single rendering thread. |
| Transitions | Color transitions work. `prefers-reduced-motion` never matches, in either direction. | 120 ms transitions on colors only, removed under `prefers-reduced-motion: reduce` for the engines that handle it. |
| Accessibility | The AccessKit tree is built from the tag names and the text. `role` and `aria-*` are not read. | Native tags (`button`, `input`, `h1`, `section`), and hidden text (`k-sr-only`) in the controls without a visible label. ARIA attributes stay written for the future. |
| Event propagation | Blitz delivers the event to each ancestor in turn, and Dioxus bubbles it each time: a handler set on an ancestor runs once per intermediate ancestor. | The shortcut handler of the screen stops the propagation at its first call. Default actions (typing, Tab) are not affected. |
| Giving focus | No call gives the focus to an element (`onmounted` is not implemented). When the element that carries the focus disappears, the keyboard no longer responds. `autofocus` acts at each creation of the element: an element removed then put back takes the focus again. | `autofocus` feature of `dioxus-native`: the targeted element is remounted with `autofocus` when the view model asks for it. Each request is served only once, through mount keys held by the screen ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). A control is never disabled while it can carry the focus. |
| Click and focus | A click outside an input field removes the focus, including on a button. A key pressed without focus is delivered to the root element of the document, above the application: no Dioxus handler sees it. `Tab` does nothing either without focus. | The root of the screen requests the focus at each click (`RestoreFocus`). |
| Scrolling flex column | A child with `overflow: hidden` shrinks to the remaining space instead of overflowing: the area does not scroll. The scroll position of a reused container is kept. | `flex-shrink: 0` on the children, and container remounted when its content changes in nature. |
| Tables | No anonymous boxes: a misplaced table part loses its text, or has it written to standard output. `align="center"` on `table` centers the content, not the table. | Repair of the fragment in `kaap-render` ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |
| Scroll position | `overflow: auto` areas scroll, but the position is not reported back to Dioxus. | Paginated list rather than virtualized ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |
| `text-transform` | No effect. | Uppercase headings are written in uppercase. |
| Network and links | `launch_cfg` imposes a network provider that downloads everything and a navigation provider that opens links without showing them. | Window launch assembled in `kaap-desktop`, with a network lock and a link interceptor ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |

### Deviations on colors

- **Shortcut capsule in the light theme**: the specification asked for 20% of `text-on-accent` on the primary button. White text only reaches 5.3:1 on it. The tint is set to 8%, the strongest that keeps 7:1 (7.2:1), a validated value. The dark theme keeps the requested 16%.
- **`bg-hover` in the light theme**: `E2E5EA` instead of `EEF0F3`, which was identical to `bg-sidebar` and made the hover and the selection of a folder invisible.

## Alternatives considered

### Existing component library (Rust/UI, Dioxus components for the web)
- **Pros**: ready-made components, consistency with other projects.
- **Cons**: these libraries rely on Tailwind, on browser APIs or on JavaScript, absent from Blitz. The limits above (focus, placeholder text, SVG) require components written for Blitz anyway.

### CSS file as the source of the tokens
- **Pros**: readable by a design tool, no generation.
- **Cons**: no contrast test possible without rereading the CSS, and the colors of the icons must be known in Rust. The typed palette serves both needs.

### Native Blitz checkboxes and switches
- **Pros**: exact accessibility role for `input type="checkbox"`.
- **Cons**: their drawing is fixed by Blitz and follows neither the tokens nor the mockups.

### Icons as an icon font
- **Pros**: the color would follow the CSS, a single copy per icon.
- **Cons**: one more font to embed in full, whereas only a few dozen icons are used.

## Consequences

- The screens can rely on components whose every state is visible in the gallery, in both themes.
- Accepted debts: no `Shift+Tab`, system font in the input fields, approximate ellipsis, black caret in the ordinary fields, ARIA roles not passed to screen readers, reduced motion not detected. The initial focus will be handled with the `autofocus` feature of `dioxus-native`.
- In a secret field, the drawn caret stays after the last dot: the arrows move the real caret without this being visible. The value of the secret stays in the `value` attribute of the element in memory, as for any controlled field, but it is neither drawn nor exposed to the accessibility tree, which only reads text nodes.
- Each icon produces two SVG nodes. A long list will have to be virtualized or paginated.
- At each Dioxus or Blitz version upgrade, reread this table: several workarounds may be removable. The tests of `crates/kaap-ui/tests/gallery_dom.rs` signal behavior changes on focus, keyboard and hover.
- No new crate enters the lockfile: the off-window rendering tools (`dioxus-native-dom`, `blitz-paint`, `anyrender`, `anyrender_vello_cpu`, `png`, `keyboard-types`) were already in it, pulled by `dioxus-native`. They are only used by the examples and the tests of `kaap-ui`.

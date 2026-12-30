# KAAP, brand kit v1.0

KAAP = **Keep All Accounts Private**.

## Contents

| Folder | Contents |
|---|---|
| `icon/` | App icon. `kaap-icon-rich-*`: rich 240 px version (app, website). `*-64`: rich. `*-32` and `*-16`: pared-down version without the K, for small sizes. SVG and PNG, dark and light. |
| `wordmark/` | KAAP wordmark alone, horizontal lockup (envelope without K + KAAP), vertical lockup. SVG and PNG, dark and light. |
| `banners/` | `kaap-social-preview`: GitHub sharing image (1280 x 640). `kaap-readme-header-*`: README header (1600 x 400, PNG at x2). |
| `master/` | `kaap-k-master.svg`: the reference K (version C, rounded outer corners, pointed notches). |
| `colors/` | Color tokens in CSS (`kaap-tokens.css`) and JSON (`kaap-tokens.json`). Files generated from `crates/kaap-ui/src/theme.rs` (`cargo run -p kaap-ui --example export_tokens`), not to be edited by hand. Every text and background pair used by the interface reaches a 7:1 contrast. |
| `fonts/` | Atkinson Hyperlegible Next (400, 500, 600) and Mono (400, 500), under the OFL license. Latin subset. |

## Usage rules

- **Icon alone** (with the K): app, taskbar, favicon. Below 48 px, use the pared-down version.
- **Lockup**: always the envelope **without** the K next to the wordmark, to avoid a double K.
- **Tagline** "Keep All Accounts Private": discreet, under the logo, in the README or in the footer. Elsewhere, KAAP stands alone.
- **Colors**: dark first (anthracite #121417, never pure black), a single mint accent (#3DDC97 in dark, #1A9E68 in light).
- **README**: use the PNGs, not the SVGs (GitHub does not have the fonts).

## Sources

Figma file: KAAP Brand (Brand Board, Logo v1.0, Wordmark, Visuals boards).

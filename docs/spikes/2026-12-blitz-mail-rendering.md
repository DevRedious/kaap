# Technical spike: rendering HTML emails with Blitz

- **Date**: 2026-12-20
- **Environment**: Nobara Linux 43, KDE Plasma on Wayland (`WAYLAND_DISPLAY=wayland-1`), `rustc 1.100.1`.
- **Engine evaluated**: `DioxusLabs/blitz` (`0.3.0-beta.8`) with `mail-parser 1.0.6` (`MIT OR Apache-2.0`).
- **Reference**: Mozilla Firefox `161.0` in headless mode (`--headless --no-remote` with a disposable profile, `MOZ_CRASHREPORTER_DISABLE=1`) at `800px` wide.

## 1. Method and tooling

A standalone `mail-view` binary (Rust edition `2024`, with no JavaScript engine) was developed outside the KAAP repository to test the complete rendering chain on `.eml` files:

1. Extraction of the `text/html` part (or fallback to `text/plain` escaped as HTML) through `mail-parser`.
2. Resolution of the `cid:` references of inline MIME parts to `data:` URIs.
3. Default blocking of all network requests (`http://`, `https://`, external CSS, web fonts, tracking pixels) through a `NetProvider` allowing only `data:`, with a `--allow-remote` option to measure the complete rendering.
4. Off-screen rendering at `800px` wide through `blitz-paint` and `anyrender_vello_cpu` (`--screenshot`), together with the measurement of the memory peak (`VmHWM` in `/proc/self/status`), of the rendering time and a check of the AccessKit tree (`--check-a11y`).

On the same KDE Wayland machine, `cargo run -rp browser` (the Dioxus Native browser of the Blitz repository) compiles and starts without error.

## 2. Anonymized corpus and evaluation grid

The corpus is made of 12 `.eml` files covering the families of emails encountered in production, with no personal data and no captures kept in the repository. Visual scoring scale against headless Firefox (`800px`):

- `0`: unreadable;
- `1`: readable but broken (major element unusable or structure heavily degraded);
- `2`: small visual deviations that do not prevent reading;
- `3`: faithful to the Firefox reference.

Cases `01` to `09` come from a reconstruction without `cid:` parts: the absence of images in local mode without `--allow-remote` corresponds to the expected behavior and is not counted as an engine defect.

| Identifier | Type of email | Score | Time (local / remote) | RAM VmHWM (local / remote) | Visual finding and defects observed |
|---|---|---:|---:|---:|---|
| `01` | Multi-block consumer newsletter | **3/3** | 61 ms / 224 ms | 37.7 / 52.6 MiB | Nested tables, rounded buttons and colored blocks faithful. 14 remote requests blocked in local mode. |
| `02` | Promotional email (CTA button in `table-cell`) | **1/3** | 35 ms / 446 ms | 35.2 / 93.0 MiB | The main CTA button is crushed into a thin horizontal bar of `5px` (`display: table-cell; height: 5px` applied as a fixed height). |
| `03` | Dark-theme promotional email | **3/3** | 45 ms / 308 ms | 39.1 / 75.8 MiB | Radial gradients, drop shadows, background grid, numbered bullets and web fonts loaded faithfully in remote mode. |
| `04` | Multi-column editorial newsletter | **3/3** | 41 ms / 151 ms | 40.9 / 68.2 MiB | 3-column grid, rounded images, buttons and footer faithful (`2265 px` against `2256 px` under Firefox). |
| `05` | Event newsletter (4-column grid) | **3/3** | 74 ms / 252 ms | 48.1 / 154.3 MiB | Faithful with `from_html`: 4-column grid aligned, preheader hidden, webfont loaded. Minor deviation: one emoji displayed in monochrome. |
| `06` | SaaS product changelog | **2/3** | 52 ms / 399 ms | 45.5 / 145.7 MiB | Body, cards and bulleted lists faithful, but the header logo disappears under the effect of `@supports (mix-blend-mode: difference)` and of the partial support of `mix-blend-mode`. |
| `07` | Software forge notification | **3/3** | 48 ms / 281 ms | 34.2 / 38.0 MiB | Layout, text and links identical to Firefox. |
| `08` | Technical product announcement | **3/3** | 43 ms / 197 ms | 35.3 / 128.4 MiB | Code block and chart images faithful (`1939 px` identical), minor deviation on one emoji rendered in monochrome. |
| `09` | Long editorial newsletter (121 tables) | **2/3** | 39 ms / 345 ms | 51.7 / 97.1 MiB | Structure and content faithful, but the social icons of the footer (`table` in `display:inline;float:left`) are aligned to the left instead of being centered. |
| `10` | Synthetic `multipart/related` fixture (`cid:`) | **3/3** | 26 ms / 26 ms | 32.0 / 34.2 MiB | Dark blue logo at the top, light blue banner and small logo repeated in the signature rendered identically in local as in remote mode (`0` network request). |
| `11` | Raw Outlook email (MSO conditionals, media queries, pixel) | **3/3** | 33 ms / 243 ms | 34.5 / 68.7 MiB | Faithful (`1507 px` identical to Firefox), Outlook conditional comments cleanly ignored. In local mode, the 8 remote requests (CSS, images and tracking pixel) are all blocked. |
| `12` | Raw transactional credit note with attached PDF | **1/3** | 59 ms / 794 ms | 36.6 / 43.3 MiB | PDF attachment correctly detected outside the body, but broken rendering: `<td height="58" style="max-height:1px">` spacers crushed to 1 px removing all vertical margin of the cards, title not wrapping and overlapping the icon, separators rendered as centered segments instead of full width. |

Summary: **8 mails at 3/3**, **2 mails at 2/3**, **2 mails at 1/3**, **0 mail at 0/3**.

## 3. Performance and binary footprint

- **Off-screen rendering time** (layout, `paint_scene` and CPU rasterization):
  - local mode (network blocked): **26 ms to 74 ms** (median at **43.5 ms**);
  - remote mode (`--allow-remote`, including the HTTP loading of images/CSS): **26 ms to 794 ms**.
- **Memory consumption (`VmHWM` peak RSS)**:
  - local mode: **32.0 MiB to 51.7 MiB**;
  - remote mode: **34.2 MiB to 164.1 MiB** (peak during the decoding of high-resolution images on case `05`).
- **Size of the `mail-view` binary in release**:
  - default release profile (not stripped): **47 MiB**;
  - optimized release profile (`strip = true`, `lto = "thin"`): **36,942,144 bytes** (**36 MB** displayed by `ls -lh`, about **35.2 MiB**).

## 4. Technical pitfalls identified

### `HtmlDocument::from_markup` versus `HtmlDocument::from_html`

The `HtmlDocument::from_markup` method (used in the Blitz examples) inspects the beginning of the document and switches to the strict XML parser `xml5ever` as soon as it spots the `XHTML` substring in a `DOCTYPE`. Many `text/html` emails still declare `<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN"...>` without being valid XML. With `from_markup`, cases `05`, `06` and `12` displayed the `<style>` and `<title>` tags as visible text and broke their lists and tables. The direct call to `HtmlDocument::from_html` entirely fixes this behavior.

### Emulation of tables by CSS Grid

Blitz relies on Taffy which emulates `display: table` through CSS Grid ([taffy#467](https://github.com/DioxusLabs/taffy/issues/467), [blitz#256](https://github.com/DioxusLabs/blitz/issues/256)). Several deviations typical of email templates follow from it:

- `max-height: 1px` on a `<td>` having `height="58"` is ignored by Firefox (because `max-height` does not apply to table cells) but applied by CSS Grid, crushing the vertical margins (`12`);
- `height` on `display: table-cell` acts as a fixed height and not a minimal one (`02`);
- `border-collapse: collapse` assumes uniform borders copied from the first cell ([blitz#386](https://github.com/DioxusLabs/blitz/issues/386));
- borders set directly on `<tr>` are ignored;
- in a 3-column separator row (`32px | auto | 32px`) without a `width: 100%` cell in the same table, CSS Grid compresses the central column instead of stretching it (`12`).

### Substitution fonts (`fontique`)

On Linux, `fontconfig` maps `Arial` to `Liberation Sans` (`fc-match Arial`), which gives Firefox metrics identical to Windows. However, the inspection of `fontique` (`0.14.0`, `backend/fontconfig.rs`) shows that its search by family name stops as soon as the font returned by `fontconfig` has a name different from the one requested (`if family_name != name.name() { break; }`). Blitz therefore falls back to the generic `sans-serif` font (`Noto Sans`), which changes the line widths compared with Firefox.

### Color emojis and accessibility

- **Color emojis**: `vello`, `vello_cpu` and `glifo` support `COLR`/`CPAL` fonts (such as `Noto-COLRv1.ttf` present on Nobara) and `CBDT`/`sbix` bitmaps. Several emojis (`🎨`, `✅`) are displayed in color correctly, but others (`❤️`, `💰`, `✨`) appear as monochrome glyphs when `parley`/`fontique` finds a matching text glyph in a symbol font placed higher in the fallback chain. This behavior is tracked in [blitz#308](https://github.com/DioxusLabs/blitz/issues/308) and [parley#492](https://github.com/linebender/parley/issues/492).
- **Accessibility (AccessKit)**: the inspection of `blitz-dom/src/accessibility.rs` and the `--check-a11y` runs confirm that texts (`Role::TextRun` with `set_value`), links, headings, lists and tables are exposed to AT-SPI2 through `accesskit_xplat`. However, the bounding boxes (`set_bounds`) are not filled in, the non-empty `alt` attribute of images is not carried over into `set_label`, and nested tables generate many blank `TextRun` nodes (`631` `TextRun` of which `26` non-empty on `12`). This work is tracked in [blitz#262](https://github.com/DioxusLabs/blitz/issues/262).

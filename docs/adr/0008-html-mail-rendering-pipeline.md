# 0008: HTML email rendering pipeline (`kaap-render`)

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

Received HTML emails are untrusted documents, often generated with legacy templates (nested tables, non-compliant `DOCTYPE XHTML`, `mso-*` attributes, tracking pixels, remote web fonts). The Blitz spike ([spike report](../spikes/2026-12-blitz-mail-rendering.md)) highlighted several concrete pitfalls (XML sniffing by `from_markup`, crushed spacers, `table-cell` buttons, separators, substitution of Windows fonts to Linux) that require a strict pipeline isolated in the `kaap-render` crate.

## Decision

Every email goes through the following sequential pipeline in `kaap-render`, with no direct dependency on the `kaap-ui` interface:

1. **MIME extraction (`mail-parser`)**: retrieval of the `text/html` part, or safe conversion of `text/plain` into minimal HTML.
2. **`cid:` resolution**: replacement of the `cid:` references of inline parts by `data:` URIs.
3. **HTML and CSS sanitization**: removal of any active content and of any dangerous network reference.
4. **Blitz normalization**: targeted rewriting of the CSS/HTML patterns that break under Blitz.
5. **DOM construction**: exclusive call to `HtmlDocument::from_html` (never `HtmlDocument::from_markup`, which wrongly classifies `DOCTYPE XHTML 1.0` documents as XML through `xml5ever`).

### Sanitization (`ammonia` + `cssparser`)

- No JavaScript (`<script>`, `on*` handlers, `javascript:`/`data:text/html` URLs) and no active form (`<form>`, `<input>` submitted to the outside, `<iframe>`, `<object>`, `<embed>`).
- **Technical choice for `<style>` and `style="..."`**: the `ammonia` crate (`4.2.6`, `MIT OR Apache-2.0`) can keep the `style` attribute and filter its CSS properties by allow list through `filter_style_properties`. However, `ammonia` puts `"style"` in `clean_content_tags` by default and provides no sanitizer for the CSS content of a `<style>` tag.
- **Chosen solution**: use `ammonia` for the structural DOM cleaning and the `style="..."` attributes (with `filter_style_properties`), coupled with a dedicated extraction and filtering of the content of `<style>` tags through **`cssparser`** (already present in the Stylo dependency graph, `MPL-2.0` license) which removes `@import`, neutralizes any `url(...)` outside `data:image/` when the network is blocked and removes `mix-blend-mode` / `@supports (mix-blend-mode: ...)`.

### Network control, blocked images and links

- **Network blocked by default**: a local `NetProvider` (`LocalOnlyNetProvider`) only allows the `data:` scheme and immediately rejects any `http://`, `https://` or `file://` request (remote images, external stylesheets, web fonts, tracking pixels). The user can allow remote loading on a one-off basis per message or in a remembered way per sender.
- **Blocked images**: each blocked `<img>` keeps its declared dimensions (`width`/`height` or reserved ratio) and displays a neutral frame containing its `alt` text. A banner above the message indicates the number of blocked remote elements with an explicit "Show" action.
- **Links**: no link is preloaded or followed in the application; the click displays the real target URL (with detection of misleading or homograph links) before opening in the system browser.

### Embedded fallback fonts (`Arimo`, `Tinos`, `Cousine`)

`fontique` (`0.14.0` / `0.6.x`) interrupts its `fontconfig` font resolution as soon as the substituted name differs from the requested name, which replaces `Arial`/`Helvetica` with `Noto Sans` and shifts line breaks compared with Firefox. Web fonts being blocked by default, `kaap-render` embeds the **Arimo**, **Tinos** and **Cousine** fonts (**`Apache-2.0`** license) in `assets/fonts/` and registers them directly with the Blitz `FontContext` (`parley` / `fontique`) **without going through `fontconfig`**, complemented by a user stylesheet (`UserAgentStylesheet`):

- `Arial`, `Helvetica` -> `Arimo`
- `Times`, `Times New Roman`, `Georgia` -> `Tinos`
- `Courier`, `Courier New` -> `Cousine`

### Normalizer rules (by priority) and non-regression cases

Each rule is covered by a non-regression unit test on a minimal anonymized HTML fragment:

1. **Spacers (`td` with `height` + `max-height`, Stripe-like transactional template)**: maximum priority (direct impact on invoices and receipts). When a `<td>` has a `height` attribute or property > `1px` and `max-height: 1px` (or lower than `height`), the normalizer removes `max-height` to avoid the crushing to `1px` under CSS Grid.
   - *Minimal test*: `<table width="600"><tr><td height="32" style="height:32px;max-height:1px;font-size:1px;line-height:1px;">&nbsp;</td></tr></table>`.
2. **Buttons (`display: table-cell` with fixed `height`, CTA template)**: on any `display: table-cell` element containing text or visible children and having a `height` lower than the line height or the content, the normalizer converts `height` into `min-height`.
   - *Minimal test*: `<a style="display:table-cell;height:5px;padding:16px 40px;line-height:22px;">Action</a>`.
3. **Separators and rules**: isolated diagnosis of 5 minimal cases against Blitz:
   - *`rgba(...)` border on `<td>`*: rendered correctly by Blitz; no rewrite required.
   - *Border on `<tr>` (`border-bottom`/`border-top` with `border-collapse: collapse`)*: ignored by Blitz; **fixed in the normalizer** (propagation of the `<tr>` borders to the child `<td>` elements) **and to be reported as a Blitz bug**.
   - *`border-collapse: collapse` with mixed borders on `<td>`*: **confirmed Blitz bug** ([blitz#386](https://github.com/DioxusLabs/blitz/issues/386), [taffy#467](https://github.com/DioxusLabs/taffy/issues/467)), which applies the borders of the first cell to the whole table; partial workaround in the normalizer (`border-collapse: separate; border-spacing: 0` when the borders differ) and upstream follow-up.
   - *`table width="100%"` in a cell and 3-column separator (`32px | auto | 32px`)*: if no row of the same table sets the central column to `100%`, CSS Grid compresses the rule in the center; **fixed in the normalizer** (addition of `width: 100%` on the central cell of a separator row) **and linked to `taffy#467`**.
   - *`<td>` `border-top` without `border-collapse`*: rendered correctly by Blitz; no rewrite required.
4. **`mix-blend-mode`**: removal of `mix-blend-mode` and neutralization of the `@supports (mix-blend-mode: ...)` rules to preserve the visibility of fallback logos.

## Alternatives considered

### Pass the raw HTML directly to `HtmlDocument::from_html`
- **Pros**: no maintenance of a normalizer or of a CSS filter.
- **Cons**: exposes to the identified visual regressions (invoices with cards stuck together, crushed CTA, vanished logos) and lets through unsanitized `<style>` tags or attributes.

## Consequences

- The sanitization and normalization rules live exclusively in `kaap-render`, unit-testable without a graphical interface.
- The rendering of fallback fonts becomes independent of `fontconfig` on Linux while respecting an `Apache-2.0` license.
- Any Blitz version upgrade comes with a visual check on the test corpus to remove the normalizer rules that have become useless as soon as Taffy/Blitz fix the upstream bugs.

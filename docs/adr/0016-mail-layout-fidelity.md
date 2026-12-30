# 0016: Mail layout fidelity with Blitz

- **Status**: Accepted
- **Date**: 2026-12-30

## Context and problem

A real transactional mail was compared in Gmail and in KAAP. Five differences showed up, none of them a security problem, all of them visible:

1. The text of `<title>` was displayed at the top of the mail.
2. The title of the mail had lost its size, weight and line height.
3. A table was wider than the card that held it.
4. Text hidden by the mail, such as its preview text, could become visible.
5. The terminal was flooded with one warning repeated hundreds of times.

Blitz (`blitz-dom 0.2.4`) is not modified, and its version does not change ([ADR-0014](0014-ui-components-theme-and-blitz-limits.md)). Everything below is done in `kaap-render`, on the output of the sanitizer, as for the repairs of [ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md).

## Decision

### Elements that never show their text

The sanitizer removes an unknown element and keeps its text, which is right for `<section>` or `<o:p>` and wrong for a few elements a browser never displays. These are now removed with their content: `title`, `script`, `style`, `noscript`, `template`, `textarea`, `iframe`, `noembed`, `noframes`.

- `<head>` needs nothing: the parser ignores the tag, and what it holds is either in the list above or has no text (`meta`, `link`).
- Outlook conditional comments need nothing either. `<!--[if mso]>...<![endif]-->` is a comment and is dropped whole. The two forms meant for every other reader, `<!--[if !mso]><!-->...<!--<![endif]-->` and `<![if !mso]>...<![endif]>`, keep their content.
- **Never closed.** An HTML parser hides everything from an unclosed `<title>` or `<textarea>` to the end of the mail, body included. When one of `title`, `textarea`, `noscript`, `template`, `iframe`, `noembed`, `noframes` is opened and never closed, its opening tag is dropped before parsing, so the body is displayed. The same is done for a comment that is never closed.
- **Not for `script` and `style`.** What follows an unclosed `<script>` or `<style>` is code. It stays hidden, as in a browser. The plain text of the mail remains available.

### The `font` shorthand

`font` is added to the allowed style properties and kept whole. Blitz reads the shorthand, and keeping it in place preserves the order with the other declarations and `!important` without any rewriting. Splitting it into `font-size`, `font-weight` and so on was rejected: it means writing a second parser of a grammar Blitz already reads, with its own mistakes.

The sanitizer rewrites the value token by token (`600 22px / 1.3 "Marque" , Arial`), which is still valid CSS. An invalid shorthand is ignored by Blitz and the declarations around it apply.

### Tables sized in percent

Blitz measures the percentage width of a table against the whole box of its parent, padding and borders included. A `width="100%"` table in a `<td style="padding:32px">` of a 560 px card with a 1 px border is 558 px wide instead of 494, and overflows by the padding. The same happens in a padded `<div>`, for `width` written as an attribute or in a style, for any percentage, and for `display: table`. A grid or a block with a percentage width is measured correctly: only tables are affected.

`kaap-render` puts a plain `<div>` around each such table. The block takes the width left inside the parent, and the percentage is then measured against the block.

- Only where the parent stacks its children as blocks (a block, a cell, a list item). In a flex or grid container the table is an item, and a block around it would become the item in its place.
- Not at the top of the mail, where there is no padding to subtract.
- One more level per framed table. `MAX_PARSED_DEPTH` goes from 320 to 384 so that a mail made only of tables, as deep as `MAX_DEPTH` allows (64 tables), is still displayed. The stack margin measured in ADR-0015 remains about 3 in debug builds and 7 in release builds on an 8 MiB stack.

### `cellpadding`

Blitz does not read `cellpadding`. Its cells keep the 1 px padding of its style sheet, even with `cellpadding="0"`, so every table was 2 px off per level. The value is written as `padding` at the start of the style of each cell of the table. The style of the cell comes after and has the last word. Cells of a nested table are not touched by the outer table.

### What a mail hides without `display: none`

`overflow`, `opacity` and `visibility` are added to the allowed style properties. A preview text hidden by `max-height:0; overflow:hidden; opacity:0; visibility:hidden` stays hidden. Blitz applies the three, which a test checks on painted pixels.

- `overflow` only keeps `hidden`, `visible` and `clip`. A mail does not get scroll bars of its own.
- Nothing is hidden by `kaap-render` itself. It only stops removing what the mail asked for, so a normal text cannot disappear because of a guess.
- The risk is the usual one of hidden text in mail (text a filter reads and a person does not). `display: none` already allowed it.

### A mail wider than the reading pane

The box of the mail (`.k-mail__html`) had `overflow: hidden`: a mail wider than the pane was cut. It now scrolls sideways inside its box (`overflow-x: auto`), and still cannot leave it.

### Log filter

`html5ever` writes `foster parenting not implemented` at warning level each time a mail puts text or a block in a table outside a cell. The message is misleading: the parser does move that content before the table, as a browser does, and a test checks that it stays visible, in that order. It carries nothing private, but real mail triggers it by the hundred and it buries the warnings of KAAP.

`kaap-desktop` now builds its log filter from `RUST_LOG`. Without it, the default is `info,html5ever=error`: the same level as before for everything, errors only for `html5ever`. Any value of `RUST_LOG` replaces the default as a whole (`RUST_LOG=html5ever=warn`, `RUST_LOG=trace`).

### Cost of what runs before the limits

The steps above run before `shape::measure`, so the limits of ADR-0015 do not protect them. Each must cost a time proportional to the size of the mail.

- **Unclosed hidden elements.** The first version looked for a `>` after each `<title`, and read the rest of the mail each time there was none: 27 seconds for 2 MiB of `<title`. The search now stops when no `>` is left, and resumes after the tag it has just dropped. Tests prepare 2 MiB of each element of the list, closed or not, with and without `>`, in upper case, and of unclosed comments, and compare the time with a quarter of the size.
- **Tags crowded with attributes.** Found while looking for the same defect elsewhere, and older than this change: the tokenizer of `html5ever` compares each attribute of a tag with all those before it. One tag with 230,000 attributes took 38 seconds, in the sanitizer and in the measure alike. A tag may now hold 128 attributes (`MAX_TAG_ATTRIBUTES`); beyond that the plain text is displayed. Where a tag starts depends on what the parser made of everything before (a comment, a `<style>`, an `<svg>`), so the scan follows every possible reading at once and keeps the largest count: it can refuse a mail a parser would have read quickly, never the reverse.
- **Checked and linear**: `extract_style_blocks`, `replace_cid_uris`, the cell padding and the blocks around tables. A test prepares eight times more cells and framed tables and compares the times.
- **Not changed**: closing tags without their opening tag, inside a thousand nested elements, cost the parser a walk of those elements each. The time stays proportional to the size (1.8 seconds for 2 MiB in a release build), with a large factor.

## Checked and left as it is

- **`border-radius` on a cell** (`0 8px 8px 0`): Blitz draws it. A test checks the painted corners. The corners looked square in the real mail because the table overflowed its card.
- **A weight of 600 when the first fonts do not exist**: visible. A test compares the glyph runs of the same text at 400 and at 600 with an unknown first family: the font file, its variation settings or the synthetic bold differ.

## Known gaps

- Blitz reads the width of the columns of a table in its first row only. A percentage width written on a cell of a later row is ignored.
- `cellspacing` and the `border` attribute of a table are not read by Blitz and are not translated.
- The block around a table sized in percent is not added in flex and grid containers, where the overflow remains.
- Sideways scrolling depends on the device: a trackpad, or Shift with the wheel. Blitz draws no scroll bar.
- An unclosed `<script>` or `<style>` hides the rest of the mail.
- `prepare_eml` (whole document, not used by the application) removes hidden elements too, but frames no table.

## Consequences

- **Positive**:
  - The card mail of the tests is displayed like in a browser: no title, bold title of the right size, table inside the padding, callout with its rounded corners, preview text hidden.
  - No element of that mail is wider than the reading pane at 1440x900 and 1024x640, which a test measures.
  - The limits of ADR-0015 still hold: the tests of depth, size and hostile mails pass unchanged, apart from the block and the padding added to the expected markup.
- **Negative or risks**:
  - The sanitized markup of most newsletters changes: one `<div>` around each nested table sized in percent, and `padding` on the cells of tables with `cellpadding`.
  - A mail can now hide text with `opacity` or `visibility`.
- **Follow-up**:
  - Report upstream the percentage width of tables and the missing `cellpadding`.
  - Add this ADR to the index of `docs/adr/README.md` once the translation of the repository is merged.

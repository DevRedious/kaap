# Brouillon de signalement pour Blitz : contenu de page écrit dans le terminal

Brouillon non publié. Dépôt visé : `DioxusLabs/blitz`. Le texte à envoyer est en anglais, ci-dessous. Voir l'[ADR-0015](../adr/0015-inbox-screen-wiring-and-mail-isolation.md).

À vérifier avant d'envoyer : que le défaut existe encore sur la branche principale de Blitz, et qu'aucun signalement équivalent n'est ouvert.

---

**Title:** Page content is written to stdout/stderr in release builds (text nodes, link targets, debug hotkeys)

**Versions:** `blitz-dom 0.2.4`, `blitz-shell 0.2.3`, `blitz-html 0.2.0`, through `dioxus-native 0.7.10`. Linux, also reproduced headless.

### Summary

We embed untrusted HTML (e-mail bodies, sanitized beforehand) in a Dioxus Native application. Several code paths print parts of the document to the terminal of whoever started the application, in release builds too. For an application that displays private content, this is a leak into shell scrollback, `journald` or any log collector that captures the output of the process.

### What is printed

1. **Text node laid out individually** (`blitz-dom`, `src/layout/mod.rs`): prints `Tried to lay out text node individually` on stdout, then the node itself with `dbg!`, which includes its text, on stderr. The text is also hidden from the page.

   Minimal reproduction, no application code needed:

   ```html
   <div style="display:table-row">this text is hidden, and printed</div>
   ```

   The same happens for `table-row-group`, `table-header-group`, `table-footer-group` and `table-column` outside a table, and for `<table style="display:block">`, whose rows then have no table. The cause looks like the missing anonymous table boxes: a row without a table gets its text children laid out one by one.

2. **Clicked link** (`blitz-dom`, `src/events/mouse.rs`): a link whose `href` does not resolve prints the address, and a clicked `<a>` without `href` prints the attributes of the element.

3. **Debug hotkeys always on** (`blitz-shell`): Alt+H followed by a click prints the attributes and text of the clicked node (`debug_log_node`), Alt+T prints the layout tree, Alt+D draws the boxes. They are hard-coded in the window and cannot be turned off by the embedding application.

### Expected

Nothing of the document is written to stdout or stderr unless the application asks for it.

### Suggestions

- Replace the `println!` / `dbg!` calls with `tracing` events at debug level (the `tracing` feature exists already), without the node content, or keep the content at trace level only.
- Put the debug hotkeys behind a cargo feature or a field of the window configuration, off by default.
- Independently of the printing: generate the anonymous table boxes, or fall back to block layout for orphan table parts, so the text is not lost.

### Workaround we use

We rewrite the markup before handing it to Blitz (orphan table parts become blocks, stray text in a table gets a cell, links without a usable `href` become spans). We have no workaround for the hotkeys.

### Related, found on the way

Two panics in `src/layout/table.rs`, reachable from markup alone. We can open a separate issue for them:

- `<td style="width:calc(50% - 10px)">` in the first row of a table reaches `unreachable!()` (the match on the width tag only expects length, percent and auto).
- `*col += colspan` overflows the `u16` column counter when the spans of a row add up to more than 65 535, for instance two cells with `colspan="65535"`: panic in debug builds, wrong columns in release.

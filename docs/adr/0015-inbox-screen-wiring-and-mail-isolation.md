# 0015: Inbox screen, wiring to the services and isolation of mail content

- **Status**: Accepted
- **Date**: 2026-12-29

## Context and problem

The inbox is the first screen wired to real data: encrypted local database, IMAP synchronization, search, message reading. Three questions arise at once.

1. **Who talks to the services?** `kaap-ui` must import neither the storage, nor the keyring, nor the network ([ADR-0005](0005-hexagonal-architecture-provider-adapters.md), [ADR-0014](0014-ui-components-theme-and-blitz-limits.md)).
2. **How to display a mail written by a stranger** in a window that also contains the interface, without it being able to modify it, imitate it or call the outside ([ADR-0008](0008-html-mail-rendering-pipeline.md))?
3. **How to stay fluid** with thousands of messages, without blocking the interface thread?

One finding weighed on the second question: `dioxus_native::launch_cfg` (locked version `0.7.10`) automatically installs a network provider that downloads everything the document references (`blitz-net`, hence `reqwest`) and a navigation provider that opens any clicked link in the browser, without showing anything. This function offers no way to replace them.

## Decision

### View models and actions

- `kaap-ui` exposes the screen (`kaap_ui::inbox::AppScreen`, `InboxScreen`), **view models** without behavior (`AppView`, `InboxView`, `ListView`, `ReadingView`, `SyncView`...) and an enumeration of **actions** (`InboxAction`). The screen draws the model and emits the action, nothing else.
- `apps/kaap-desktop` becomes the composition root, with a testable library:
  - `backend`: the jobs (`Job`) run on the asynchronous runtime and their responses (`JobResult`);
  - `state`: the state of the window and its two transitions, `begin(action)` and `finish(result)`, both synchronous and short, plus `view()` which produces the view model;
  - `net`: the network lock and the link interceptor;
  - `shell`: the launch of the window;
  - `app`: the root component that ties everything together.
- `cargo run -p xtask -- check-arch` now checks that `kaap-ui` does not depend, even indirectly, on the ports (`kaap-core`, `kaap-provider`), on the storage, on the keyring or on IMAP.

### No blocking call on the interface thread

- An action goes through `begin`, which modifies the state right away (for example "loading") and returns the list of jobs to launch.
- Each job runs on the Tokio runtime (`Handle::spawn`). The interface thread only waits for the end of the task, without driving it.
- The response goes through `finish`. Each list or message request carries a number: a response that is late on a more recent request is ignored.
- The MIME parsing and the sanitization of a message run in `spawn_blocking`, like the SQLite queries.

### Paginated list

- The list displays **50 messages per page** (`PAGE_SIZE`), with "Messages précédents" (previous messages) and "Messages suivants" (next messages), and the J and K keys (or the arrows) which move from one page to the other at the ends.
- Virtualization by scrolling was ruled out: Blitz does not report the scroll position back to Dioxus. Pagination keeps a document of fixed size whatever the number of messages.
- New port `kaap_core::MessageQuery` (filtered list, count), implemented by `SqliteStore`.

### FTS5 search

- The `messages_fts` table existed but was never fed, and `SearchIndex` had no implementation. Migration 3 recreates it with the sender, the subject and the preview, indexed by `rowid`, and copies the already stored messages into it. Each write of a summary updates the index.
- The typed text is split into words, each becomes a prefix in quotes: the FTS5 syntax is never interpreted.
- Known limit: IMAP synchronization does not report a preview of the body. The search therefore covers the sender and the subject. The body will enter it when it is indexed at download.

### Isolation of mail content

The mail is inserted into the document of the application, as an HTML fragment. Four barriers are layered.

1. **A single entry path.** `MailBody` can only be built from an `EmbeddedMail` of `kaap-render` (`MailBody::from_embedded`). No public field makes it possible to slip raw HTML into it.
2. **A fragment that cannot restyle the interface.** `prepare_eml_embedded` removes the `<style>` blocks, the `class` and `id` attributes, in addition to the tags and attributes already refused. Only the inline styles of the allow list remain, which contains neither `position` nor `z-index`. The container of the mail cuts what overflows.
3. **No remote address in the fragment** as long as the reader has not asked for it: remote `src` values are deleted, remote `url()` values of the styles are removed. Links (`href`) stay, because following them is an explicit gesture.
4. **A network lock at the document level** (`GatedNetProvider`). `data:` addresses are decoded in place. Any other request is refused, unless the reader has clicked "Afficher les images" (show images) for the displayed message, and only in `http` or `https`. The lock closes again as soon as another message is opened.

A formatted mail is displayed on a light page in both themes (tokens of the light theme), because it is written for a light background. A plain text mail takes the colors of the theme.

### Remote images: public addresses only

"Afficher les images" does not give a mail access to the machine or to the local network. Three checks apply, even with the lock open.

1. **The requested address** (`is_public_target`). The following are refused: `localhost`, `*.localhost`, `*.local`, and any literal address that is not public, in IPv4 as in IPv6: unspecified, loopback, private, link-local, shared space `100.64.0.0/10`, multicast, broadcast, reserved ranges, as well as the IPv6 forms that wrap such an IPv4 address (mapped, compatible, 6to4, NAT64). The disguised spellings of an IPv4 address (`http://2130706433/`, `http://0x7f.0.0.1/`) are normalized before the check.
2. **Each redirect** (`may_follow_redirect`): same check on the target, five redirects at most.
3. **Name resolution** (`PublicResolver`): a name that points to a non-public address is refused entirely, even if others of its addresses are public. The addresses returned by this check are the ones the connection uses: a second resolution cannot answer something else.

Finding on `blitz-net` (`0.2.1`): its client follows up to ten redirects without looking at the target, connects wherever the name points, and cannot be configured. An image `https://example.test/a.png` could therefore lead to the interface of a router. `kaap-desktop` no longer uses it: `GuardedFetcher` relies directly on `reqwest`, in the version already locked by `dioxus-native`, with the three checks above. It sends neither cookie nor referrer, only accepts `GET`, bounds a response to 30 seconds and 16 MiB.

Known limits:

- If the system defines an HTTP proxy (`HTTP_PROXY`, `HTTPS_PROXY`), it is the proxy that resolves the names: the resolution check then does not apply. The proxy is respected, because bypassing it would leak the IP address of the machine that the user wanted to hide.
- TLS relies on the default stack of `reqwest` (that of the system), as `blitz-net` did, and not on `rustls` like IMAP.
- Redirects and resolution are not tested against a real remote server. The tests cover the decision functions, the refusal of `localhost` by the resolution, and a local server that must receive no connection.


### Links

A click on a link opens nothing. `LinkInterceptor` passes the real address to the interface, which displays it in a dialog box. The default button is "Annuler" (cancel). Only "Ouvrir dans le navigateur" (open in the browser) calls the system browser, and only for `http`, `https` and `mailto`.

The dialog box first shows the **real domain, alone**, in large type, then the full address. Three warnings can be added (`kaap_desktop::link::inspect`):

- the text of the link reads like an address of another domain;
- the address contains a credential before "@" (`https://bank.example@other.example/`);
- the domain is in punycode (`xn--`), so it can imitate another name.

Blitz only passes the address of the clicked link, not its text. `kaap-render` therefore lists the links of the prepared message with their text (`EmbeddedMail::links`), and the state compares the clicked address to this list. If several links of the message lead to the same address, all their texts are examined, and a single misleading text is enough to warn.

Known limits: without the public suffix list, two domains are held to be the same site when one is a subdomain of the other (`news.example.org` and `example.org`). A word that looks like a domain without being one (`Node.js`) can trigger the warning, except for common file extensions. A wrongful warning was preferred to a missing warning.

### Attachments

A part of the message is removed from the list of attachments only if it is an image that the HTML body actually displays: its `cid:` address must survive the sanitization in an image `src` or an inline style. A `Content-ID` alone proves nothing, several services put one on ordinary attachments. A PDF referenced by `cid:` stays listed, like an image referenced by a simple link.

### Window launch

`kaap-desktop` no longer calls `dioxus_native::launch_cfg`. The `shell` module assembles the same window with the public elements of `dioxus-native` and `blitz-shell` (`DioxusDocument`, `DioxusNativeApplication`, `DioxusNativeWindowRenderer`, `WindowConfig`), providing the network lock and the link interceptor. No version has changed.

### Keyboard and focus

- The `autofocus` feature of `dioxus-native` is enabled. At opening, the focus is on the first message, or on the search if the list is empty. In that case, the first messages that arrive take it back.
- Blitz has no call to give the focus. The screen therefore remounts the targeted element with `autofocus` when the model asks for it (`FocusRequest`).
- **A focus request is only used once.** The screen keeps the keys under which the search, the targeted row and the button of the dialog box are mounted (`FocusKeys`). A key only changes if a new request names its element. An element simply redrawn, or removed then put back (list reloaded during a search), keeps its key, does not carry `autofocus` and therefore never takes the focus back. Before this change, typing a letter in the search reloaded the list, and the open row took the focus back on its return.
- **A click always gives the keyboard back.** Blitz removes the focus at each click outside an input field, buttons included, and a key pressed without focus is delivered to the root of the document, above the screen: the shortcuts no longer responded. The root of the screen therefore emits `RestoreFocus` at each click. The state gives the focus back to the dialog box if it is open, otherwise to the open row, and waits for the arrival of the list if it is being read.
- The search is a special case: a click in its text emits `SearchFocused` (the field already has the focus and the caret is at the place of the click, nothing is remounted), a click on what is drawn over it (magnifying glass, placeholder text, capsule) emits `FocusSearch`.
- Shortcuts: J, K, the arrows and `/` (with or without Shift, numeric keypad included), except during typing and when the dialog box is open. The `/` character is not written into the field.

### Reading area

- The reading area is a flex column that scrolls. Its children have `flex-shrink: 0`: without this, the frame of the mail, which has `overflow: hidden`, shrank to the remaining height and the rest of the mail became unreachable.
- The scrolling container is remounted at each change of message (key equal to the identifier of the message), because Blitz keeps the scroll position of a reused container. "Afficher les images" and "Texte brut" (plain text) keep the position.

### Structure repair for Blitz

Blitz (`blitz-dom 0.2.4`) does not build the anonymous boxes that CSS provides around misplaced table parts. `kaap_render::structure::repair` therefore rewrites the sanitized fragment. Each case was reproduced with a fictitious mail before being fixed.

| Structure in the mail | What Blitz does | Repair |
|---|---|---|
| `<table style="display:block">`, or `display` modified on `tr`, `td`, `tbody` | The rows no longer have a table: their text nodes are laid out one by one, hence **hidden and written to standard output**. A cell switched to block is ignored with its content. | Table tags keep their native display (except `display: none`). |
| `display: table-row`, `table-row-group`, `table-header-group`, `table-footer-group`, `table-column` outside a table | Same leak: text hidden and written to standard output. | The element becomes a block. |
| Text, block or table placed directly in a CSS table or in a row | Ignored, never drawn. | Wrapped in a cell, and in a row if needed. |
| `<caption>`, `display: table-caption` | Ignored, never drawn. | Displayed as a centered block above the table. |
| `display: contents` | Incomplete handling (marked `TODO` in Blitz). | The declaration is removed. |
| `align="center"` on `table` | Centers the content of the cells, not the table. | Translated into automatic margins. |
| `align` on `div`, `p`, headings; uppercase value | The attribute was removed by the sanitization, and Blitz only reads lowercase. | Attribute allowed and lowercased. `<td align="center">` and `<center>` were already handled. |

The spaces between the parts of a table are removed. A non-empty text is never deleted, and the spaces between words are kept. A test lays out each case with Blitz and checks that the text appears in it with a non-zero size. Another one reruns the test binary and checks that nothing is written to standard output or to standard error, with an unrepaired control that proves the test would see the leak.

### What Blitz writes to the terminal

Inventory of the `println!`, `eprintln!` and `dbg!` of `blitz-dom 0.2.4`, `blitz-html 0.2.0`, `blitz-shell 0.2.3` and `blitz-paint 0.2.1` reachable from a mail.

| Place | What is written | State |
|---|---|---|
| `layout/mod.rs`, text node laid out alone | **The text of the node** (`dbg!`) | Avoided by the repair above for the known structures. Nothing guarantees that no other one exists. |
| `events/mouse.rs`, link whose address does not resolve | **The address of the link** | Avoided: `kaap-render` only keeps an `href` if it is a complete `http`, `https` or `mailto` address. |
| `events/mouse.rs`, click on a link without an address | **The attributes of the element** (`title`, `style`) | Avoided: an `<a>` without `href` becomes a `<span>`. |
| `blitz-shell`, Alt+H then click | **Attributes and text of the clicked element** (`debug_log_node`) | **Not fixed.** Debug shortcut hard-coded in the window. Alt+T writes the layout tree, Alt+D draws the boxes. |
| `blitz-html`, parse errors | A fixed message from `html5ever`, with no content | No risk. |
| `layout/table.rs`, `document.rs` | Fixed messages | No risk. |
| `layout/construct.rs`, unreadable SVG | The source of the SVG | Out of reach of a mail: `<svg>` is not an allowed tag. |
| `node/element.rs`, unknown CSS property | The name and the value of the property | Out of reach of a mail: only for the styles set by the interface. |

Two points remain open, with no fix possible on our side without touching Blitz: the leak of the first case for a structure not yet identified, and the Alt+H and Alt+T shortcuts.

**Accepted debt**: Blitz is not modified. Alt+H followed by a click and Alt+T therefore write mail content to the terminal of whoever launches KAAP from a terminal. A draft report for upstream is in [docs/upstream/blitz-debug-output.md](../upstream/blitz-debug-output.md), unpublished.

### Limits of a mail

A mail comes from a stranger and a few kilobytes were enough to stop the application. The limits are in `kaap_render::limits`. A mail that exceeds them is not lost: its plain text is displayed, with a message.

**What stopped the application**, each case reproduced by a test:

| Cause | Effect without a limit |
|---|---|
| Nested elements | Stack overflow in the structure repair (5,000 `<div>` on 2 MiB), then in Blitz. A stack overflow stops the process, nothing catches it. |
| Formatting tags never closed | The HTML parser reopens each open `<b>` in each block that follows: 27 kB give a million elements, 83 kB give nine million and 177 MB of HTML. |
| CSS functions nested in a `style` | Stack overflow in `ammonia` (`sanitize_function`) and in our stylesheet filter. |
| `width: calc(50% - 10px)` on a cell of the first row of a table | `unreachable!()` in `blitz-dom` (`layout/table.rs`): panic on the interface thread. |
| `colspan` whose sum exceeds 65,535 on a row | Overflow of a 16-bit counter in `blitz-dom`: panic in debug, wrong columns in release. |
| Attached image referenced N times by `cid:` | Written N times into the HTML: 2,000 references to a 300 kB image make 800 MB. |
| A single paragraph or a very long plain text | Blitz lays out a text in one piece in a time that grows with the square of its length: 7 s for 256 KiB, 133 s for 1 MiB, in release. |

**Stack consumed by Blitz**, measured with `cargo run -p kaap-ui --example stack_probe` (parsing, styles, layout, drawing, pointer, release, in one process per trial). Supported nesting levels:

| Shape | Debug, 1 MiB | Debug, 2 MiB | Debug, 8 MiB | Release, 1 MiB | Release, 8 MiB |
|---|---|---|---|---|---|
| `<div>` | 152 | 308 | 1,248 | 300 | 2,464 |
| `<table>` (4 elements per level) | 33 | 68 | 276 | 128 | 1,040 |
| `<ul><li>` (2 elements) | 76 | 154 | 624 | 150 | 1,232 |
| `display: flex` | 158 | 324 | 1,328 | 264 | 2,176 |
| `display: grid` | 42 | 87 | 352 | 212 | 1,728 |
| `<b>` | 800 | 1,632 | 6,528 | 1,824 | 14,848 |

That is about 6.7 kB of stack per element in debug (24 kB for a grid) and 3.4 kB in release. The first step that gives way is always the layout. `ammonia`, `html5ever` and `mail-parser` do not depend on depth for their stack: they walk their trees with lists. The time of `html5ever` on the other hand grows with the depth multiplied by the size (151 s for 100,000 `<div>` in debug).

**Limits adopted**:

| Limit | Value | Beyond |
|---|---|---|
| Size of the HTML part | 2 MiB | Plain text |
| Elements built by the parser on the raw HTML | 40,000 | Plain text |
| Depth reached by the parser on the raw HTML | 1,024 | Plain text |
| Displayed depth (`MAX_DEPTH`), a grid counting for 4 | 256 | Extra levels flattened, text kept |
| Depth reread by Blitz after repair | 320 | Plain text |
| Displayed elements | 20,000 | Plain text |
| Text of an HTML mail | 256 KiB | Plain text |
| Text laid out in one piece | 16 KiB | Plain text |
| Displayed plain text | 512 KiB | Cut, with a message |
| Nesting of parentheses, brackets and braces in a style | 8 | Style removed |
| Columns of a row, span of a cell | 1,000 | Brought back to the limit |
| `cid:` images written into the HTML | 16 MiB | Following references not resolved |
| MIME parts (default settings of `mail-parser 1.1.2`) | 64 levels, 10,000 parts | The rest is not parsed |

- **Stack margin**: 256 elements require 1.7 to 2 MiB in debug and less than 0.9 MiB in release. The main thread has 8 MiB on Linux and macOS. On Windows it only has one by default: `apps/kaap-desktop/build.rs` asks the linker for 8 MiB, and a test reads the header of the executable to check it. The margin is therefore about 4 in debug and 9 in release. A test displays mails at the limit on a 4 MiB stack.
- **Why 256**: a newsletter with 50 nested tables counts 200 levels of elements, plus its content. It goes through without a byte changing, which a test checks for 30, 40 and 50 tables.
- **Counting what the parser builds**: the number of tags written says nothing about the document obtained. `shape::measure` runs the parser of `ammonia` (`html5ever 0.40.1`) on a sink that counts without keeping anything, in chunks of 32 bytes, and stops as soon as a limit is crossed. The measurement is made twice: on the raw HTML before `ammonia`, and on the final fragment, which Blitz rereads with its own parser.
- **Flattening**: done on the output of `ammonia`, in `structure`, which no longer uses any recursive function (nodes in a flat list, including for the release). An element that is too deep is removed, its content moves up to the last level kept, and a line break separates the text of two removed blocks.
- **Styles**: the style is now read without HTML escaping, following strings, escapes and the three kinds of blocks. Previously a `display` placed after a string containing a parenthesis escaped the repair. When an element carries several `display` declarations, or a `display` that the module does not know, a single declaration is left.
- **Plain text**: displayed in blocks of 2 KiB cut on a line end, which makes the layout proportional to the length (0.26 s per MiB in release). A test checks that no line and no empty line is added or lost at the cuts.
- **Preparation time**: proportional to the size, checked by a test (eight times more elements, less than twenty-four times the time). The slowest mail of the suite is prepared in less than half a second in debug.

**What the limits do not settle**:

- Blitz redoes the whole layout at each frame (the `incremental` feature of `blitz-dom` is not enabled). At the limit of 20,000 elements, a frame costs 0.1 to 0.25 s in release.
- The layout of nested tables in `width="100%"`, the usual shape of newsletters, grows much faster than their number: 15 ms for 10 levels, 0.16 s for 20, 0.66 s for 30, 0.9 s for 40 and 50, per frame, in release. In debug it is ten times more.
- Only the `unreachable!`, `panic!` and `todo!` of the layout and of the drawing of Blitz were reread. The `unwrap` calls and the accesses by index were not.
- `prepare_eml` (complete document, outside the application) applies the limits without flattening or repairing the structure.

### Subjects and names coming from IMAP

- `imap-proto` returns the content of a quoted string without removing the `\"` and `\\` escapes, and gives the same type to a literal, which is not escaped. The two can no longer be told apart after the parsing.
- `unescape_imap_string` decides on the content: in a quoted string, every backslash is followed by `"` or `\`, every quote is escaped, and there is no line break. Bytes that break one of these rules necessarily come from a literal and are returned as is.
- Remaining ambiguous case: a literal whose text only contains well-formed `\"` or `\\` pairs is read as a quoted string and loses one backslash per pair. Reading the subject in the raw header (`BODY.PEEK[HEADER.FIELDS (SUBJECT FROM)]`) would remove the ambiguity.
- Applies to the subject, to the name, to the local part and to the domain of addresses.
- Messages already in the database: migration 4 erases the synchronization cursors. The next synchronization rereads all the envelopes and updates the summaries in place. The bodies already downloaded are kept.

### Actions on messages

None is offered in this version. The IMAP adapter knows how to apply a mutation, but the durable action queue (`OutboxStore`) has no SQLite implementation and the synchronization does not report state changes. Wiring the buttons directly to the server would bypass the offline model of [ADR-0009](0009-domain-model-and-ports.md). Attachments are listed (name, size) without being openable.

## Alternatives considered

### Render the mail in a second Blitz document, displayed as an image

- **Pros**: complete isolation, stylesheets of the mail kept.
- **Reason for rejection**: the text would be neither selectable nor readable by a screen reader, links would require a home-made position test, and each display would cost a full render. To be reassessed if Blitz offers a sub-document.

### Keep the `<style>` blocks by prefixing their selectors

- **Pros**: better fidelity of the mails that rely on classes.
- **Reason for rejection**: rewriting selectors is fragile, and an error gives the mail control over the interface. The loss of fidelity is preferred to this risk.

### Disable the `net` feature of `dioxus-native`

- **Pros**: no HTTP client at all in the document any more.
- **Reason for rejection**: `data:` addresses also go through the network provider, so the fonts of the interface would no longer load, and "Afficher les images" would become impossible.

### Virtualized list

- **Reason for rejection**: no scroll event in Blitz. Pagination gives a constant cost.

## Consequences

- **Positive**:
  - Even after "Afficher les images", a mail reaches neither the machine nor the local network.
  - A mail cannot trigger any request before the reader's click: a test establishes it by recording all the requests of the document, and another one checks the lock.
  - `kaap-ui` stays testable without services, and the state is tested without a window with a real encrypted database in a temporary folder.
- **Negative or risks**:
  - Mails that depend on stylesheets are displayed more simply.
  - The home-made launch will have to follow the evolutions of `dioxus-native`.
  - A blocked remote image leaves an empty space, with no replacement text.
  - Images served from the local network (internal company mail) are not displayed. No setting lifts this refusal in this version.
  - The structure repair changes the layout of a few mails: a table in `display: block` stays a table, cells stacked by `display: block` stay side by side.
  - The first synchronization after migration 4 rereads all the envelopes of the mailbox.
  - A very heavy legitimate HTML mail (more than 20,000 elements, more than 256 KiB of text, or a paragraph of more than 16 KiB) is displayed as plain text.
  - A table cell whose width is computed (`calc()`, `min()`...) takes the width of its content.
  - Blitz debug shortcuts (Alt+H, Alt+T): accepted debt, see above.
- **Follow-up**:
  - Publish the upstream report on the writes of content to the terminal, once the draft is reviewed.
  - Report upstream the two panics of `layout/table.rs` and try the `incremental` feature of Blitz.
  - Saving of attachments and remembering of the "Afficher les images" choice, in a separate PR.
  - Implement `OutboxStore` in SQLite to offer "read", "starred", "archive" and "delete".
  - Index the body of downloaded messages.
  - Automatic restart of the synchronization after an error.
  - Welcome screen, restoration by recovery code and settings (next PR), which will replace the messages pointing to `kaap-cli`.

## Measurements

Taken on 5,000 messages generated in a temporary database, with `cargo run --release -p kaap-desktop --example inbox_bench`. See the description of the PR for the figures of the development machine.

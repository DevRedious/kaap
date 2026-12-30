# 0002: Dioxus Native (Blitz engine and Vello rendering) as the user interface

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

KAAP must offer a native interface, frugal in memory and portable to desktop (Linux, Windows, macOS) and then to mobile (Android, iOS), while faithfully displaying complex HTML emails without embedding a heavy WebView browser or a JavaScript engine. The December 2026 spike ([spike report](../spikes/2026-12-blitz-mail-rendering.md)) evaluated Blitz on 12 real emails against headless Firefox: 10 emails out of 12 get a score of 2/3 or 3/3 in raw rendering, with a local rendering time of 26 to 74 ms and a memory consumption of 32 to 52 MiB.

## Decision

Adopt **Dioxus Native** (built on the **Blitz** HTML/CSS engine and the **Vello** / `anyrender` 2D rendering engine, with no WebView) both for the overall KAAP interface (`kaap-ui`) and for displaying HTML emails (`kaap-render`).

## Alternatives considered

### Slint (rejected)
- **Pros**: dedicated declarative language, low memory footprint, cross-platform desktop and mobile support.
- **Cons**: no built-in HTML/CSS rendering engine. Choosing Slint would require integrating and maintaining a second rendering engine dedicated solely to the body of emails (coupling of two render trees, handling of nested scrolling, text selection and focus), on top of the constraints tied to its triple license (GPLv3 / Royalty-Free with attribution / commercial).

### GPUI (rejected)
- **Pros**: written in pure Rust with fast GPU rendering, used by the Zed editor.
- **Cons**: no native HTML/CSS engine, API still unstable outside Zed and no mature support for Android and iOS.

### Dioxus or Tauri with the system WebView (rejected)
- **Pros**: near-total HTML/CSS compatibility through the system engine (WebKitGTK, WebView2, WKWebView).
- **Cons**: contrary to the goal of a 100% native Rust client with no WebView, dependence on the bugs and disparities of system WebViews (notably WebKitGTK on Linux Wayland), higher memory footprint and default exposure of a full JavaScript engine to display untrusted messages.

## Consequences, risks and follow-up

- **Beta maturity of Blitz** (`0.3.0-beta.8`): the version of Blitz and of its dependencies is pinned in `Cargo.lock`. Any version upgrade must pass the non-regression test suite on the anonymized HTML corpus defined in [ADR-0008](0008-html-mail-rendering-pipeline.md).
- **Incomplete accessibility**: Blitz exposes roles and texts through AccessKit (`Role::TextRun`, `Link`, `Table`), but does not yet fill in `set_bounds` nor the non-empty `img[alt]` attribute in `set_label`. Tracked in [DioxusLabs/blitz#262](https://github.com/DioxusLabs/blitz/issues/262).
- **Color emoji rendering**: `vello` / `vello_cpu` / `glifo` support `COLR`/`CPAL` (`Noto Color Emoji` on Linux) and `CBDT`, but some emojis (`❤️`, `💰`) can fall back to monochrome glyphs depending on the fallback resolution in `parley`/`fontique`. Tracked in [DioxusLabs/blitz#308](https://github.com/DioxusLabs/blitz/issues/308) and [linebender/parley#492](https://github.com/linebender/parley/issues/492).
- **User fallback plan**: every message offers an immediate switch to plain text display and an explicit action to open it in the system browser (after confirmation) for messages showing a residual layout defect.

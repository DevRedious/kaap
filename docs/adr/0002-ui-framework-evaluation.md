# ADR 0002 — UI framework evaluation

- Status: Proposed
- Date: 2026-12-16

## Context
KAAP targets Linux, Windows, macOS, Android and iOS. The preference is Rust-native UI and shared application logic with mobile-specific UX.

## Candidates
- Slint: first prototype candidate; validate rich mail UI, accessibility, HTML rendering boundary, packaging, mobile lifecycle and license.
- Dioxus: evaluate native packaging, performance, accessibility and mobile maturity.
- Tauri: strong desktop Rust backend/web UI option, but not a fully Rust-native UI.

## Proposed decision
Do not add a production UI dependency until a spike tests desktop/mobile navigation, virtualized lists, accessibility, rich-text composition, isolated HTML rendering, credential storage, notifications, all platform builds, and commercial licensing.

The application core must remain reusable if the UI framework changes.

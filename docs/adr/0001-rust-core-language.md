# 0001: Rust as the core language

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

KAAP must run natively on desktop (Linux, Windows, macOS) and then on mobile (Android, iOS), handle untrusted MIME parsing, maintain a fast local database and limit its memory footprint while sharing the business logic across platforms.

## Decision

Write the whole application core, the storage/provider adapters and the entry points in **Rust**.

## Alternatives considered

### Go
- **Pros**: fast compilation, gentle learning curve, solid networking standard library and simple concurrency through goroutines.
- **Cons**: presence of a garbage collector, less natural iOS/Android integration and GUI FFI, native desktop UI ecosystem very limited compared with Rust.

### C++
- **Pros**: maximum performance, direct compatibility with many system SDKs and mature graphics frameworks (Qt).
- **Cons**: manual memory safety, risky for parsing untrusted mails and attachments, heavier dependency management and cross-platform builds.

### TypeScript / Electron (Node/Web core)
- **Pros**: fast UI iteration, native HTML rendering through Chromium, vast npm ecosystem.
- **Cons**: high memory consumption at rest, large binary size, impossible to share the runtime directly with Android/iOS without a rewrite or a heavy hybrid layer.

### Separate native cores (Swift + Kotlin + Rust/C#)
- **Pros**: perfect integration with each OS.
- **Cons**: massive duplication of the synchronization logic, the storage and the parsers for a project maintained with limited resources.

## Consequences

- Memory safety guaranteed at compile time on the MIME/HTML parsers and the concurrency handling.
- Direct sharing of the `kaap-domain`, `kaap-app`, `kaap-storage-sqlite` crates and of the adapters between desktop and mobile.
- In return, compile times are longer, the learning curve (async, lifetimes, mobile FFI) is more demanding and the Rust UI ecosystem remains younger than that of the web or Qt.

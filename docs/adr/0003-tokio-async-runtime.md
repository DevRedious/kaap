# 0003: Tokio as the asynchronous runtime

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

A mail client simultaneously handles persistent network connections (IMAP IDLE), HTTP/REST calls (Gmail API, Microsoft Graph, OAuth), timeouts, backoff on error and communication channels with the graphical interface.

## Decision

Adopt **Tokio** as the single asynchronous runtime for I/O tasks and concurrent orchestration in the asynchronous binaries and adapters, while keeping `kaap-domain` synchronous and independent of the runtime.

## Alternatives considered

### smol / async-std
- **Pros**: lighter footprint for `smol`, simple and modular API.
- **Cons**: `async-std` is practically at a standstill and abandoned by the ecosystem; with `smol`, the majority of modern TLS/HTTP/IMAP/MCP crates (`reqwest`, `hyper`, `async-imap`, MCP SDK) target Tokio by default, which would force a multiplication of compatibility bridges.

### Pure OS threads and blocking I/O
- **Pros**: simple mental model, no `async`/`sync` coloring, direct execution traces.
- **Cons**: higher thread consumption with several accounts in IMAP IDLE, cooperative cancellation and fine-grained handling of timeouts/selects more painful, incompatibility with many modern Rust networking libraries that are asynchronous only.

## Consequences

- Direct access to the standard Rust ecosystem for HTTP, TLS, IMAP and MCP, as well as to proven primitives (`mpsc`, `watch`, `select!`, `CancellationToken`).
- Blocking calls (SQLite, OS keyring, heavy parsers) must imperatively be offloaded through `spawn_blocking` or a dedicated worker so as not to block the executor.
- `kaap-domain` stays synchronous and pure to make unit tests easier without a runtime.

# Architecture decision register (ADR)

In accordance with the project rules, every structuring architecture decision or technology choice is recorded here as an ADR (Architecture Decision Record) in the short MADR format.

## ADR index

| Number | Title | Status | Date |
|---|---|---|---|
| [0001](0001-rust-core-language.md) | Rust as the core language | Accepted | 2026-12-20 |
| [0002](0002-dioxus-native-ui.md) | Dioxus Native (Blitz and Vello) as the user interface | Accepted | 2026-12-20 |
| [0003](0003-tokio-async-runtime.md) | Tokio as the asynchronous runtime | Accepted | 2026-12-20 |
| [0004](0004-sqlite-fts5-local-storage.md) | SQLite, FTS5 and SQLCipher for local storage | Accepted | 2026-12-20 |
| [0005](0005-hexagonal-architecture-provider-adapters.md) | Hexagonal architecture and separate provider adapters | Accepted | 2026-12-20 |
| [0006](0006-os-keyring-secret-storage.md) | Secret storage in the OS keyring (`keyring` crate) | Accepted | 2026-12-20 |
| [0007](0007-optional-notification-relay.md) | Optional notification relay with no storage of mail bodies | Proposed | 2026-12-20 |
| [0008](0008-html-mail-rendering-pipeline.md) | HTML email rendering pipeline (`kaap-render`) | Accepted | 2026-12-20 |
| [0009](0009-domain-model-and-ports.md) | Domain model and split of the hexagonal ports | Accepted | 2026-12-21 |
| [0010](0010-optional-local-ai.md) | Optional local AI with `mistral.rs` | Proposed | 2026-12-21 |
| [0011](0011-imap-adapter-and-dev-cli.md) | IMAP adapter (`kaap-provider-imap`) and developer CLI (`kaap-cli`) | Accepted | 2026-12-21 |
| [0012](0012-account-security-model.md) | Security model for accounts and access (client and future service) | Accepted | 2026-12-21 |
| [0013](0013-offline-recovery-key-file.md) | Offline recovery code and format of the `recovery.key` file | Accepted | 2026-12-28 |
| [0014](0014-ui-components-theme-and-blitz-limits.md) | Interface components, theme tokens and Blitz limits | Accepted | 2026-12-29 |
| [0015](0015-inbox-screen-wiring-and-mail-isolation.md) | Inbox screen, wiring to the services and isolation of mail content | Accepted | 2026-12-29 |

## Short MADR template

```markdown
# NNNN: Short title of the decision

- **Status**: Proposed | Accepted | Superseded by ADR-XXXX | Rejected
- **Date**: YYYY-MM-DD

## Context and problem

Concise description of the need, the technical constraints and what is at stake.

## Decision

Choice stated clearly and scope of application.

## Alternatives considered

### Option A
- **Pros**: ...
- **Cons**: ...

### Option B
- **Pros**: ...
- **Cons**: ...

## Consequences

Positive impacts, accepted debts and risks to watch.

## Validation criteria (if status is Proposed)

Points to verify experimentally before moving to the Accepted status.
```

# 0009: Domain model and split of the hexagonal ports

- **Status**: Accepted
- **Date**: 2026-12-21

## Context and problem

To implement incremental synchronization, message reading, local search and sending or offline mutations without network or SQLite coupling, `kaap-domain`, `kaap-provider` and `kaap-core` must fix their data boundaries and their outbound ports before the first adapters arrive (`kaap-provider-imap`, evolution of `kaap-store`). Several structuring choices arise: representation of dates in a domain without a heavy dependency, boundary between MIME network retrieval and HTML parsing, testability of the backoff and granularity of the persistence ports.

## Decision

1. **`Timestamp` as `i64` (Unix UTC milliseconds) without a date crate**: `kaap-domain` defines a `Timestamp(i64)` newtype validated as non-negative (`>= 0`) and provided with controlled arithmetic (`checked_add_millis`), keeping its dependencies strictly limited to `thiserror` and `uuid`. Calendar formatting for the interface belongs to `kaap-ui`.
2. **Raw MIME (`Vec<u8>`) exchanged between `ProviderAdapter` and `kaap-render`**: `ProviderAdapter::fetch_message_raw` and `MailStore::{store_raw_message, load_raw_message}` handle the raw RFC 5322 / MIME bytes without depending on `mail-parser`. Parsing, `cid:` resolution, sanitization and normalization stay entirely isolated in `kaap-render`.
3. **`Clock` port injected into `kaap-core`**: `OutboxService` reads the current instant through the `Clock::now() -> Timestamp` trait instead of calling the system clock directly, allowing deterministic unit tests of the bounded exponential backoff.
4. **Separate `MailStore`, `OutboxStore` and `SearchIndex` ports**: the responsibilities of relational storage (accounts, folders, paginated summaries, raw MIME, cursors), of transactional queue (`pending_actions`) and of full-text index (`FTS5`) are separated into three distinct traits in `kaap-core`.

## Alternatives considered

### Integrate `chrono` or `time` into `kaap-domain`
- **Pros**: calendar arithmetic, time zones and formatting directly available on the domain entities.
- **Cons**: adds dependencies and their transitive trees to the pure kernel, whereas SQLite storage, backoff computations and message ordering only require a monotonic Unix UTC timestamp and the UI alone formats dates for display.

### Parse the MIME as early as `ProviderAdapter` or `kaap-core`
- **Pros**: the domain could directly handle extracted HTML or text bodies without going through `kaap-render`.
- **Cons**: would couple `kaap-provider` or `kaap-core` to `mail-parser` and would mix MIME extraction, HTML security and network transport, whereas keeping the raw MIME also guarantees faithful re-interpretation after the rendering pipeline evolves.

### Single monolithic `MailStore` port grouping outbox and FTS5 search
- **Pros**: a single trait to inject into all services and fewer trait types in `kaap-core`.
- **Cons**: forces any test or in-memory double to implement at once the full-text index, the retry queue and the folder CRUD, and freezes the same implementation if search or the outbox evolves toward a dedicated index.

## Consequences

- `kaap-domain` stays strictly limited to `thiserror` and `uuid`, validated automatically by `xtask check-arch`.
- `OutboxService` and `SyncService` are testable end to end in memory and instantly thanks to the doubles of `MailStore`, `OutboxStore`, `Clock` and `ProviderAdapter` confined to `#[cfg(test)]`.
- In return, `kaap-store` implements several traits on `SqliteStore` (and the application layer coordinates `MailStore` and `SearchIndex` when indexing new bodies).

# KAAP technical architecture

KAAP follows a hexagonal architecture (Ports and Adapters). The application core depends neither on the graphical interface, nor on SQLite, nor on a particular network protocol. This separation guarantees the testability of the business domain and the independent addition of new providers or platforms.

## Overview of the crates

The Rust workspace is split around a pure kernel, an isolated email rendering pipeline and specialized adapter crates:

- `kaap-domain`: business entities (`AccountId`, `MessageId`, `FolderId`, `ThreadId`, `AttachmentId`, `Account`, `Folder`, `MessageSummary`, `AttachmentMeta`, `MailAddress`, `Timestamp`), business rules and typed domain errors. No I/O, database, network, asynchronous runtime or UI dependency.
- `kaap-provider`: common trait of the providers (`ProviderAdapter`), IMAP endpoint (`ImapEndpoint`, `ImapTlsMode`), cursors (`ImapCursor`) and synchronization types (`SyncCursor`, `SyncDelta`, `SyncedMessage`, `RemoteMessageId`, `FlagChange`, `MailMutation`, `ProviderCapabilities`, `ProviderError`).
- `kaap-core`: application use cases (`SyncService`, `OutboxService`, search) and definition of the **ports** (asynchronous traits `MailStore`, `OutboxStore`, `SearchIndex`, `SecretStore`, and the `Clock` clock) toward the outside.
- `kaap-store`: local persistence adapter on SQLite, FTS5 and SQLCipher (`rusqlite` with `bundled-sqlcipher-vendored-openssl`) shared bootstrap of the OS application profile (`open_or_init_profile_store`, `default_profile_db_path`) and offline recovery code of the master key (`recovery` module, `recovery.key` file, [ADR-0013](../adr/0013-offline-recovery-key-file.md)).
- `kaap-provider-imap`: IMAP provider adapter on `async-imap`, `tokio-rustls` (`ring`) and `rustls-platform-verifier` (`IMAPS` 993 / mandatory `STARTTLS`, `SPECIAL-USE` mapping, `ENVELOPE` and `BODYSTRUCTURE`).
- `kaap-secrets`: port and adapter for storing passwords, OAuth tokens and the SQLCipher key through the OS keyring (`keyring`), complemented in v0.2 by an optional encrypted vault (`Argon2id` + `XChaCha20-Poly1305`).
- `kaap-render`: standalone pipeline for preparing and rendering emails (`mail-parser`, `cid:` to `data:` resolution, `ammonia` + `cssparser` sanitization, Blitz normalization, embedded `Arimo`/`Tinos`/`Cousine` fallback fonts, `LocalOnlyNetProvider`, `HtmlDocument::from_html` construction). Depends on no UI crate (`kaap-ui`, `dioxus`, `dioxus-native`, `blitz-shell`).
- `kaap-ui`: typed theme tokens (dark, light, system), stylesheet, icons and presentation components in **Dioxus Native** (Blitz engine, Vello rendering). The components receive values and emit callbacks, with no access to storage, to the keyring or to the network. Blitz limits and workarounds: [ADR-0014](../adr/0014-ui-components-theme-and-blitz-limits.md). The inbox screen (`kaap_ui::inbox`) receives view models and emits actions; `check-arch` forbids `kaap-ui` any dependency on the ports, the storage, the keyring or IMAP.
- `apps/kaap-desktop`: desktop composition root. Its library opens the encrypted profile, runs the jobs (local reads, synchronization, loading of messages) on the Tokio runtime, holds the state of the window in two synchronous transitions (`begin`, `finish`) and launches the window with a network lock and a link interceptor ([ADR-0015](../adr/0015-inbox-screen-wiring-and-mail-isolation.md)).
- `apps/kaap-cli`: developer CLI assembling `kaap-core`, `kaap-store`, `kaap-secrets` and `kaap-provider-imap` (zero UI dependency) for the verified addition of an IMAP account, incremental synchronization, offline reading and the recovery code (`recovery create`, `recovery restore`).
- `apps/mobile`: placeholder for the future Android and iOS targets (v0.4).
- `backend/relay`: placeholder for the optional notification relay with no storage of mail bodies (v0.6).
- Future crates planned by the roadmap: provider adapters (`kaap-provider-gmail` in v0.2, `kaap-provider-graph` in v0.3), inbound adapter `kaap-mcp` (v0.5) and future local AI crate `kaap-ai` (status: planned, see [ADR-0010](../adr/0010-optional-local-ai.md)).

```mermaid
flowchart TD
    DESKTOP["apps/kaap-desktop"]
    CLI["apps/kaap-cli (IMAP developer CLI)"]
    MOBILE["apps/mobile (placeholder v0.4)"]
    UI["kaap-ui (Dioxus Native / Blitz + Vello)"]
    RENDER["kaap-render (HTML mail pipeline without UI)"]

    subgraph Core["Business kernel and ports"]
        CORE["kaap-core (Services & Ports)"]
        PROV["kaap-provider (Provider traits)"]
        DOM["kaap-domain (Pure model, zero I/O)"]
        CORE --> PROV
        CORE --> DOM
        PROV --> DOM
    end

    STORE["kaap-store (SQLite + FTS5 + SQLCipher)"]
    SECRETS["kaap-secrets (OS keyring / Vault v0.2)"]
    IMAP["kaap-provider-imap (async-imap + rustls)"]

    DESKTOP --> UI
    DESKTOP --> RENDER
    DESKTOP --> CORE
    DESKTOP --> STORE
    DESKTOP --> SECRETS
    CLI --> CORE
    CLI --> STORE
    CLI --> SECRETS
    CLI --> IMAP
    MOBILE --> UI
    UI --> RENDER
    UI --> DOM
    RENDER --> DOM

    IMAP --> CORE
    IMAP --> PROV
    IMAP --> DOM
    STORE --> CORE
    STORE --> PROV
    STORE --> DOM
    SECRETS --> CORE
    SECRETS --> DOM
```

See also [DEPENDENCIES.md](DEPENDENCIES.md) for the exact matrix of the versions and licenses adopted.

## The ports (traits) of the core

The boundaries between `kaap-core` and the outbound adapters rely on the following traits:

1. **Main storage port (`MailStore`)**: transactional persistence of accounts (`Account`), folders (`Folder`), paginated message summaries (`MessageSummary`), raw MIME (`Vec<u8>`) and synchronization cursors (`SyncCursor`).
2. **Offline action queue port (`OutboxStore`)**: durable management of the `pending_actions` queue through `enqueue(PendingAction)`, `next_due(now)`, `mark_done`, `mark_failed`, `mark_paused_auth` and `reschedule(id, next_attempt_at)` to drive the `OutboxService` service.
3. **Indexing and search port (`SearchIndex`)**: local full-text search per account (`search(account_id, query, limit) -> Vec<MessageId>`), split from the relational storage to isolate the FTS5 queries.
4. **Clock port (`Clock`)**: deterministic supply of the current instant (`now() -> Timestamp` in Unix UTC milliseconds) in order to test without delay or randomness the exponential backoff policies of `OutboxService`.
5. **Provider port (`ProviderAdapter` in `kaap-provider`)**: capabilities of the protocol, authentication check (`verify_auth`), listing of folders (`list_folders`), incremental synchronization (`sync_incremental`), on-demand download of the raw MIME (`fetch_message_raw`), submission of an outgoing message (`send_message`) and application of mutations (`apply_mutation`).
6. **Secrets port (`SecretStore`)**: reading, writing and deletion of a secret identified by an account and a token type, without ever exposing the secret in the SQLite storage.

The adapters provide the concrete implementation of these traits. For the unit and integration tests of the core, in-memory test doubles can implement these traits only in the `#[cfg(test)]` modules, without ever simulating network in production. The `xtask` tool (`cargo run -p xtask -- check-arch`) automatically checks through `cargo_metadata` that `kaap-domain` imports no I/O/UI dependency, that `kaap-core` and `kaap-provider` stay isolated from `kaap-provider-imap` and from the network/TLS crates, that `kaap-provider-imap` stays independent of the storage/keyring/UI and that `kaap-render` depends on no UI crate.

## Main flows

### 1. Inbound synchronization

Synchronization follows an incremental model driven by the locally stored cursor (`UidValidity` / last `UID` for IMAP, `historyId` for Gmail, `deltaLink` for Graph).

```mermaid
sequenceDiagram
    participant P as ProviderAdapter
    participant A as kaap-core
    participant S as SecretStore (kaap-secrets)
    participant D as MailStore (kaap-store / SQLCipher)
    participant UI as kaap-ui (Dioxus Native)

    A->>D: Read the sync cursor of the account
    A->>S: Retrieve the token or password
    A->>P: Incremental sync from the cursor
    P-->>A: New messages, changed flags, deletions, new cursor
    A->>D: Atomic transaction (update messages + FTS5 + cursor)
    A-->>UI: Thread update event
```

### 2. Sending and offline mutations

Every user action first goes through a durable local write so that the interface responds immediately even without network.

```mermaid
sequenceDiagram
    participant UI as kaap-ui (Dioxus Native)
    participant A as kaap-core
    participant D as MailStore / Outbox
    participant P as ProviderAdapter

    UI->>A: Send request (or archive / read)
    A->>D: Save draft + action in pending_actions
    A-->>UI: Immediate local confirmation (pending status)
    Note over A,P: As soon as a connection is available
    A->>D: Read the next pending action
    A->>P: Run the send or the remote mutation
    alt Success
        P-->>A: Remote identifier / confirmation
        A->>D: Mark the action done and update the message
        A-->>UI: Synchronized status
    else Transient error
        P-->>A: Network or quota error
        A->>D: Schedule a new attempt (backoff)
    end
```

### 3. Reading and local search

- **Reading a message**: `kaap-desktop` loads the raw message from the local database, or downloads it once and then stores it. `kaap-render` prepares it off the interface thread (`prepare_eml_embedded`: `mail-parser`, `cid:` resolution, `ammonia` + `cssparser` sanitization, with no stylesheet, class, identifier or remote address). `kaap-ui` inserts this fragment into the reading area. Remote elements are only requested after "Afficher les images" (show images), for this message only.
- **Local search**: the search does not depend on the remote server. `kaap-desktop` queries the `SearchIndex` port, implemented by `kaap-store` on the FTS5 virtual table (sender, subject, preview), encrypted at rest through SQLCipher. Filtered and paginated lists go through the `MessageQuery` port.

## Tokio threading and execution model

The Dioxus Native / Blitz graphical interface runs on a Winit event loop on the main thread. No blocking operation (network, heavy encryption, SQLite) may run on this thread.

- **Main thread (UI)**: runs the Dioxus Native VirtualDOM, the Blitz style/layout resolution and the Vello rendering.
- **Multi-thread Tokio runtime**: hosted by the application binary (`apps/kaap-desktop`), it runs the network tasks (IMAP IDLE, HTTP/TLS clients, worker of the outgoing queue, periodic refresh).
- **SQLite / SQLCipher operations**: the synchronous calls to `rusqlite` are isolated on a dedicated worker through `tokio::task::spawn_blocking` to avoid blocking the Tokio worker threads and to serialize writes cleanly.
- **UI <-> Core bridge**: communication is asynchronous by typed messages through bounded `tokio::sync::mpsc` channels and non-blocking wake-up of the UI loop.

## Offline handling and pending action queue

The `pending_actions` queue guarantees that no user intention is lost during a network outage or a closing of the application:

- **Persistence before execution**: each send or state change is written to SQLite before any network attempt.
- **Idempotence and order**: each action carries a unique `UUIDv7` identifier generated locally, a type, a serialized payload, an attempt counter and an eligibility date.
- **Recovery on error**: temporary network errors trigger a bounded exponential backoff. Authentication errors pause the action and ask the user to re-authenticate. Permanent errors move the action to a failed state actionable by the user without blocking the rest of the queue.

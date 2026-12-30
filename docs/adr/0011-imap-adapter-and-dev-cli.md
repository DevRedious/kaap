# 0011: IMAP adapter (`kaap-provider-imap`) and developer CLI (`kaap-cli`)

- **Status**: Accepted
- **Date**: 2026-12-21

## Context and problem

The roadmap (v0.1) requires a first complete provider adapter for inbound IMAP synchronization, respecting the hexagonal architecture (ADR-0005), the Tokio runtime (ADR-0003), SQLCipher persistence (ADR-0004) and the OS keyring (ADR-0006).

Constraints adopted:

- No dependency on OpenSSL in the IMAP network layer and no cleartext connection accepted (`IMAPS` implicit TLS by default on port `993`, `STARTTLS` mandatory on other ports such as `143`).
- TLS certificate verification relying on the trust store of the operating system through `rustls-platform-verifier`.
- Incremental synchronization driven by a cursor combining `UIDVALIDITY` and the last known `UID`, with reliable detection of mailbox resets (`UIDVALIDITY` changed).
- Bounded initialization on `INBOX` (last 200 messages on the first pass) by reading envelopes (`ENVELOPE`, `FLAGS`, `INTERNALDATE`, `BODYSTRUCTURE`) without downloading or parsing the MIME bodies during the listing.
- A developer CLI tool (`apps/kaap-cli`) independent of Dioxus Native must make it possible to register an account after a real authentication check, to synchronize the local database and to list messages offline.

## Decision

1. **`crates/kaap-provider-imap` adapter** implementing `kaap_provider::ProviderAdapter` with:
   - `async-imap 0.12.0` (`runtime-tokio`) and `imap-proto 0.17.0`;
   - `tokio-rustls 0.26.6`, `rustls 0.23.49` (`ring` cryptographic provider, without `aws-lc-rs` or OpenSSL), `rustls-platform-verifier 0.7.1` and `rustls-pki-types 1.16.0`;
   - resolution of the `SPECIAL-USE` roles (`\Sent`, `\Drafts`, `\Archive`, `\Trash`, `\Junk` and `INBOX`);
   - decoding of RFC 2047 encoded words (`B` and `Q`) in the `Subject` headers and sender names;
   - explicit timeouts per network operation (`30s` by default) and logging with no leak of password or mail body.
2. **Enriched synchronization contract (`kaap-provider` and `kaap-store`, migration v2)**:
   - `ImapEndpoint` (`host`, `port`, `ImapTlsMode`) persisted in the `imap_endpoints` table;
   - remote identity `RemoteMessageId::Imap { mailbox, uid_validity, uid }` indexed in `message_remote_ids` with a uniqueness constraint `(account_id, provider, remote_scope, remote_key)` to make `apply_sync_delta` idempotent;
   - cursor encoded as `imap:v1:<uid_validity>:<last_uid>` triggering a resynchronization of the mailbox (`resynced_folders`) when `UIDVALIDITY` changes.
3. **Shared profile bootstrap (`kaap-store`)**:
   - OS application location through `directories 6.0.0` (`default_profile_db_path()`) and `open_or_init_profile_store()` generating at first launch a random master key (`rand 0.9.5`) saved in the OS keyring.
4. **`apps/kaap-cli` binary** (`clap 4.6.10`, `rpassword 7.5.5`, `chrono 0.4.46`):
   - `kaap-cli account add --email <addr> --host <host> [--port 993]` reads the password masked at the terminal, runs `verify_auth` before any disk or keyring write, then saves account, endpoint and secret;
   - `kaap-cli sync` synchronizes the configured IMAP accounts through `SyncService`;
   - `kaap-cli list [--limit 20]` reads only the local SQLCipher database with no network call.
5. **Automated boundary check (`xtask check-arch`)**:
   - forbids `kaap-domain`, `kaap-core` and `kaap-provider` any dependency on `kaap-provider-imap` or the network/TLS crates;
   - forbids `kaap-provider-imap` any dependency on `kaap-store`, `kaap-secrets`, `kaap-ui` or `openssl-sys`.

## Alternatives considered

### Synchronous IMAP client (`imap` on `spawn_blocking`)
- **Pros**: simple synchronous network code.
- **Cons**: ties up one pool thread per session and complicates cancellation by timeout and the future `IDLE` handling under Tokio.

### `native-tls` / OpenSSL TLS stack or `rustls` with `aws-lc-rs`
- **Pros**: familiar API on some distributions.
- **Cons**: `native-tls` reintroduces an OpenSSL system dependency on Linux and `aws-lc-rs` requires an additional CMake/C compiler for cross-building. The `rustls` + `ring` + `rustls-platform-verifier` combination stays lighter while respecting the OS certificate store.

### Full MIME download during `sync_incremental`
- **Pros**: immediate preview of the body with no additional request.
- **Cons**: prohibitive latency and bandwidth on large mailboxes as soon as the list is displayed. The contract keeps `fetch_message_raw` on demand when a message is opened.

## Consequences

- The `apps/kaap-desktop` and `apps/kaap-cli` binaries share the same SQLCipher profile and the same OS keyring with no coupling to the graphical interfaces.
- Full loading of MIME bodies, SMTP sending (`kaap-provider-smtp` or a dedicated outbound adapter) and `IMAP IDLE` stay out of scope for this step and will rely on `fetch_message_raw` and `OutboxService`.
- Two points coming from `cargo deny check` are tracked and framed in `deny.toml` and `THIRD_PARTY.md`:
  - `webpki-root-certs 1.0.12` (pulled transitively by `rustls-platform-verifier`) under the `CDLA-Permissive-2.0` license added as a targeted exception;
  - informational maintenance advisory `RUSTSEC-2026-0543` on `chrono 0.4.46` (required transitively by `async-imap 0.12.0` with no reported vulnerability), to be reassessed at a future version of `async-imap`.

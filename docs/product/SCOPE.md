# Product scope and roadmap

This document defines the incremental breakdown of KAAP, from the desktop MVP to the extended integrations, as well as what the project explicitly refuses to cover.

## Roadmap by milestones

### v0.1: Linux desktop MVP (single-account IMAP/SMTP)

Goal: prove the complete chain end to end on a clean architectural foundation, usable daily for a standard account.

- A single account configured through IMAP (with basic incremental synchronization and IDLE if available) and SMTP sending.
- Interface in Dioxus Native (Blitz + Vello) and safe reading of messages through `kaap-render` (HTML/CSS sanitization, Blitz normalization, local `cid:` resolution, default blocking of images, external CSS, web fonts and tracking pixels).
- Banner of blocked remote elements with an explicit "Show" action (per message or sender) and neutral frames keeping the dimensions and `alt` texts.
- Switch to plain text display and opening of links in the system browser after the real URL is displayed.
- Instant local search through SQLite FTS5 on a database encrypted by SQLCipher.
- Simple sending: compose, reply and reply to all in plain text, with a persistent offline send queue.
- Storage of the credentials and of the SQLCipher key in the Linux system keyring (`org.freedesktop.secrets` mandatory in v0.1, explicit error if it is absent).
- Desktop application targeting Linux first.

### v0.2: Gmail API, OAuth 2.0, multi-account and optional local vault

Goal: introduce a first modern API-based provider and generalize the unified workspace.

- Gmail adapter relying on Gmail API, OAuth 2.0 with PKCE and incremental synchronization through `historyId`.
- Handling of several simultaneous accounts (combination of IMAP/SMTP and Gmail) in unified views or views filtered by account.
- Silent and secure renewal of OAuth tokens through the system keyring.
- Addition of an optional local vault that the user can explicitly enable on Linux without Secret Service, protected by a master password (`Argon2id` + `XChaCha20-Poly1305`).

### v0.3: Microsoft Graph

Goal: cover Microsoft 365 professional accounts and Outlook.com.

- Microsoft Graph adapter with OAuth 2.0 and incremental synchronization through Delta Query.
- Alignment of folders, labels and read states with the common domain model.
- Extended and stabilized desktop support on Linux, Windows and macOS.

### v0.4: Mobile (Android and iOS)

Goal: share the Rust core on mobile with ergonomics suited to touch.

- Android and iOS interfaces in Dioxus Native reusing the domain, storage, rendering and synchronization crates.
- Local periodic synchronization suited to the mobile energy and background constraints (with no relay server).

### v0.5: Local services layer and MCP

Goal: open KAAP to authorized assistants or scripts without sacrificing control of the data.

- Exposure of a local services API through MCP (Model Context Protocol).
- Granular permissions per account, per folder and per type of action (read-only by default, explicit validation for creating drafts or sending).
- Local audit log of each request handled by the MCP server.

### v0.6: Optional notification relay (proposed)

Goal: allow fast push notifications on mobile without compromising privacy.

- Optional and self-hostable relay sending only wake-up signals with no storage at all of mail bodies, attachments or durable tokens (see [ADR-0007](../adr/0007-optional-notification-relay.md)).

## Explicit non-goals

To avoid feature creep and preserve the maintainability of the Rust core, the following items are excluded from the scope:

- **No web client and no hosted webmail server**: KAAP stays a native application installed on the user's devices.
- **No permanent storage of messages on a KAAP server**: no cloud mirror, no remote indexing and no hosted backup copy of the mailboxes.
- **No telemetry and no trackers**: no collection of usage analytics, no error report sent without a deliberate action of the user.
- **No all-in-one office suite in the MVP**: no calendar, advanced task manager, complete address book or instant messaging in v0.1.
- **No PGP or S/MIME encryption in the first versions**: end-to-end encryption of messages may be evaluated later, once the foundation is stabilized.
- **No server-side Sieve editing engine**: handling complex rules on the provider server side is not an initial goal.
- **No mail server implementation**: KAAP is a client (MUA) and replaces neither an IMAP server nor an SMTP relay (MTA).
- **No silent AI access**: no automatic analysis of messages by a remote or local model without explicit activation and authorization.

## License

License to be decided before the first public release. The Royalty-Free license of Slint is no longer a topic since Slint is ruled out.

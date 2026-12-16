# Data model and local persistence

## Core entities
- Account: local ID, provider kind, provider account ID, display identity, opaque credential reference, granted scopes, capabilities, sync status.
- Message: local ID, account ID, provider message/thread IDs, normalized headers, timestamps, body representation, provider flags and labels.
- Conversation: local grouping plus preserved provider thread semantics; provider thread IDs are not necessarily portable.
- Workspace: user-defined area, with message associations, tags, saved views and rules.
- Attachment: metadata in database, content in managed local file store, lazy download and integrity verification.
- Sync checkpoint: cursor per account/stream, mailbox identity, UIDVALIDITY where relevant, last success and recovery state.
- Outbox operation: operation ID, account, type, non-secret payload, attempts, retry schedule, status and reconciliation identifiers.

Provider message identifiers are unique only within the relevant account/provider connection.

## Persistence
SQLite is the initial relational store; use migrations from the first persisted release, foreign keys, transactional cursor advancement, and indexes for account/provider IDs/timestamps/unread/workspace. FTS5 is the initial local search candidate; verify the bundled SQLite build.

Message bodies, indexes and attachments require a reviewed at-rest encryption plan. OAuth tokens belong in platform secure credential stores; SQLite stores only opaque references.

## Encryption decision
SQLCipher versus application-level and platform-specific encryption remains unresolved. Evaluate cross-platform packaging, FTS, backup/restore, key loss and migration before choosing.

## Multi-device
Each device has its own database and cursor. Provider-owned changes converge through the provider. Local-only metadata does not automatically sync. A future encrypted metadata sync must define conflict resolution, device identity, deletion propagation and recovery.

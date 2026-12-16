# Architecture

## Status
This is target architecture, not a claim that the components are implemented. UI framework, encryption library, and provider details remain subject to ADR review and prototype validation.

## Style
Start with a modular Rust application, not microservices. Keep network, persistence, provider adapters, and presentation behind explicit boundaries. Add a hosted notification relay only where required.

## Layers
1. Presentation — desktop/mobile UI, navigation, accessibility and rendering boundary.
2. Application — use cases, orchestration, validation and authorization.
3. Domain — provider-neutral accounts, messages, conversations, workspaces and rules.
4. Provider adapters — Gmail, Microsoft Graph, IMAP, SMTP and inbound webhooks.
5. Synchronization — cursors, checkpoints, event normalization, deduplication and recovery.
6. Persistence — local database, migrations, search, attachments and outbox.
7. Platform adapters — credentials, notifications, filesystem, deep links and background execution.
8. Optional infrastructure — notification relay and webhook receiver, without mailbox archive.

## Dependency direction
Presentation -> Application -> Domain. Provider adapters implement application-facing contracts. Storage implements persistence contracts. Domain must not depend on UI, HTTP, OAuth or provider SDKs.

## Local-first ownership
Each device has its own database and attachment cache. The mail provider remains authoritative for provider-owned messages, labels, folders and sent state. KAAP is authoritative for local-only workspaces and rules on that device until an optional encrypted metadata-sync protocol is designed.

## Synchronization
Initial sync establishes a cursor; incremental sync applies changes; notifications are hints, not authority; recovery handles missed events and cursor invalidation. Outgoing operations use a durable local outbox and reconciliation.

## Initial crates
- mail-domain: provider-neutral types.
- mail-provider-api: capabilities and adapter contracts.
- mail-application: use-case boundary.
- mail-storage: local persistence.
- mail-sync: synchronization coordination.
- apps/desktop: desktop shell.
- apps/mobile: future adapted mobile shell.
- backend/notification-relay: optional future service.

## Constraints
No database/provider calls from UI; no provider-specific models in domain; no secrets or message content in logs; no hidden network or AI processing.

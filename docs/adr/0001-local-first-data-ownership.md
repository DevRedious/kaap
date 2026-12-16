# ADR 0001 — Local-first data ownership

- Status: Proposed
- Date: 2026-12-16

## Context
KAAP should unify mail without becoming a central mailbox host. Each device owns its local database and cache.

## Proposed decision
- Store synchronized mail and local organization metadata on the user's device.
- Keep provider-owned state authoritative at the mail provider.
- Keep workspaces and rules local-only in the initial release.
- Do not store message bodies or attachments on an optional notification relay.
- Make export and deletion first-class.
- Defer multi-device sync of local-only metadata until an encrypted protocol is designed.

## Consequences
Reduced central data retention, but devices synchronize independently. Workspace metadata does not automatically follow the user. Database encryption, backup, recovery and migration require explicit design.

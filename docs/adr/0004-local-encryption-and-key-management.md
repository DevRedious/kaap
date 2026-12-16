# ADR 0004 — Local encryption and key management

- Status: Proposed
- Date: 2026-12-16

## Context
KAAP stores private mail, account metadata and attachments locally across desktop and mobile systems.

## Options
Evaluate SQLCipher, application-level encryption, and platform-managed encrypted storage, including hybrid strategies.

## Proposed decision
No encryption library or key hierarchy is selected in the scaffold. Evaluate OS support, key generation/storage/rotation/loss, FTS compatibility, attachments/temp files, backups, migration, performance and licensing.

OAuth tokens must use platform credential storage independently from message database encryption.

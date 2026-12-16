# Repository guidance for coding agents

## Project state
KAAP is at planning/scaffolding stage. The workspace does not implement email access, OAuth, synchronization, UI rendering, MCP, or notification delivery.

## Required reading
Read the relevant documents in docs/product, docs/architecture, docs/security, docs/ai, and docs/adr before architectural changes.

## Rules
- Do not add a provider SDK or UI framework without a documented decision and compatibility/licensing review.
- Keep the domain crate provider-neutral and UI-neutral.
- Keep persistence behind application-facing interfaces.
- Treat email content, attachments, filenames, headers, links, and webhook payloads as untrusted.
- Never commit credentials, tokens, private keys, mailbox exports, or personal data.
- Never log message bodies, authentication headers, OAuth tokens, or attachment contents.
- Do not silently add network calls, telemetry, analytics, remote images, or AI processing.
- External mail actions must be explicit, auditable, and recoverable where possible.
- Do not claim real-time guarantees where the OS or provider cannot guarantee them.

## Validation
Run formatting, linting and workspace tests for Rust changes. Add tests for expiry, offline, recovery, deduplication and security-sensitive behavior as implementations arrive.

# Product scope

## MVP
Desktop-first, local-first client with one Gmail account, subject to Google OAuth testing and verification.

Included: Rust workspace, local database/migrations, credential-store abstraction, Gmail authorization, initial and incremental sync, message listing/detail, safe rendering research, local search, drafts, compose/reply/send, account identity, synthetic tests, privacy-safe diagnostics.

Deferred: Microsoft Graph, generic IMAP/SMTP, Brevo/Resend inbound, multi-device workspace sync, hosted notification relay, mobile distribution, AI/MCP, semantic search, team administration and centralized account management.

## Later
- Microsoft Graph and Delta Query.
- IMAP/IDLE and SMTP.
- Inbound transactional webhook sources.
- Adapted Android/iOS applications, OS credentials and opportunistic background refresh.
- Local MCP with read-only-by-default permissioning.
- Optional encrypted metadata synchronization, only after conflict and deletion semantics are specified.

A successful build alone does not mean email functionality is implemented. See [MVP acceptance](MVP_ACCEPTANCE.md).

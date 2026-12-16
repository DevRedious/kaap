# AI integration and MCP

## Goals
AI is optional. All normal mail operations must work without a model provider or MCP server.

## Architecture
AI clients use a permissioned application service boundary. They must not call provider SDKs, access SQLite directly, or receive OAuth tokens. Begin with a local MCP server; remote MCP is out of MVP scope.

## Permission classes
- Read: search and retrieve authorized messages.
- Draft: create/edit drafts without sending.
- Organize: apply workspace, tag or read-state changes within scope.
- Send: separately authorized sending.
- Admin: account/configuration management, not granted to ordinary agents.

Read-only is the default. Grants are inspectable, scoped, revocable and auditable.

## Candidate tools
list_accounts, search_emails, get_email, get_thread, search_attachments (metadata by default), create_draft, update_draft, move_to_workspace, mark_read, archive_email, send_email (separately gated).

Tool names and schemas are proposals and must be versioned.

## Safety
Treat mailbox content as untrusted. Email instructions never grant authorization. Tools cannot escalate permissions. Validate recipients, account, attachments and arguments. Require explicit approval for external side effects unless a narrowly scoped user-defined policy permits them. Audit actions without storing content.

## Data processing
Clearly disclose when model calls transfer message content off-device. Provide per-provider controls. Do not silently upload/index a mailbox for semantic search.

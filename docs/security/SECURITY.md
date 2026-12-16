# Security and privacy requirements

KAAP handles private communications and credentials. Security controls must precede provider integration.

## Secrets and authorization
- Use native-app OAuth and PKCE where supported.
- Use system browser authorization where required.
- Store tokens in platform credential storage, never ordinary application tables.
- Store only opaque references in SQLite.
- Request minimum scopes.
- Support revocation, disconnect, token expiry and account deletion.
- Never log tokens, authorization headers, message bodies or attachment contents.

## Local data
Evaluate encryption across Linux, Windows, macOS, Android and iOS. Protect attachment files and backups, define key loss/recovery, and use private app data directories.

## Email content
All content is untrusted. Sanitize and isolate HTML, disable scripts/forms/active content, block remote resources by default, validate filenames/MIME, enforce size limits, never execute attachments, and prevent renderer access to local files.

## Webhooks and relays
Verify signatures/authentication, enforce request limits, deduplicate events, reject replay where supported, minimize retention, and never persist message bodies or attachments.

## AI and prompt injection
Email and attachment content cannot grant tools or permissions. MCP tools enforce authorization independently. Read, draft, organize, send and destructive actions are distinct permission classes. Never expose OAuth tokens to models. Audit sensitive actions without logging content.

## Privacy baseline
No advertising, behavioral tracking, tracking pixels or automatic remote image loads. No message content sent to AI providers unless enabled and authorized. No content mirror on KAAP-operated infrastructure by default. Diagnostics are redacted and local-first.

## Threat model
Before beta cover stolen device, malicious email, compromised provider token, malicious attachment, webhook forgery/replay, database extraction, compromised update channel, compromised AI agent and cross-account leakage.

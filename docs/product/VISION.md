# KAAP — Product vision

KAAP is a local-first, cross-platform email workspace. It unifies personal, professional, and service-generated mail while preserving the relationship with each original provider.

## Principles
1. Local-first ownership: mail content and personal organization live on each device.
2. Provider independence: Gmail, Microsoft, IMAP/SMTP, and inbound transactional services use separate adapters.
3. User-controlled organization: workspaces and rules are independent from provider folders and labels.
4. Resilient synchronization: use push where available, incremental cursors, and recovery.
5. Privacy by default: no advertising, tracking pixels, behavioral analytics, or unapproved disclosure.
6. Optional AI: permissioned tools; normal mail works without AI.
7. Platform-aware UX: shared Rust core, adapted desktop and mobile experiences.

## Platforms
Desktop: Linux, Windows, macOS. Mobile: Android and iOS. The first engineering target is a working desktop foundation; mobile packaging and background execution require separate validation.

## Audiences
Personal multi-account users, professionals and small organizations, and potentially public/commercial users after security, privacy, licensing, and provider verification.

## Success criteria
- Multiple accounts and sender identities are clear.
- Synchronized messages remain readable offline.
- Sending and provider-side changes are reflected locally.
- Internal organization is independent of provider semantics.
- Sync recovers after offline periods, process termination, token expiry, and missed notifications.
- Private content is not shared with third parties without explicit user authorization.

## Non-goals
KAAP is not a mail-hosting provider, does not promise instant delivery while an OS suspends the app, and does not require central storage of mailbox contents.

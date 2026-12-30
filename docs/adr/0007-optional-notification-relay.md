# 0007: Optional notification relay with no storage of mail bodies

- **Status**: Proposed
- **Date**: 2026-12-20

## Context and problem

On desktop, the client can maintain an IMAP IDLE connection or periodic checks with no major impact on battery life. On mobile (v0.4), maintaining persistent connections in the background is restricted by Android and iOS (Doze, background task limits) and consumes battery. In parallel, KAAP refuses to become a cloud service hosting the users' mailboxes.

## Decision

Keep this mechanism **optional** and postpone it to **v0.6**. In **v0.4**, the mobile version exclusively uses **local periodic synchronization** managed by the background tasks of the mobile system, with no relay server.

From v0.6 onwards, the optional notification relay (`backend/`) will only be able to trigger wake-up push notifications to the device, without **ever storing message bodies, attachments or mailbox indexes**. When a notification arrives, the mobile application wakes up and queries the mail provider directly.

## Alternatives considered

### Local periodic wake-up only on mobile (chosen for v0.4)
- **Pros**: 100% autonomous architecture with no server to operate or self-host, minimal privacy surface, delivery of the mobile v0.4 not blocked by the operation of a backend.
- **Cons**: notifications potentially delayed by several minutes on iOS and Android under power-saving restrictions.

### Full relay with an encrypted mirror of the messages on the backend side (rejected)
- **Pros**: rich instant notifications with full preview and cloud search possible.
- **Cons**: head-on contradiction with the local-first and privacy principles of KAAP; requires keeping long-term OAuth tokens on a central server, strongly increasing the security risk, the legal liability and the hosting costs.

## Consequences

- The desktop client (v0.1 to v0.3) and the first mobile client (v0.4) work entirely without any relay backend.
- From v0.6 onwards, the user will explicitly choose between autonomous periodic synchronization and enabling the optional (self-hostable) relay.

## Validation criteria (before moving to v0.6)

1. **Provider push subscription model**: check how to receive signals without storing full secrets (e.g. Gmail Pub/Sub or Microsoft Graph webhooks to a self-hostable relay).
2. **iOS / Android constraints**: validate the silent wake-up (`content-available` / FCM data messages) to fetch the header locally before displaying the notification.
3. **Degraded mode**: guarantee that fully disabling the relay never affects the reception or the synchronization of messages when the app is opened.

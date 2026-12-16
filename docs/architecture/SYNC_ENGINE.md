# Synchronization engine

## Principles
Event-driven where possible; incremental; durable account-scoped cursors; notifications are hints; recovery is first-class; no absolute instant-delivery guarantee while offline or suspended.

## Gmail
Use Gmail API initial sync and History API for incremental changes. Gmail push uses users.watch and Google Cloud Pub/Sub, requiring an HTTPS-reachable backend receiver. Watch subscriptions expire and need renewal. Without a relay, local apps use adaptive checks while active/resuming and reconcile with History.

## Microsoft Graph
Use change notifications where a registered public HTTPS endpoint is available; use Delta Query for reconciliation. Subscription expiration and renewal are explicit states.

## IMAP
Discover capabilities, track UIDVALIDITY and UIDs, use IDLE where supported, reconnect safely, and scan the relevant UID range after interruption. Use bounded adaptive fallback when IDLE is unavailable or unreliable.

## Inbound webhooks
Transactional inbound events are not equivalent to a full mailbox. Verify provider signatures, deduplicate event IDs, normalize event types, and respect provider retries and retention.

## State machine
idle, connecting, initial_sync, syncing, waiting_for_event, offline, authentication_required, rate_limited, recovering, error.

## Event processing
1. Receive notification or determine a sync check is due.
2. Validate and scope it to an account.
3. Fetch authoritative provider changes.
4. Normalize changes.
5. Deduplicate.
6. Apply transactionally.
7. Update search and derived state.
8. Advance cursor only after durable commit.
9. Notify UI.

## Recovery
Use exponential backoff with jitter, respect Retry-After, stop on revoked credentials, reconcile uncertain sends, recover invalid cursors safely, and bound batch/memory use.

## Local-only and relay modes
Local-only mode syncs while running and uses OS background facilities opportunistically. An optional user-operated relay receives provider webhooks and forwards minimal wake-up events. It must not store message bodies or attachments.

Measure provider notification, relay transport, device wake, provider fetch, local commit and UI latency separately.

# Optional notification relay

This directory reserves a future, user-operated notification relay.

The relay exists only to receive provider webhooks that cannot reach a local-only device and to forward minimal wake-up events to authorized devices.

Non-goals:
- No permanent mailbox mirror.
- No message-body or attachment storage.
- No provider credentials exposed to AI agents.
- No requirement for the local-only product mode.

Before implementation, define authentication, device registration, webhook verification, event deduplication, retention, abuse limits, and deletion behavior. The relay is not part of the MVP.

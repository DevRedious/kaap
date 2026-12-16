# ADR 0003 — Event-driven synchronization and recovery

- Status: Proposed
- Date: 2026-12-16

## Context
Low-latency updates are required without a fixed two-minute loop. Push capabilities differ and can require a public receiver.

## Proposed decision
Use provider change notifications where available; treat them as hints; fetch authoritative changes; persist per-account cursors; use transactional application; implement adaptive fallback and reconnect recovery. Keep an optional user-operated relay separate from mailbox storage. Do not promise instant delivery where provider, network or OS lifecycle cannot guarantee it.

## Consequences
Gmail Pub/Sub and Microsoft Graph webhooks need an accessible receiver and subscription lifecycle. Strictly local deployment cannot receive push while the app is closed. Recovery and deduplication are mandatory.

# Product roadmap

Milestones are ordered by dependency. Dates are intentionally omitted until technical spikes and resource constraints are measured.

## M0 — Repository and architecture
- [x] Initialize private repository and README.
- [ ] Review proposed ADRs.
- [ ] Validate Rust workspace and CI.
- [ ] Select UI after platform/accessibility/rendering/licensing spike.

## M1 — Local application foundation
- [ ] Domain model and application service contracts.
- [ ] SQLite migrations and repository interfaces.
- [ ] Platform credential-store abstraction.
- [ ] Desktop shell and navigation prototype.
- [ ] Synthetic fixtures and integration test harness.

## M2 — Gmail read path
- [ ] OAuth/PKCE and scope review.
- [ ] Account lifecycle and initial sync.
- [ ] Incremental History sync.
- [ ] Message/conversation normalization.
- [ ] Safe body rendering.
- [ ] Local search and offline reading.

## M3 — Mail operations
- [ ] Drafts, compose, reply, forward and send.
- [ ] Read/archive/delete operations.
- [ ] Attachment handling.
- [ ] Durable outbox and uncertain-send reconciliation.

## M4 — Resilient notifications
- [ ] Local scheduling and recovery.
- [ ] Optional Pub/Sub relay spike.
- [ ] Missed-event and lifecycle tests.
- [ ] Resource and latency measurements.

## M5 — Workspaces
- [ ] Workspace organization, tags, saved views.
- [ ] Rules engine.
- [ ] Import/export of local organization metadata.

## M6 — Mobile
- [ ] Slint/native mobile UX and build spike.
- [ ] Android/iOS integration.
- [ ] Credential store, push and background constraints.
- [ ] Offline and lifecycle testing.

## M7 — Providers
- [ ] Microsoft Graph.
- [ ] IMAP/IDLE and SMTP.
- [ ] Brevo and Resend inbound events.

## M8 — AI
- [ ] Application-level tool interface and local MCP.
- [ ] Read-only tools, then draft/organization permissions.
- [ ] Gated send operations.
- [ ] Prompt-injection and permission tests.

## M9 — Commercial readiness
- [ ] License/contribution strategy.
- [ ] Provider verification requirements.
- [ ] Privacy notice and data-processing review.
- [ ] Security audit, packaging, signing and updates.

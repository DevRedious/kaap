# MVP acceptance checklist

## Foundation
- [ ] Workspace builds on supported desktop CI targets.
- [ ] Domain types do not depend on UI or provider SDKs.
- [ ] Database migrations are versioned and tested.
- [ ] Platform-standard local data paths are used.
- [ ] Secrets use platform credential storage.
- [ ] Fixtures contain no real mailbox data.

## Gmail
- [ ] OAuth uses installed-app flow, PKCE, and system browser.
- [ ] Scopes are minimal and documented.
- [ ] Account can be added, disconnected, and removed.
- [ ] Provider identifiers and thread semantics are preserved.
- [ ] MIME bodies and attachments are handled safely.
- [ ] Cached content is readable offline.

## Synchronization
- [ ] Initial sync resumes after interruption.
- [ ] Incremental sync has durable per-account cursors.
- [ ] Invalid cursors trigger safe recovery.
- [ ] Duplicate events do not duplicate messages.
- [ ] Retries respect rate limits and are bounded.
- [ ] Missed push events are recovered.
- [ ] Normal desktop online operation does not require a fixed two-minute polling loop.

## Operations
- [ ] Drafts and queued operations survive restart.
- [ ] Send operations identify the sender account.
- [ ] Uncertain sends are reconciled before retry.
- [ ] Provider-side changes are reflected locally.
- [ ] Unsupported operations are explained accurately.

## Security and quality
- [ ] Tokens are not stored in ordinary application tables or logs.
- [ ] HTML email is sandboxed and sanitized.
- [ ] Remote content is blocked by default.
- [ ] Attachments are treated as untrusted.
- [ ] AI access is opt-in and permissioned.
- [ ] No advertising trackers or behavioral analytics.
- [ ] Formatting, linting, and tests pass.
- [ ] Recovery, malformed input, and account isolation are tested.

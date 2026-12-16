# Operations and observability

## Local application
Diagnostics must not disclose private communications. Record operation category, provider kind, duration, retry count and normalized error code. Avoid subjects, senders, recipients, bodies, attachment names, tokens and raw provider responses.

## Synchronization health
Expose per-account last successful sync, current state, normalized error, credential status, cursor/recovery status and pending outbox count.

## Optional relay
May retain provider subscription metadata, device registrations, delivery receipts and short-lived deduplication keys. No message content. Define retention and deletion before deployment.

## Support bundle
Opt-in, previewable and redacted. Never include message content, attachment content, credentials or raw authorization headers by default.

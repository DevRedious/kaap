# Contributing to KAAP

KAAP is in its architecture and scaffolding stage. Read the product and architecture documents before introducing implementation or dependencies.

## Engineering rules
- Keep provider APIs behind adapter boundaries.
- Keep provider-specific models out of the domain layer.
- Never commit credentials, mailbox exports, real email content, or personal data.
- Keep OAuth tokens out of SQLite, logs, fixtures and issue reports.
- Do not introduce telemetry, tracking, remote image loading, or AI processing without an explicit decision.
- All email content and attachments are untrusted.
- External side effects must be explicit, auditable, and recoverable where possible.
- Add tests for failure and recovery paths.
- Record material design decisions as ADRs.

## Local checks
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The desktop binary is only a scaffold marker, not a usable mail client.

## Pull requests
Use the PR template. Document scope, architecture impact, privacy/security impact, tests and limitations.

## Licensing
No open-source or commercial license is selected. Do not assume permission to redistribute or commercially reuse the repository. Decide licensing and contribution terms before accepting external contributions or publishing source code.

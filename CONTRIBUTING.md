# Contributing to KAAP

KAAP is currently in its framing and architectural foundation phase. Read [README.md](README.md), [AGENTS.md](AGENTS.md), and the documents under `docs/` before proposing changes or adding dependencies.

## Engineering Rules

- Keep source code, file names, identifiers, and Conventional Commit messages in English.
- Write all documentation under `docs/` in French, without em-dashes.
- Respect hexagonal boundaries: keep `kaap-domain` free of UI, SQLite, and provider-specific types.
- Never commit real emails, mailbox fixtures with personal data, credentials, tokens, or simulated network functionality.
- Never use `.unwrap()` or `.expect()` outside tests. Use `thiserror` in library crates and `anyhow` only in binary entry points.
- Record every architectural decision as an ADR under `docs/adr/`.
- Verify the latest stable version and license (`MIT` or `Apache-2.0` preferred) before proposing any new crate dependency.

## Local Checks

Before every commit or pull request (once the Cargo workspace is initialized), run:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Git Workflow

- Always work on a dedicated branch; never commit or push directly to `main`.
- Wait for explicit maintainer approval before pushing branches if working as an automated contributor.

## Licensing

No open-source or commercial license has been selected yet. All rights are reserved until a license file is explicitly added to the repository.

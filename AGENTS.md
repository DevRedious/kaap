# AGENTS.md

Permanent engineering and workflow rules for **KAAP**, a local-first, cross-platform email client written entirely in Rust. Read [README.md](README.md) first for product direction and repository overview.

## Language and Formatting

- **Code and Git**: Write all source code, file names, identifiers, and commit messages in English.
- **Commits**: Follow the [Conventional Commits](https://www.conventionalcommits.org/) specification (e.g., `feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`).
- **Documentation**: Write all documentation under `docs/` in French.
- **Typography**: Never use em-dashes in any text.

## Integrity and Security

- Never commit or introduce fake emails, mailbox fixtures with real/personal data, credentials, tokens, or secrets.
- Never implement simulated or stubbed network functionality pretending to talk to mail providers.

## Rust Quality and Error Handling

- Every crate in the workspace must compile with zero warnings.
- Do not use `.unwrap()` or `.expect()` outside of test code (`#[cfg(test)]` / integration tests).
- Use typed errors with `thiserror` in library crates. Use `anyhow` only in binary entry points.

## Pre-Commit Verification

All three checks must pass before every commit (when a Cargo workspace is present):

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Architecture Decisions

- Every architectural decision must be recorded as an Architecture Decision Record (ADR) under `docs/adr/`.

## Dependencies

- Before adding any crate dependency, verify its latest stable version and its license. `MIT` and `Apache-2.0` licenses are preferred.

## Git Workflow

- Always work on a dedicated branch.
- Never push to `main`.
- Never push any branch or commit unless explicitly requested by the user.

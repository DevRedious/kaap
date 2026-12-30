# Contributing to KAAP

## External contributions

External pull requests are not accepted for now, in order to preserve the ability to offer dual licensing (GPL-3.0-only and commercial licensing). Bug reports and feature feedback via GitHub Issues are welcome. Any unsolicited pull request will be closed without review.

KAAP is built as a Rust Cargo workspace following hexagonal architecture. Read [README.md](README.md), [AGENTS.md](AGENTS.md), and the documents under `docs/` for project structure and engineering guidelines.

## Engineering Rules

- Write everything tied to this repository in English: code, comments, tests, file names, identifiers, Conventional Commit messages, documentation, ADRs, pull request titles and descriptions, and issues.
- Only three things stay in French: texts displayed to the user inside KAAP (the French UI labels such as `crates/kaap-ui/src/inbox/labels.rs`, the strings shown on screen, the notices built in `apps/kaap-desktop`), test data whose purpose is to check accents, and the maintainer's private reports.
- Never use em-dashes in any text.
- Respect hexagonal boundaries enforced by `cargo run -p xtask -- check-arch`:
  - `kaap-domain` must stay pure (no I/O, async runtime, database, keyring, or UI crates).
  - `kaap-render` must not depend on `kaap-ui`, `dioxus`, `dioxus-native`, or `blitz-shell`.
- Never commit real emails, mailbox fixtures with personal data, credentials, tokens, or simulated network functionality.
- Never use `.unwrap()` or `.expect()` outside tests. Use `thiserror` in library crates and `anyhow` only in binary entry points.
- Record every architectural decision as an ADR under `docs/adr/`.
- Verify the latest stable version and license (`MIT` or `Apache-2.0` preferred) before proposing any new crate dependency.

## System Dependencies (Linux)

Dioxus Native (Blitz / Winit / WGPU), `rusqlite` (`bundled-sqlcipher-vendored-openssl`), and `fontconfig` require native development libraries on Linux:

### Fedora / Nobara (`dnf`)

```bash
sudo dnf install -y \
  pkg-config perl make cmake \
  wayland-devel libxkbcommon-devel libxkbcommon-x11-devel \
  libX11-devel libXcursor-devel libXi-devel libXrandr-devel \
  mesa-libGL-devel mesa-libEGL-devel vulkan-loader-devel \
  dbus-devel fontconfig-devel
```

### Ubuntu / Debian (`apt`)

```bash
sudo apt-get update && sudo apt-get install -y \
  pkg-config perl make cmake \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev \
  libgl1-mesa-dev libegl1-mesa-dev libvulkan-dev \
  libdbus-1-dev libfontconfig1-dev
```

Install `cargo-deny` (`cargo install cargo-deny --locked`) and optionally `just` for running workspace checks locally.

## Local Checks

Before every commit or pull request, run (or via `just fmt lint test deny check-arch`):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cargo run -p xtask -- check-arch
```

## Git Workflow

- Always work on a dedicated branch; never commit or push directly to `main`.
- Wait for explicit maintainer approval before pushing branches if working as an automated contributor.

## Licensing

KAAP is licensed under `GPL-3.0-only` (see [LICENSE](LICENSE)). Commercial licensing is available from the author. Third-party software and embedded font notices are listed in [THIRD_PARTY.md](THIRD_PARTY.md).

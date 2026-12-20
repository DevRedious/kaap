set shell := ["bash", "-euo", "pipefail", "-c"]

fmt:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

deny:
    cargo deny check

check-arch:
    cargo run -p xtask -- check-arch

run:
    cargo run -p kaap-desktop

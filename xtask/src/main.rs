//! Workspace automation tasks and architectural boundary verification.
//!
//! Role:
//! Enforces hexagonal crate dependency boundaries via `cargo_metadata`
//! (`check-arch`): ensures `kaap-domain` has zero I/O, database, network,
//! async, secret, or UI dependencies; `kaap-core` and `kaap-provider` never
//! pull adapters (`kaap-provider-imap`, `kaap-store`, `kaap-secrets`, `kaap-ui`)
//! or network/TLS stacks; `kaap-render` has zero dependency on `kaap-ui` or
//! windowing runtimes; `kaap-ui` never pulls ports, storage, secrets or mail
//! protocols; and `kaap-provider-imap` never pulls storage, secrets, UI, or
//! OpenSSL.
//!
//! Allowed dependencies:
//! `anyhow` and `cargo_metadata`.
//!
//! Forbidden imports:
//! Must not import any runtime application crate from `crates/` or `apps/`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::process::Command;

use anyhow::{Context, Result, bail};
use cargo_metadata::{Metadata, MetadataCommand, PackageId};

const FORBIDDEN_FOR_DOMAIN: &[&str] = &[
    "tokio",
    "rusqlite",
    "libsqlite3-sys",
    "openssl-sys",
    "keyring",
    "keyring-core",
    "dioxus",
    "dioxus-native",
    "blitz-dom",
    "blitz-html",
    "blitz-paint",
    "blitz-shell",
    "blitz-net",
    "reqwest",
    "ammonia",
    "mail-parser",
    "async-imap",
    "imap-proto",
    "tokio-rustls",
    "rustls",
    "rustls-platform-verifier",
    "kaap-core",
    "kaap-store",
    "kaap-secrets",
    "kaap-render",
    "kaap-ui",
    "kaap-provider",
    "kaap-provider-imap",
];

const FORBIDDEN_FOR_CORE: &[&str] = &[
    "kaap-store",
    "kaap-secrets",
    "kaap-provider-imap",
    "kaap-render",
    "kaap-ui",
    "rusqlite",
    "keyring",
    "async-imap",
    "imap-proto",
    "tokio-rustls",
    "rustls",
    "rustls-platform-verifier",
    "reqwest",
    "dioxus",
    "dioxus-native",
    "blitz-shell",
];

const FORBIDDEN_FOR_PROVIDER: &[&str] = &[
    "kaap-core",
    "kaap-store",
    "kaap-secrets",
    "kaap-provider-imap",
    "kaap-render",
    "kaap-ui",
    "rusqlite",
    "keyring",
    "async-imap",
    "imap-proto",
    "tokio-rustls",
    "rustls",
    "rustls-platform-verifier",
    "reqwest",
    "dioxus",
    "dioxus-native",
    "blitz-shell",
];

const FORBIDDEN_FOR_RENDER: &[&str] = &[
    "kaap-ui",
    "kaap-provider-imap",
    "dioxus",
    "dioxus-native",
    "blitz-shell",
    "async-imap",
    "tokio-rustls",
    "rustls",
];

const FORBIDDEN_FOR_IMAP_ADAPTER: &[&str] = &[
    "kaap-store",
    "kaap-secrets",
    "kaap-ui",
    "rusqlite",
    "keyring",
    "openssl-sys",
    "dioxus",
    "dioxus-native",
    "blitz-shell",
];

/// `kaap-ui` draws view models and emits actions: no port, storage, keyring or
/// mail protocol may reach it. Its rendering stack (`dioxus-native`) brings its
/// own HTTP client, so generic network crates cannot be listed here; the
/// application document's network gate lives in `apps/kaap-desktop`.
const FORBIDDEN_FOR_UI: &[&str] = &[
    "kaap-core",
    "kaap-provider",
    "kaap-provider-imap",
    "kaap-store",
    "kaap-secrets",
    "rusqlite",
    "libsqlite3-sys",
    "keyring",
    "keyring-core",
    "async-imap",
    "imap-proto",
];

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let subcommand = args.next().unwrap_or_else(|| "check-arch".to_string());

    match subcommand.as_str() {
        "check-arch" => check_architecture(),
        "fmt" => run_cargo(&["fmt", "--all", "--", "--check"]),
        "lint" => run_cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        "test" => run_cargo(&["test", "--workspace"]),
        "deny" => run_cargo(&["deny", "check"]),
        "run" => run_cargo(&["run", "-p", "kaap-desktop"]),
        other => bail!(
            "unknown xtask subcommand '{other}' (expected: check-arch, fmt, lint, test, deny, run)"
        ),
    }
}

fn run_cargo(args: &[&str]) -> Result<()> {
    let status = Command::new("cargo")
        .args(args)
        .status()
        .with_context(|| format!("failed to run cargo {}", args.join(" ")))?;
    if !status.success() {
        bail!("cargo {} exited with {status}", args.join(" "));
    }
    Ok(())
}

fn check_architecture() -> Result<()> {
    let metadata = MetadataCommand::new()
        .exec()
        .context("failed to execute cargo metadata")?;
    verify_architecture_rules(&metadata)?;
    println!("Architecture boundary check passed.");
    Ok(())
}

fn verify_architecture_rules(metadata: &Metadata) -> Result<()> {
    let pkg_names: HashMap<&PackageId, &str> = metadata
        .packages
        .iter()
        .map(|pkg| (&pkg.id, pkg.name.as_str()))
        .collect();

    let resolve = metadata
        .resolve
        .as_ref()
        .context("cargo metadata did not return a dependency graph")?;

    let mut graph: HashMap<&PackageId, Vec<&PackageId>> = HashMap::new();
    for node in &resolve.nodes {
        let deps = node
            .deps
            .iter()
            .filter(|dep| {
                dep.dep_kinds
                    .iter()
                    .any(|kind| kind.kind != cargo_metadata::DependencyKind::Development)
            })
            .map(|dep| &dep.pkg)
            .collect();
        graph.insert(&node.id, deps);
    }

    assert_no_forbidden_transitive("kaap-domain", FORBIDDEN_FOR_DOMAIN, &pkg_names, &graph)?;
    assert_no_forbidden_transitive("kaap-core", FORBIDDEN_FOR_CORE, &pkg_names, &graph)?;
    assert_no_forbidden_transitive("kaap-provider", FORBIDDEN_FOR_PROVIDER, &pkg_names, &graph)?;
    assert_no_forbidden_transitive("kaap-render", FORBIDDEN_FOR_RENDER, &pkg_names, &graph)?;
    assert_no_forbidden_transitive("kaap-ui", FORBIDDEN_FOR_UI, &pkg_names, &graph)?;
    assert_no_forbidden_transitive(
        "kaap-provider-imap",
        FORBIDDEN_FOR_IMAP_ADAPTER,
        &pkg_names,
        &graph,
    )?;

    Ok(())
}

fn assert_no_forbidden_transitive(
    root_crate: &str,
    forbidden: &[&str],
    pkg_names: &HashMap<&PackageId, &str>,
    graph: &HashMap<&PackageId, Vec<&PackageId>>,
) -> Result<()> {
    let root_id = pkg_names
        .iter()
        .find_map(|(&id, &name)| (name == root_crate).then_some(id))
        .with_context(|| format!("workspace crate '{root_crate}' not found in metadata"))?;

    let forbidden_set: HashSet<&str> = forbidden.iter().copied().collect();
    let mut visited: HashSet<&PackageId> = HashSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(root_id);

    while let Some(current) = queue.pop_front() {
        if !visited.insert(current) {
            continue;
        }
        if let Some(deps) = graph.get(current) {
            for &dep in deps {
                if let Some(&dep_name) = pkg_names.get(dep)
                    && forbidden_set.contains(dep_name)
                {
                    bail!("architecture violation: '{root_crate}' must not depend on '{dep_name}'");
                }
                queue.push_back(dep);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_architecture_boundaries_hold() -> Result<()> {
        check_architecture()
    }
}

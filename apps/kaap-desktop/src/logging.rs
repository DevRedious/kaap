//! What the desktop application writes to its log.
//!
//! Role:
//! Builds the filter of the log from `RUST_LOG`, with a default that keeps
//! the warnings of KAAP readable.
//!
//! Allowed dependencies:
//! `tracing-subscriber`.
//!
//! Forbidden imports:
//! Nothing from the application: this module only names log targets.

use tracing_subscriber::EnvFilter;

/// Filter used when `RUST_LOG` is not set, or cannot be read.
///
/// Everything at `info` and above, as before, except `html5ever`. Its tree
/// builder writes the warning "foster parenting not implemented" each time a
/// mail puts text or a block in a table outside a cell, which real mail does
/// by the hundred. The parser does move that content before the table, as a
/// browser does, and `kaap-render` checks the result: the warning carries no
/// information, and buries the warnings of KAAP. Its errors are kept.
pub const DEFAULT_FILTER: &str = "info,html5ever=error";

/// The log filter for a given value of `RUST_LOG`.
///
/// Any value replaces the default as a whole: `RUST_LOG=html5ever=warn`
/// brings the warnings of the parser back, `RUST_LOG=trace` shows everything.
#[must_use]
pub fn filter(rust_log: Option<&str>) -> EnvFilter {
    rust_log
        .map(str::trim)
        .filter(|directives| !directives.is_empty())
        .and_then(|directives| EnvFilter::try_new(directives).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT_FILTER))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing::{Event, Subscriber};
    use tracing_subscriber::layer::{Context, SubscriberExt};
    use tracing_subscriber::{Layer, registry};

    use super::*;

    /// Records the events the filter lets through, as `LEVEL target`.
    #[derive(Clone, Default)]
    struct Seen(Arc<Mutex<Vec<String>>>);

    impl<S: Subscriber> Layer<S> for Seen {
        fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
            let metadata = event.metadata();
            if let Ok(mut seen) = self.0.lock() {
                seen.push(format!("{} {}", metadata.level(), metadata.target()));
            }
        }
    }

    /// Writes what a session writes, and returns what got through.
    fn logged(rust_log: Option<&str>) -> Vec<String> {
        let seen = Seen::default();
        let subscriber = registry().with(filter(rust_log)).with(seen.clone());
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: "html5ever::tree_builder", "foster parenting not implemented");
            tracing::error!(target: "html5ever::tree_builder", "a real parser error");
            tracing::warn!(target: "kaap_desktop::backend", "a warning of KAAP");
            tracing::info!(target: "kaap_desktop", "starting");
            tracing::debug!(target: "kaap_core", "details");
        });
        seen.0.lock().map_or_default(|seen| seen.clone())
    }

    #[test]
    fn the_default_keeps_the_errors_of_the_parser_and_every_warning_of_kaap() {
        let expected = [
            "ERROR html5ever::tree_builder",
            "WARN kaap_desktop::backend",
            "INFO kaap_desktop",
        ];
        assert_eq!(logged(None), expected);
        // An empty or unreadable `RUST_LOG` falls back to the default.
        assert_eq!(logged(Some("  ")), expected);
        assert_eq!(logged(Some("kaap=not-a-level")), expected);
    }

    #[test]
    fn rust_log_brings_everything_back() {
        assert_eq!(logged(Some("trace")).len(), 5);
        assert_eq!(
            logged(Some("warn,html5ever=warn")),
            [
                "WARN html5ever::tree_builder",
                "ERROR html5ever::tree_builder",
                "WARN kaap_desktop::backend",
            ]
        );
        assert!(logged(Some("info")).contains(&"WARN html5ever::tree_builder".to_string()));
    }
}

//! Network and navigation gates of the application document.
//!
//! The interface itself needs no remote resource. Everything a document asks
//! for therefore comes from a displayed mail, and is refused unless the reader
//! asked to show remote content for that mail. A clicked link is never opened
//! directly: its real address is handed to the interface, which shows it first.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use blitz_dom::net::Resource;
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::{BoxedHandler, Method, NetProvider, Request, SharedCallback};
use kaap_render::LocalOnlyNetProvider;
use tokio::sync::mpsc::UnboundedSender;

/// Switch deciding whether the open mail may load remote resources.
#[derive(Debug, Default)]
pub struct RemoteGate {
    open: AtomicBool,
    refused: AtomicUsize,
    passed: AtomicUsize,
}

impl RemoteGate {
    /// Allows or forbids remote requests from now on.
    pub fn set_open(&self, open: bool) {
        self.open.store(open, Ordering::SeqCst);
    }

    /// Whether remote requests are currently allowed.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    /// Number of remote requests refused so far.
    #[must_use]
    pub fn refused(&self) -> usize {
        self.refused.load(Ordering::Relaxed)
    }

    /// Number of remote requests let through so far.
    #[must_use]
    pub fn passed(&self) -> usize {
        self.passed.load(Ordering::Relaxed)
    }
}

/// [`NetProvider`] of the application document.
///
/// `data:` addresses are decoded locally. Anything else reaches `remote` only
/// while the gate is open and the address is `http` or `https`.
pub struct GatedNetProvider {
    gate: Arc<RemoteGate>,
    local: LocalOnlyNetProvider,
    remote: Arc<dyn NetProvider<Resource>>,
}

impl GatedNetProvider {
    /// Builds the provider from the gate, the shell callback and the real fetcher.
    #[must_use]
    pub fn new(
        gate: Arc<RemoteGate>,
        callback: SharedCallback<Resource>,
        remote: Arc<dyn NetProvider<Resource>>,
    ) -> Self {
        Self {
            gate,
            local: LocalOnlyNetProvider::new(Some(callback)),
            remote,
        }
    }
}

impl NetProvider<Resource> for GatedNetProvider {
    fn fetch(&self, doc_id: usize, request: Request, handler: BoxedHandler<Resource>) {
        let scheme = request.url.scheme();
        if scheme == "data" {
            self.local.fetch(doc_id, request, handler);
        } else if self.gate.is_open() && matches!(scheme, "http" | "https") {
            self.gate.passed.fetch_add(1, Ordering::Relaxed);
            self.remote.fetch(doc_id, request, handler);
        } else {
            self.gate.refused.fetch_add(1, Ordering::Relaxed);
            // Answers with the refusal of `LocalOnlyNetProvider`, without any I/O.
            self.local.fetch(doc_id, request, handler);
        }
    }
}

/// [`NavigationProvider`] that reports clicked links instead of opening them.
pub struct LinkInterceptor {
    links: UnboundedSender<String>,
}

impl LinkInterceptor {
    /// Builds the interceptor; clicked addresses are sent to `links`.
    #[must_use]
    pub const fn new(links: UnboundedSender<String>) -> Self {
        Self { links }
    }
}

impl NavigationProvider for LinkInterceptor {
    fn navigate_to(&self, options: NavigationOptions) {
        if options.method == Method::GET && is_openable(options.url.scheme()) {
            // A closed receiver means the window is going away: nothing to do.
            let _ = self.links.send(options.url.to_string());
        }
    }
}

/// Whether an address may be offered to the system browser.
#[must_use]
pub fn is_openable(scheme: &str) -> bool {
    matches!(scheme, "http" | "https" | "mailto")
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use blitz_traits::net::{Bytes, NetHandler, Url};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[derive(Default)]
    struct Recorder {
        urls: Mutex<Vec<String>>,
    }

    impl NetProvider<Resource> for Recorder {
        fn fetch(&self, _doc_id: usize, request: Request, _handler: BoxedHandler<Resource>) {
            if let Ok(mut urls) = self.urls.lock() {
                urls.push(request.url.to_string());
            }
        }
    }

    struct Ignore;

    impl NetHandler<Resource> for Ignore {
        fn bytes(
            self: Box<Self>,
            _doc_id: usize,
            _bytes: Bytes,
            _callback: SharedCallback<Resource>,
        ) {
        }
    }

    struct Silent;

    impl blitz_traits::net::NetCallback<Resource> for Silent {
        fn call(&self, _doc_id: usize, _result: Result<Resource, Option<String>>) {}
    }

    fn ask(provider: &GatedNetProvider, url: &str) -> TestResult {
        provider.fetch(0, Request::get(Url::parse(url)?), Box::new(Ignore));
        Ok(())
    }

    #[test]
    fn nothing_remote_passes_while_the_gate_is_closed() -> TestResult {
        let gate = Arc::new(RemoteGate::default());
        let recorder = Arc::new(Recorder::default());
        let provider = GatedNetProvider::new(Arc::clone(&gate), Arc::new(Silent), recorder.clone());

        for url in [
            "https://tracker.example.org/open.gif",
            "http://tracker.example.org/open.gif",
            "file:///etc/hostname",
            "ftp://tracker.example.org/x",
            "data:image/gif;base64,R0lGODlhAQABAAAAACw=",
        ] {
            ask(&provider, url)?;
        }
        assert_eq!(recorder.urls.lock().map_err(|e| e.to_string())?.len(), 0);
        assert_eq!(gate.refused(), 4);
        assert_eq!(gate.passed(), 0);
        Ok(())
    }

    #[test]
    fn an_open_gate_lets_only_web_addresses_through() -> TestResult {
        let gate = Arc::new(RemoteGate::default());
        let recorder = Arc::new(Recorder::default());
        let provider = GatedNetProvider::new(Arc::clone(&gate), Arc::new(Silent), recorder.clone());

        gate.set_open(true);
        ask(&provider, "https://images.example.org/logo.png")?;
        ask(&provider, "file:///etc/hostname")?;
        ask(&provider, "data:image/gif;base64,R0lGODlhAQABAAAAACw=")?;
        assert_eq!(
            *recorder.urls.lock().map_err(|e| e.to_string())?,
            vec!["https://images.example.org/logo.png".to_string()]
        );
        assert_eq!((gate.passed(), gate.refused()), (1, 1));

        gate.set_open(false);
        ask(&provider, "https://images.example.org/logo.png")?;
        assert_eq!(recorder.urls.lock().map_err(|e| e.to_string())?.len(), 1);
        assert_eq!(gate.refused(), 2);
        Ok(())
    }

    #[test]
    fn clicked_links_are_reported_not_opened() -> TestResult {
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let interceptor = LinkInterceptor::new(sender);
        for url in [
            "https://example.org/real-target?x=1",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "mailto:someone@example.org",
        ] {
            interceptor.navigate_to(NavigationOptions::new(Url::parse(url)?, String::new(), 0));
        }
        assert_eq!(
            receiver.try_recv()?,
            "https://example.org/real-target?x=1".to_string()
        );
        assert_eq!(
            receiver.try_recv()?,
            "mailto:someone@example.org".to_string()
        );
        assert!(receiver.try_recv().is_err());
        Ok(())
    }
}

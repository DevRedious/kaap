//! Network and navigation gates of the application document.
//!
//! The interface itself needs no remote resource. Everything a document asks
//! for therefore comes from a displayed mail, and is refused unless the reader
//! asked to show remote content for that mail. Even then, a mail may only reach
//! public addresses: never this machine nor the local network, whether directly,
//! through a redirect or through a name that resolves there. A clicked link is
//! never opened directly: its real address is handed to the interface, which
//! shows it first.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use blitz_dom::net::Resource;
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::{BoxedHandler, Bytes, Method, NetProvider, Request, SharedCallback, Url};
use kaap_render::LocalOnlyNetProvider;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedSender;

/// Redirects followed for one resource before giving up.
const MAX_REDIRECTS: usize = 5;
/// Largest resource accepted from a mail, in bytes.
const MAX_RESOURCE_BYTES: usize = 16 * 1024 * 1024;
/// Time allowed to fetch one resource.
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);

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
/// while the gate is open, the address is `http` or `https` and it designates
/// a public host (see [`is_public_target`]).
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
        } else if self.gate.is_open() && is_public_target(&request.url) {
            self.gate.passed.fetch_add(1, Ordering::Relaxed);
            self.remote.fetch(doc_id, request, handler);
        } else {
            self.gate.refused.fetch_add(1, Ordering::Relaxed);
            // Answers with the refusal of `LocalOnlyNetProvider`, without any I/O.
            self.local.fetch(doc_id, request, handler);
        }
    }
}

/// Whether a mail may fetch `url` once the reader asked for remote content.
///
/// Only `http` and `https` addresses of public hosts qualify. Refused: names of
/// this machine or of the local network (`localhost`, `*.localhost`,
/// `*.local`) and literal addresses that are not public, in IPv4 and IPv6.
/// A name that merely resolves to such an address is caught later, by
/// [`PublicResolver`].
#[must_use]
pub fn is_public_target(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let literal = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(address) = literal.parse::<IpAddr>() {
        return is_public_ip(address);
    }
    // The last label decides: `localhost`, `app.localhost`, `printer.local`.
    let last_label = host.rsplit('.').next().unwrap_or_default();
    !matches!(last_label, "" | "localhost" | "local")
}

/// Whether `address` belongs to the public Internet.
///
/// Refused: unspecified, loopback, private, link-local, shared (carrier NAT),
/// multicast, broadcast and reserved ranges, and any IPv6 form that embeds such
/// an IPv4 address (mapped, compatible, 6to4, NAT64).
#[must_use]
pub fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

fn is_public_ipv4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(a == 0
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_multicast()
        || address.is_broadcast()
        // 100.64.0.0/10, shared address space (carrier NAT, mesh VPNs).
        || (a == 100 && (64..128).contains(&b))
        // 192.0.0.0/24, protocol assignments.
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15, benchmarking between private networks.
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4, reserved.
        || a >= 240)
}

fn is_public_ipv6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    // Mapped (`::ffff:a.b.c.d`) and compatible (`::a.b.c.d`) forms. This also
    // covers `::` and `::1`, which read as 0.0.0.0 and 0.0.0.1.
    if let Some(v4) = address.to_ipv4() {
        return is_public_ipv4(v4);
    }
    let embedded = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    };
    // 6to4 (`2002:a.b.c.d::/48`) and NAT64 (`64:ff9b::a.b.c.d`).
    if segments[0] == 0x2002 {
        return is_public_ipv4(embedded(segments[1], segments[2]));
    }
    if segments[0] == 0x0064 && segments[1] == 0xff9b {
        return is_public_ipv4(embedded(segments[6], segments[7]));
    }
    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        // fc00::/7, unique local addresses.
        || (segments[0] & 0xfe00) == 0xfc00
        // fe80::/10 link-local and fec0::/10 site-local (deprecated).
        || (segments[0] & 0xff80) == 0xfe80
        || (segments[0] & 0xffc0) == 0xfec0)
}

/// Whether a redirect to `target`, after `hops` earlier ones, may be followed.
#[must_use]
pub fn may_follow_redirect(target: &Url, hops: usize) -> bool {
    hops < MAX_REDIRECTS && is_public_target(target)
}

/// Name resolver that answers only with public addresses.
///
/// A name the reader sees as an ordinary site can resolve to the local network
/// or to this machine. Such a name is refused whole, even if some of its
/// addresses are public. The addresses returned here are the ones the
/// connection uses, so a second lookup cannot give another answer.
#[derive(Debug, Default, Clone, Copy)]
pub struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if found.is_empty() || !found.iter().all(|address| is_public_ip(address.ip())) {
                return Err("the name does not resolve to public addresses only".into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// Fetcher of the remote resources of a mail, reached through the gate only.
///
/// It replaces the fetcher of `blitz-net`, which follows any redirect and
/// connects wherever a name resolves, and cannot be configured. This one
/// checks every redirect, resolves names through [`PublicResolver`], sends
/// neither cookie nor referrer, and bounds the time and size of an answer.
pub struct GuardedFetcher {
    runtime: Handle,
    client: reqwest::Client,
    callback: SharedCallback<Resource>,
}

impl GuardedFetcher {
    /// Builds the fetcher. Requests run on `runtime`.
    ///
    /// # Errors
    /// Returns an error if the HTTP client cannot be initialized.
    pub fn new(runtime: Handle, callback: SharedCallback<Resource>) -> reqwest::Result<Self> {
        let client = reqwest::Client::builder()
            .redirect(redirect::Policy::custom(|attempt| {
                if may_follow_redirect(attempt.url(), attempt.previous().len().saturating_sub(1)) {
                    attempt.follow()
                } else {
                    attempt.error("redirect refused: private address or too many redirects")
                }
            }))
            .dns_resolver(Arc::new(PublicResolver))
            .referer(false)
            .user_agent("Mozilla/5.0")
            .timeout(FETCH_TIMEOUT)
            .build()?;
        Ok(Self {
            runtime,
            client,
            callback,
        })
    }
}

impl NetProvider<Resource> for GuardedFetcher {
    fn fetch(&self, doc_id: usize, request: Request, handler: BoxedHandler<Resource>) {
        let callback = Arc::clone(&self.callback);
        if request.method != Method::GET || !is_public_target(&request.url) {
            callback.call(doc_id, Err(Some("address refused".to_string())));
            return;
        }
        let client = self.client.clone();
        self.runtime.spawn(async move {
            match download(&client, request.url).await {
                Ok(bytes) => handler.bytes(doc_id, bytes, callback),
                Err(error) => {
                    tracing::debug!(%error, "remote resource not loaded");
                    callback.call(doc_id, Err(Some(error.to_string())));
                }
            }
        });
    }
}

async fn download(client: &reqwest::Client, url: Url) -> anyhow::Result<Bytes> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            body.len() + chunk.len() <= MAX_RESOURCE_BYTES,
            "resource larger than {MAX_RESOURCE_BYTES} bytes"
        );
        body.extend_from_slice(&chunk);
    }
    Ok(Bytes::from(body))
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
    fn an_open_gate_still_refuses_this_machine_and_the_local_network() -> TestResult {
        let gate = Arc::new(RemoteGate::default());
        let recorder = Arc::new(Recorder::default());
        let provider = GatedNetProvider::new(Arc::clone(&gate), Arc::new(Silent), recorder.clone());
        gate.set_open(true);

        let refused = [
            "http://localhost/admin",
            "http://LOCALHOST:8080/",
            "http://localhost./",
            "http://app.localhost/",
            "http://printer.local/status",
            "http://127.0.0.1/",
            "http://127.8.9.10:3000/",
            // The same loopback address written as one number, then in hexadecimal.
            "http://2130706433/",
            "http://0x7f.0.0.1/",
            "http://0.0.0.0/",
            "http://10.0.0.5/",
            "http://172.16.0.1/",
            "http://172.31.255.254/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://224.0.0.1/",
            "http://255.255.255.255/",
            "http://[::1]/",
            "http://[::]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[fd12:3456:789a::1]/",
            "http://[ff02::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:192.168.1.1]/",
            "http://[::192.168.1.1]/",
            "http://[2002:c0a8:0101::1]/",
            "http://[64:ff9b::a00:1]/",
        ];
        for url in refused {
            ask(&provider, url)?;
            assert!(
                !is_public_target(&Url::parse(url)?),
                "{url} must be refused"
            );
        }
        assert_eq!(recorder.urls.lock().map_err(|e| e.to_string())?.len(), 0);
        assert_eq!((gate.passed(), gate.refused()), (0, refused.len()));

        let allowed = [
            "https://images.example.org/logo.png",
            "http://93.184.216.34/a.png",
            "http://172.32.0.1/",
            "http://100.128.0.1/",
            "http://[2606:2800:220:1:248:1893:25c8:1946]/",
            "http://[::ffff:93.184.216.34]/",
        ];
        for url in allowed {
            ask(&provider, url)?;
        }
        assert_eq!(
            recorder.urls.lock().map_err(|e| e.to_string())?.len(),
            allowed.len()
        );
        Ok(())
    }

    #[test]
    fn redirects_are_checked_like_first_requests() -> TestResult {
        assert!(may_follow_redirect(
            &Url::parse("https://cdn.example.org/a.png")?,
            0
        ));
        for target in [
            "http://192.168.1.1/",
            "http://localhost:631/",
            "http://[::1]/",
            "file:///etc/hostname",
            "ftp://example.org/a",
        ] {
            assert!(
                !may_follow_redirect(&Url::parse(target)?, 0),
                "{target} must not be followed"
            );
        }
        let public = Url::parse("https://cdn.example.org/a.png")?;
        assert!(may_follow_redirect(&public, MAX_REDIRECTS - 1));
        assert!(!may_follow_redirect(&public, MAX_REDIRECTS));
        Ok(())
    }

    #[tokio::test]
    async fn a_name_resolving_to_this_machine_is_refused() -> TestResult {
        // `localhost` resolves to the loopback address without any network.
        let answer = PublicResolver.resolve("localhost".parse::<Name>()?).await;
        assert!(answer.is_err());
        Ok(())
    }

    #[derive(Default)]
    struct Outcomes {
        refused: AtomicUsize,
        loaded: AtomicUsize,
    }

    impl blitz_traits::net::NetCallback<Resource> for Outcomes {
        fn call(&self, _doc_id: usize, result: Result<Resource, Option<String>>) {
            let counter = if result.is_ok() {
                &self.loaded
            } else {
                &self.refused
            };
            counter.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn the_fetcher_never_connects_to_a_local_server() -> TestResult {
        // A server of this machine, as a mail could try to reach one.
        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        server.set_nonblocking(true)?;
        let port = server.local_addr()?.port();

        let outcomes = Arc::new(Outcomes::default());
        let fetcher = GuardedFetcher::new(Handle::current(), outcomes.clone())?;
        for host in ["127.0.0.1", "localhost", "[::1]", "[::ffff:127.0.0.1]"] {
            let url = Url::parse(&format!("http://{host}:{port}/secret"))?;
            fetcher.fetch(0, Request::get(url), Box::new(Ignore));
        }
        // Posting is not something a displayed mail may do either.
        let mut upload = Request::get(Url::parse("https://images.example.org/a.png")?);
        upload.method = Method::POST;
        fetcher.fetch(0, upload, Box::new(Ignore));

        assert_eq!(outcomes.refused.load(Ordering::SeqCst), 5);
        assert_eq!(outcomes.loaded.load(Ordering::SeqCst), 0);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            matches!(server.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
            "no connection may reach the local server"
        );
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

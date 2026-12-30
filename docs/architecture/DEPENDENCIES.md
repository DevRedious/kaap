# KAAP workspace dependencies

This document lists the exact combination of external dependencies adopted in `Cargo.toml`, their verified licenses, their role and the compatibility justification (in particular between `dioxus` / `dioxus-native` and the `blitz-*` crates).

## Dioxus Native and Blitz compatibility matrix

On `crates.io`, the stable `0.7.10` branch of `dioxus` (`native` feature) depends on `dioxus-native = "0.7.10"`, which requires the `0.2.x` series of Blitz and `cssparser = "0.35.0"`. The `0.8.0-alpha.*` and `0.3.0-beta.*` versions being pre-releases, the stable and aligned combination below is adopted in `Cargo.toml` and pinned in `Cargo.lock`:

| Crate | Version | License | Role | Reason for the choice |
|---|---|---|---|---|
| `dioxus` (`features = ["native"]`) | `0.7.10` | `MIT OR Apache-2.0` | Declarative UI framework (VirtualDOM) | Latest stable version compatible with `dioxus-native 0.7.10` |
| `dioxus-native` (`autofocus`) | `0.7.10` | `MIT OR Apache-2.0` | Native integration without WebView | Runs Dioxus directly on Blitz and Vello (ADR-0002) |
| `blitz-dom` | `0.2.4` | `MIT OR Apache-2.0` | DOM, Stylo style, Taffy layout, Parley text | Version required by `dioxus-native 0.7.10` |
| `blitz-html` | `0.2.0` | `MIT OR Apache-2.0` | HTML parser (`HtmlDocument::from_html`) | `0.2.x` series aligned with `blitz-dom 0.2.4` |
| `blitz-paint` | `0.2.1` | `MIT OR Apache-2.0` | Translation of the DOM to an `anyrender` scene | `0.2.x` series aligned with `blitz-dom 0.2.4` |
| `blitz-shell` | `0.2.3` | `MIT OR Apache-2.0` | Winit loop and AccessKit bridge | Version required by `dioxus-native 0.7.10` |
| `blitz-traits` | `0.2.0` | `MIT OR Apache-2.0` | Network traits (`NetProvider`) and viewport | Version required by `dioxus-native 0.7.10` and `blitz-dom 0.2.4` |
| `blitz-net` | `0.2.1` | `MIT OR Apache-2.0` | Optional HTTP client for remote resources | Aligned `0.2.x` series (not enabled by default in `kaap-render`) |
| `parley` | `0.6.0` | `Apache-2.0 OR MIT` | Typographic context (`FontContext`) | Version used by `blitz-dom 0.2.4` to register the embedded fonts |
| `cssparser` | `0.35.0` | `MPL-2.0` | CSS filtering of `<style>` tags | Exact version already present through `blitz-dom 0.2.4` / Stylo (zero duplication) |

## Other workspace dependencies

| Crate | Version | License | Role | Reason for the choice |
|---|---|---|---|---|
| `mail-parser` | `1.0.6` | `Apache-2.0 OR MIT` | RFC 5322 and MIME parsing (`text/html`, `cid:`) | Fast, lazy decoding, stable `1.x` |
| `ammonia` | `4.2.7` | `MIT OR Apache-2.0` | Sanitization of HTML and `style="..."` | Strict allow list based on `html5ever`, supports `filter_style_properties` |
| `html5ever` | `0.40.1` | `MIT OR Apache-2.0` | Measurement of what the HTML parser builds, before building it (`kaap-render`, ADR-0015) | Already locked by `ammonia`: same parser, no new crate |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | Encoding of `cid:` parts as `data:` URIs (`kaap-render`) and of the embedded fonts (`kaap-ui`) | Proven Rust standard |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | Decoding of `data:` URIs in `LocalOnlyNetProvider` | Already aligned with Servo/`blitz-traits` |
| `rusqlite` (`bundled-sqlcipher-vendored-openssl`) | `0.44.0` | `MIT` (SQLCipher BSD-style) | Local SQLite persistence, FTS5 and encryption | Full encryption including the FTS5 index (ADR-0004) |
| `keyring` | `4.2.0` | `MIT OR Apache-2.0` | Storage of secrets in the OS keyring | Cross-platform support for Secret Service, Keychain, Credential Manager (ADR-0006) |
| `tokio` | `1.55.0` | `MIT` | Asynchronous runtime and coordination | Standard of the Rust network/async ecosystem (ADR-0003) |
| `thiserror` | `2.0.24` | `MIT OR Apache-2.0` | Typed errors in the libraries | Permanent rule of `AGENTS.md` |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | Error handling in the binaries (`kaap-desktop`, `xtask`) | Permanent rule of `AGENTS.md` |
| `uuid` (`features = ["v7"]`) | `1.30.0` | `Apache-2.0 OR MIT` | Time-ordered `UUIDv7` identifiers | Natural chronological sort and primary key suited to SQLite |
| `tracing` | `0.1.45` | `MIT` | Structured instrumentation | Clean diagnostics with no leak of secrets |
| `tracing-subscriber` | `0.3.24` | `MIT` | Initialization of logs in the binaries | Standard for `tracing` |
| `cargo_metadata` | `0.23.1` | `MIT` | Inspection of the dependency graph in `xtask` | Automated check of the hexagonal boundaries (`check-arch`) |
| `directories` | `6.0.0` | `MIT OR Apache-2.0` | Resolution of the profile data folder per OS | Standard XDG/AppData/Application Support location for `kaap.db` |
| `rand` | `0.10.5` | `MIT OR Apache-2.0` | CSPRNG generation of the SQLCipher master key | Automatic local initialization without depending on OpenSSL |
| `secrecy` | `0.10.3` | `Apache-2.0 OR MIT` | In-memory protection of secrets and DB keys | Avoids unintentional copying and erases on release |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | Explicit memory zeroing | Safe erasure of secret buffers |
| `argon2` (`alloc`, `zeroize`) | `0.6.0` | `MIT OR Apache-2.0` | Argon2id derivation of the key that seals `recovery.key` (ADR-0013) | RustCrypto in pure Rust, without the default features (`password-hash`, `getrandom`) |
| `chacha20poly1305` (`zeroize`) | `0.11.0` | `Apache-2.0 OR MIT` | XChaCha20-Poly1305 authenticated encryption of the master key (ADR-0013) | RustCrypto in pure Rust, in-place encryption without allocation, 192-bit nonce |
| `async-imap` (`runtime-tokio`) | `0.12.0` | `MIT OR Apache-2.0` | Asynchronous IMAP client (ADR-0011) | Native Tokio integration without `async-std` |
| `imap-proto` | `0.17.0` | `MIT OR Apache-2.0` | `ENVELOPE`, `BODYSTRUCTURE`, `SPECIAL-USE` structures | Typed decoding of IMAP responses and pure unit tests |
| `tokio-rustls` (`ring`) | `0.26.6` | `MIT OR Apache-2.0` | Asynchronous TLS adapter for Tokio | `IMAPS` / `STARTTLS` encryption without OpenSSL |
| `rustls` (`ring`) | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | TLS 1.2/1.3 stack in Rust | `ring` primitives, zero CMake/`aws-lc-rs` dependency |
| `rustls-platform-verifier` | `0.7.1` | `MIT OR Apache-2.0` | Certificate verification through the OS store | Validation compliant with the system (Linux/macOS/Windows) |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | `ServerName` and PKI types of `rustls` | Standard `rustls 0.23` interface |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | Consumption of `async-imap` streams | `TryStreamExt` to collect `FETCH` / `LIST` |
| `chrono` | `0.4.46` | `MIT OR Apache-2.0` | `INTERNALDATE` / RFC 2822 timestamps | Required by `async-imap 0.12.0` and CLI date formatting |
| `chrono` (`clock`, in `kaap-desktop` only) | `0.4.46` | `MIT OR Apache-2.0` | Local time of displayed messages | Adds `iana-time-zone 0.1.65` (`MIT OR Apache-2.0`) to read the time zone of the system. Without it, times would be displayed in UTC |
| `blitz-shell` | `0.2.3` | `MIT OR Apache-2.0` | Event loop and window | Already locked by `dioxus-native`. Declared to launch the window with our own network and navigation providers (ADR-0015) |
| `reqwest` | `0.12.28` | `MIT OR Apache-2.0` | Download of the remote images of a mail | Already locked by `dioxus-native` through `blitz-net`. Declared to replace the client of `blitz-net`, which follows redirects and resolves names with no check (ADR-0015). The `0.13` series exists: `0.12` is kept so as not to embed two HTTP stacks. Only reached through the network lock, after "Afficher les images" (show images) |
| `webbrowser` | `1.2.8` | `MIT OR Apache-2.0` | Opening of a confirmed link in the system browser | Already locked by `dioxus-native`. Called only after confirmation of the real address |
| `clap` (`derive`) | `4.6.10` | `MIT OR Apache-2.0` | Parsing of the `kaap-cli` subcommands | Typed CLI interface for `account add`, `sync`, `list` |
| `rpassword` | `8.0.0` | `Apache-2.0` | Masked reading of the IMAP password | Avoids passwords in CLI arguments or environment variables |

## Development tools of `kaap-ui` and `kaap-desktop`

These crates are only used by the examples and the tests (gallery and screens rendered without a window, fluidity measurements). They were already in `Cargo.lock`, pulled by `dioxus-native`, and enter no shipped binary.

| Crate | Version | License | Role |
|---|---|---|---|
| `dioxus-native-dom` | `0.7.10` | `MIT OR Apache-2.0` | Blitz document driven by Dioxus, without a window |
| `blitz-paint` | `0.2.1` | `MIT OR Apache-2.0` | Painting of the document into a scene |
| `anyrender` and `anyrender_vello_cpu` | `0.6.2` and `0.8.1` | `MIT OR Apache-2.0` | Rendering of the scene to an image on CPU |
| `png` | `0.17.16` | `MIT OR Apache-2.0` | Writing of the captures |
| `keyboard-types` | `0.7.0` | `MIT OR Apache-2.0` | Keyboard events of the tests |

## Interface fonts and icons

The `Atkinson Hyperlegible Next` and `Atkinson Hyperlegible Mono` fonts (`assets/brand/fonts/`, **SIL OFL 1.1** license) are embedded in `kaap-ui`. The icons come from **Phosphor Icons** (**MIT** license): only the SVGs used are copied into `crates/kaap-ui/assets/icons/`, with their license.

## Embedded fonts

The `Arimo`, `Tinos` and `Cousine` fallback fonts are embedded in `assets/fonts/` under the **`Apache-2.0`** license (`*-LICENSE.txt` files included) and registered directly in `parley::FontContext` by `kaap-render`, without depending on `fontconfig`.

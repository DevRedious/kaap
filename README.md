<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/banners/kaap-readme-header-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/banners/kaap-readme-header-light.png">
    <img alt="KAAP, Keep All Accounts Private" src="assets/brand/banners/kaap-readme-header-dark.png" width="100%">
  </picture>
</p>

**A local-first, cross-platform email workspace built with Rust.**

KAAP is planned as a native desktop and mobile email client that brings multiple mail providers into one coherent workspace. It prioritizes local data ownership, provider independence, efficient synchronization, privacy, and carefully permissioned AI integration.

> **Project status:** Planning and repository scaffolding. No production mail functionality is implemented yet.

## Product direction

- **Local-first:** message data, indexes, workspace organization, and application state live on each device.
- **Provider-independent:** Gmail, Microsoft, IMAP/SMTP, and inbound transactional providers are integrated through separate adapters.
- **Cross-platform:** Linux, Windows, macOS, Android, and iOS, with a mobile-adapted interface and shared Rust application core.
- **Event-driven where supported:** provider notifications and incremental sync, with reliable recovery when notifications are unavailable.
- **AI-native, not AI-dependent:** a permissioned application service API can be exposed through MCP.
- **Privacy-first:** no advertising trackers, no remote mailbox mirror by default, and no model access to message content without explicit authorization.

## Initial architecture decisions

| Area | Direction |
|---|---|
| Core language | Rust |
| UI candidate | Slint; validate platform, accessibility, rendering, and licensing before commitment |
| Async runtime | Tokio |
| Local persistence | SQLite; encryption strategy to be validated |
| Search | SQLite FTS5 initially |
| Desktop | Linux, Windows, macOS |
| Mobile | Android and iOS, adapted UX |
| Gmail | Gmail API, OAuth 2.0, incremental History sync |
| Microsoft | Microsoft Graph and Delta Query |
| Generic mail | IMAP/IDLE and SMTP |
| AI integration | Local permissioned service layer and MCP |
| Backend | Optional notification relay; no permanent message-body storage |

See [Architecture](docs/architecture/ARCHITECTURE.md) and [Decision records](docs/adr/README.md).

## Repository layout

```text
apps/                 Desktop and mobile application entry points
crates/               Reusable Rust workspace crates
backend/              Optional notification relay
docs/                 Product, architecture, security and planning documents
.github/              CI and contribution templates
```

The initial scaffold intentionally contains no provider credentials, network implementation, or simulated mail features.

## Development status

The first milestone is architectural foundation and build validation. Provider integration begins only after the domain boundaries, persistence contracts, and security model are reviewed.

## License

KAAP is licensed under GPL-3.0-only. Commercial licensing is available from the author.

The embedded fallback fonts Arimo, Tinos, and Cousine in `assets/fonts/` are licensed under Apache-2.0. See [LICENSE](LICENSE) and [THIRD_PARTY.md](THIRD_PARTY.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

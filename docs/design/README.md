# Interface design

## Mockups

The [mockups](mockups/) folder contains the mockups exported from Figma at double density (2880 x 1800 for a reference window of 1440 x 900). They are authoritative for the layout. All the data they show is fictitious.

| Files | Screen |
|---|---|
| `onboarding-01-language-*` | Language choice |
| `onboarding-02-welcome-*` | Welcome |
| `onboarding-03-appearance-*` | Theme choice |
| `onboarding-04-account-*` | Account type choice |
| `onboarding-04b-imap-*` | IMAP account |
| `onboarding-04c-oauth-waiting-*` | OAuth waiting (not adopted as long as Google and Microsoft are not handled) |
| `onboarding-05-recovery-code-*` | Recovery code |
| `onboarding-06-first-sync-*` | First synchronization |
| `app-01-inbox-*` | Inbox |
| `app-02-inbox-collapsed-*` | Inbox, sidebar collapsed |
| `app-03-compose-*` | Compose (waiting for SMTP sending) |
| `app-04-sync-error-*` | Synchronization error |
| `app-05-settings-accounts-*` | Settings, connected accounts |

Each screen exists in dark (`-dark`) and in light (`-light`).

The colors of the application are not taken from the mockups: they come from the tokens of `crates/kaap-ui/src/theme.rs`, each text and background pair of which reaches a 7:1 contrast.

## Captures

The [captures](captures/) folder keeps the renders of the application to compare with the mockups. They are produced without a window, without a profile or a keyring:

```bash
cargo run -p kaap-ui --example gallery_snapshot -- <output-folder>
```

The inbox screens are captured the same way, from messages written for the tests (addresses in `example.org`):

```bash
cargo run -p kaap-ui --example inbox_snapshot -- <output-folder>
```

The reference captures are stored by batch: [captures/ui-foundations](captures/ui-foundations/) for the gallery, [captures/ui-inbox](captures/ui-inbox/) for the inbox.

The component gallery can also be launched in a window:

```bash
cargo run -p kaap-ui --example gallery -- dark
cargo run -p kaap-ui --example gallery -- light
cargo run -p kaap-ui --example gallery -- system
```

The Blitz limits that explain some deviations are described in [ADR-0014](../adr/0014-ui-components-theme-and-blitz-limits.md). The choices specific to the inbox (pagination, display of mails, links, missing actions) are in [ADR-0015](../adr/0015-inbox-screen-wiring-and-mail-isolation.md).

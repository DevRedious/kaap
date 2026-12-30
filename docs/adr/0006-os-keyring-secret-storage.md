# 0006: Secret storage in the OS keyring (`keyring` crate)

- **Status**: Accepted
- **Date**: 2026-12-20

## Context and problem

KAAP handles critical secrets: IMAP/SMTP passwords, OAuth 2.0 refresh tokens and access tokens, as well as the encryption key of the local SQLCipher database ([ADR-0004](0004-sqlite-fts5-local-storage.md)). Storing these secrets in clear in a configuration file or in the database would expose all the accounts.

## Decision

Delegate the keeping of secrets to the native keyring of the operating system behind the `SecretStore` port through the **`keyring`** ecosystem (`keyring-core` and native backends: Secret Service on Linux, Keychain on macOS and iOS, Credential Manager on Windows, Android Keystore on Android):

- **In v0.1 (Linux desktop)**: a service compatible with `org.freedesktop.secrets` (Secret Service, e.g. GNOME Keyring or KWallet) is mandatory. If it is absent or locked, KAAP refuses to save the secrets and displays an explicit error message guiding the user.
- **In v0.2**: addition of an optional local encrypted vault, to be enabled explicitly by the user for Linux environments lacking Secret Service, protected by a master password (`Argon2id` + `XChaCha20-Poly1305`). `XChaCha20-Poly1305` is chosen for its 192-bit nonce, which can be drawn at random at each encryption with no practical risk of collision.

## Alternatives considered

### Mandatory encrypted vault from v0.1 (rejected)
- **Pros**: works immediately on minimal Linux installations without Secret Service.
- **Cons**: requires typing a master password at every launch even on an already unlocked KDE/GNOME workstation and delays the v0.1 MVP.

### Direct storage in SQLite (rejected)
- **Pros**: backup in a single file.
- **Cons**: even with SQLCipher, the database key must stay isolated outside the database file itself.

### Configuration file or environment variables (rejected)
- **Pros**: simple for CLI scripts.
- **Cons**: unsuitable and vulnerable to accidental reading or to unencrypted backups.

## Consequences

- OAuth tokens, passwords and the SQLCipher key benefit from the isolation of the OS keyring on standard desktop workstations from v0.1.
- v0.2 unlocks use on Linux configurations without a Secret Service daemon without weakening the secure default behavior.

# 0012: Security model for accounts and access (client and future service)

- **Status**: Accepted
- **Date**: 2026-12-21

## Context and problem

A mailbox today centralizes the password reset links, bank alerts, login codes and critical notifications of most third-party services. When a mail account is compromised or simply unlocked without a safeguard, it becomes in practice a **"master key"** giving access to the user's whole digital identity.

This risk arises on two levels for KAAP:

1. **On the local client side, as of today**: KAAP keeps the credentials of a single IMAP/SMTP account in v0.1, then of several accounts from v0.2 onwards (multi-account and Gmail OAuth 2.0 in v0.2, Microsoft Graph in v0.3, in accordance with [SCOPE.md](../product/SCOPE.md)), as well as an encrypted SQLCipher database on the device ([ADR-0004](0004-sqlite-fts5-local-storage.md), [ADR-0006](0006-os-keyring-secret-storage.md), [ADR-0011](0011-imap-adapter-and-dev-cli.md)). A forgotten local session, a secret badly erased from memory, a naive recovery mode or the lack of visibility on accesses would weaken all the attached accounts.
2. **On the future KAAP service side**: any optional server component (such as the notification relay [ADR-0007](0007-optional-notification-relay.md) or a future authenticated KAAP service) must never reproduce the classic weaknesses of consumer webmails (single password, backup SMS, circular recovery by email or opaque sessions).

KAAP must never become a vulnerable "master key" like a classic Gmail mailbox.

## Decision

KAAP adopts an explicit security model structured in two parts: the rules of the **KAAP client**, each of which carries its implementation status, and the non-negotiable principles imposed on any **future KAAP service**.

### A. KAAP client

Each rule states its status: **in place** (present in the code) or **to be implemented**.

1. **No secret in clear and memory protection** (status: in place):
   - Passwords, OAuth tokens and the SQLCipher master key are stored exclusively in the operating system keyring (`kaap-secrets` through `keyring`, [ADR-0006](0006-os-keyring-secret-storage.md)), never in the SQLite database nor in configuration files.
   - In memory, the database keys and the values coming from `SecretStore` are wrapped in non-clonable types (`SecretString` from `secrecy` / `zeroize`) whose `Debug` display is masked and whose buffers are erased on release (justification in [THIRD_PARTY.md](../../THIRD_PARTY.md), introduction in [PR #6](https://github.com/DevRedious/kaap/pull/6)).
2. **No online recovery of the local database**:
   - Refusal to regenerate (status: in place): the SQLCipher master key lives in the OS keyring. If the database file already exists while the key is absent from the keyring, KAAP refuses to overwrite or regenerate the key and returns `StoreError::MasterKeyMissing`.
   - Offline recovery code (status: in place in `kaap-store` and `kaap-cli`, `kaap-ui` screen to be implemented): when a new profile is initialized, KAAP generates a recovery code from the cryptographic random generator of the system, with at least 128 bits of entropy (never a short numeric code), displays it only once and never stores it in clear. The master key is encrypted in a `recovery.key` file placed next to the database. The encryption key is derived from the code by `Argon2id` and the encryption is `XChaCha20-Poly1305`, as for the local vault of [ADR-0006](0006-os-keyring-secret-storage.md). No KAAP server and no online procedure holds a copy of this key. The format of the code (160 bits in Crockford Base32), that of the file and the derivation parameters are fixed by [ADR-0013](0013-offline-recovery-key-file.md).
3. **Optional application lock** (status: to be implemented):
   - The user can enable a local lock at opening or after inactivity, unlocked by **passkey** or **system biometrics** (Windows Hello, Touch ID / Keychain, PAM/fprintd/Secret Service or polkit on Linux, native biometrics on Android/iOS).
   - This lock is an **interface barrier, not a cryptographic protection**: the master key stays in the keyring, and a process running in the user's session can read it. It protects against a glance or opportunistic access to the workstation, not against local malware.
4. **"Connected accounts" screen** (status: to be implemented):
   - Lists all the configured accounts (provider, address, server, authentication state) and the date of the last synchronization.
   - Offers a **one-click revocation** that disconnects the account, revokes the token on the provider side when the protocol allows it, and locally deletes the account, its configuration and all its secrets in the OS keyring.
5. **Local synchronization log** (status: to be implemented):
   - Locally records each synchronization attempt: timestamp, account concerned, server or endpoint contacted, and result (success, network failure, authentication failure).
   - This log contains **no message content** (no subject, no sender, no body) and stays viewable by the user to audit the real activity of the client.
6. **Never SMS, and OAuth 2.0 transition** (status: to be implemented):
   - KAAP never uses and never accepts SMS as an authentication or validation factor.
   - Gmail (v0.2) and Microsoft (v0.3) accounts will switch to **OAuth 2.0 with PKCE** and minimal scopes. App passwords in IMAP stay tolerated only as a development solution in v0.1.
7. **Local detection of sensitive mails** (status: to be implemented):
   - Messages with critical stakes for the security of third-party accounts (password reset request, new login alert, change of address or of recovery means, change of MFA factors) are identified and visually highlighted in the interface.
   - `kaap-domain` only carries the type of the marker. The detection rules live in `kaap-core`.
   - This analysis is **100% local** on the headers and text already downloaded to the device (deterministic rules or a future optional local classifier, never telemetry nor sending to an external server).

### B. Future KAAP service (non-negotiable principles)

If a hosted KAAP service is deployed later (notification relay without mail bodies, encrypted metadata synchronization or account service), the following rules apply without exception:

1. **Strong authentication by default**:
   - **Passkeys** and **FIDO2 / WebAuthn hardware security keys** by default.
   - The **password only exists as a fallback** and always requires a second factor (**TOTP** or FIDO2 key). A password alone never opens a session.
   - **SMS strictly forbidden**.
2. **Recovery with no circular channel and no SMS**:
   - Recovery exclusively through **single-use backup codes** (stored hashed on the server side) or a previously registered **backup FIDO2 physical key**.
   - **No recovery by email or by SMS**.
3. **Control of active sessions**:
   - Screen or API listing the active devices and sessions (device name, creation date, last activity, approximate IP address or country according to a minimal retention policy).
   - Immediate **remote revocation** by the user (individual session or global revocation).
   - **Systematic alert** at each new login on an unrecognized device, sent by notification to the already recognized devices, never by email or by SMS.
4. **Least-privilege third-party applications**:
   - Access tokens with an **explicit and minimal scope** (granular scopes) and a **limited lifetime** (bounded expiration, rotation of refresh tokens).
   - Visible list of the authorized applications and tokens with immediate revocation by the user.
5. **Check of compromised passwords**:
   - The fallback password (rule B.1) is checked, at its creation and at each change, against the known leak databases through the **Have I Been Pwned (HIBP)** API according to the **k-anonymity** protocol (5-character SHA-1 prefix only, never the password nor its full hash on the network).

## Alternatives considered

### Classic recovery by secondary email or SMS (rejected)
- **Pros**: familiar journey for mainstream users and reduced support rate in case of a forgotten password.
- **Cons**: recreates precisely the "master key" vulnerability (SIM swap, compromise of the backup address that brings down the whole account).

### Password alone on the service side with a server backup of the local key (rejected)
- **Pros**: makes it possible to restore the SQLCipher history from any new device effortlessly.
- **Cons**: turns the KAAP server into a single point of compromise holding or able to reset access to the local archives, contrary to the local-first principle and to the threat model.

### Mandatory biometric application lock at opening (rejected)
- **Pros**: reinforced protection against a workstation left unlocked and unattended.
- **Cons**: penalizing friction on a single-user workstation already protected by disk encryption and a locked OS session; the mechanism therefore stays optional and can be enabled by the user in the client.

## Consequences

- **Foundation already in place on the client side**: the current model (`kaap-secrets` + `secrecy`/`zeroize` + `StoreError::MasterKeyMissing` in `kaap-store`) covers rule A.1 and the refusal to regenerate of rule A.2. The offline recovery code of rule A.2 is in place in `kaap-store` and `kaap-cli` ([ADR-0013](0013-offline-recovery-key-file.md)), its screen in `kaap-ui` remains to be done. The other rules of part A remain to be implemented.
- **User responsibility for the offline recovery code**: if the user loses both their OS keyring and their recovery code, the local data encrypted by SQLCipher is permanently unrecoverable (a property accepted to avoid any online backdoor). Conversely, whoever holds the code and the `recovery.key` file can decrypt the database: the code must be kept off the device.
- **Architecture constraints for any future service**: the future KAAP backend (`backend/relay` or account service) will have to integrate WebAuthn/FIDO2, explicit session management and the HIBP check by k-anonymity before any public opening.
- **Threat model completed**: [THREAT_MODEL.md](../security/THREAT_MODEL.md) describes the scenarios of a forgotten or shared local session, of sensitive mails displayed or indexed and of offline recovery (threats 6 to 8).
- **Work tracking in the GitHub issues**:
  - KAAP client: offline recovery code ([#16](https://github.com/DevRedious/kaap/issues/16)), optional lock ([#17](https://github.com/DevRedious/kaap/issues/17)), "Connected accounts" screen ([#18](https://github.com/DevRedious/kaap/issues/18)), local synchronization log ([#19](https://github.com/DevRedious/kaap/issues/19)), OAuth 2.0 PKCE adapters ([#20](https://github.com/DevRedious/kaap/issues/20)), local detection of sensitive mails ([#21](https://github.com/DevRedious/kaap/issues/21)).
  - Future KAAP service: WebAuthn / FIDO2 and TOTP authentication ([#22](https://github.com/DevRedious/kaap/issues/22)), recovery without email or SMS ([#23](https://github.com/DevRedious/kaap/issues/23)), session registry and revocation ([#24](https://github.com/DevRedious/kaap/issues/24)), limited-scope tokens for third-party applications ([#25](https://github.com/DevRedious/kaap/issues/25)), HIBP verification of the fallback password ([#26](https://github.com/DevRedious/kaap/issues/26)).

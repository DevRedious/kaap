# Threat model

This document lists the critical assets handled by KAAP, the main threat scenarios and the countermeasures adopted from the design stage.

## Assets to protect

| Asset | Sensitivity | Target location |
|---|---|---|
| IMAP/SMTP passwords and OAuth 2.0 tokens (access and refresh) | Critical | OS keyring (`keyring`) or optional encrypted vault in v0.2 |
| Local database of messages, drafts and FTS5 index | High | Local disk encrypted by SQLCipher ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)) |
| Downloaded or cached attachments | High | Isolated local application storage |
| Random SQLCipher unlock key | Critical | OS keyring ([ADR-0006](../adr/0006-os-keyring-secret-storage.md)) |
| Integrity of outgoing actions (send, delete, move) | High | `pending_actions` queue and application layer |
| Network privacy (IP, mail opening times) | Medium to high | Outgoing network traffic controlled by `LocalOnlyNetProvider` |

## Identified threats and measures

### 1. Theft of tokens, passwords and local database key

**Scenario**: exfiltration of an OAuth refresh token, of a password or of the SQLCipher key through the reading of the local database, of a configuration file, of the application logs or of a diagnostic screenshot.

**Measures**:
- Exclusive storage of the secrets and of the SQLCipher key in the native keyring of the operating system through `kaap-secrets-keyring` (see [ADR-0006](../adr/0006-os-keyring-secret-storage.md)), with Secret Service mandatory on Linux in v0.1 and an optional `Argon2id` + `XChaCha20-Poly1305` local vault in v0.2.
- Formal prohibition on writing tokens, passwords or `Authorization` headers in SQLite, in cleartext configuration files or in the logs.
- Use of the OAuth 2.0 flow with PKCE on desktop and mobile, with no embedded client secret when the provider allows it, and request of minimal scopes.
- Explicit revocation of the tokens on the provider side when an account is deleted, when the API supports it.

### 2. Malicious HTML, dangerous CSS and booby-trapped attachments

**Scenario**: a received email contains HTML, CSS or an attachment aiming to execute JavaScript, submit a form, load an external resource or exploit a parser.

**Measures**:
- Consider all email content and every attachment as hostile and untrusted input.
- Complete exclusion of any JavaScript engine (the `blitz-vibey-script` crate is neither compiled nor enabled in KAAP).
- Strict sanitization in `kaap-render` ([ADR-0008](../adr/0008-html-mail-rendering-pipeline.md)): `ammonia` for the DOM and `style="..."` (`filter_style_properties`), complemented by a dedicated filtering of the `<style>` content removing `@import` and any remote `url(...)`. Removal of the `<script>`, `<iframe>`, `<object>`, `<embed>`, `<form>` tags and of the `on*` handlers.
- Exclusive use of `HtmlDocument::from_html` (never `from_markup`) and possibility of switching instantly to the plain text view.
- Defensive validation of the MIME parsers (`mail-parser`) and size/depth limits.
- Opening of attachments only on explicit action, in a non-executable temporary directory, with an alert on risky extensions.

### 3. Tracking pixels, web fonts and misleading links

**Scenario**: at the mere opening of a message, a remote 1x1 pixel image, an external stylesheet, a web font (`@font-face`) or a preload reveals to the third-party server the IP address, the reading time and the client environment; or a link hides a fraudulent destination under a reassuring text or homograph characters.

**Measures**:
- Default blocking of any network request (`http://`, `https://`, `file://`) by `LocalOnlyNetProvider` in `kaap-render`: remote images, external CSS, web fonts and tracking pixels are blocked before any network output. Only `data:` URIs (coming from the `cid:` parts resolved locally) are served.
- Each blocked image keeps its dimensions and displays a neutral frame with its `alt` text, accompanied by a banner indicating the number of blocked elements and offering the explicit "Show" action (one-off or per approved sender).
- Disabling of any automatic preloading of links.
- Opening of links only in the system browser after explicit display of the real target URL and an alert in case of a text/target mismatch or of a homograph URL (punycode).

### 4. Abusive or hijacked access through the MCP server (v0.5)

**Scenario**: an AI client or a tool connected through MCP tries to read unauthorized accounts, to send messages without the user's knowledge or suffers a prompt injection hidden in the body of a received mail (indirect prompt injection) triggering a data exfiltration or a destructive action.

**Measures**:
- MCP server disabled by default and explicitly enabled by the user.
- Granular access control per account, per folder and per capability (reading, draft creation, search).
- Strict separation between read operations and irreversible side effects: sending a mail or permanent deletion cannot run silently without explicit human validation (draft mode is preferred).
- Local transport only (stdio or authenticated local socket), never exposed on the network.
- Viewable local logging of all MCP calls and of the data consulted.

### 5. Local compromise and network transport

**Scenario**: interception of IMAP/SMTP/HTTPS traffic on a public network or direct reading of the local files on a shared or stolen workstation.

**Measures**:
- Mandatory encrypted connections (TLS 1.2/1.3 with strict validation of system certificates, no bypass and no unauthorized downgrade to cleartext).
- Full at-rest encryption of the SQLite database and of the FTS5 index through **SQLCipher** ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)).
- Isolation of the application files in the standard XDG / system directories with restrictive permissions.

### 6. Forgotten or shared local session

**Scenario**: KAAP stays open on a workstation that is unlocked, lent or shared between several people. A third party in front of the screen reads the messages, triggers a password reset on a third-party service and retrieves its link in the inbox.

**Measures** ([ADR-0012](../adr/0012-account-security-model.md), rules A.3 to A.5):
- Optional lock of the application at opening and after inactivity, unlocked by passkey or system biometrics.
- Accepted limit: this lock is an interface barrier, not a cryptographic protection. A process running in the user's session can read the keyring, hence the SQLCipher key. Protection against local malware rests on the system (session lock, separate accounts, disk encryption).
- "Connected accounts" screen with one-click revocation, which deletes the account and all its secrets from the keyring.
- Local synchronization log, with no message content, to spot unexpected activity.

### 7. Sensitive mails displayed or indexed

**Scenario**: a password reset message, a login code or an alert about a change of recovery address appears in the list, in a preview or in the FTS5 search results. A person looking at the screen, a screenshot or a copy of the decrypted database exposes these contents, which open access to other accounts.

**Measures** ([ADR-0012](../adr/0012-account-security-model.md), rule A.7):
- 100% local detection of sensitive messages: `kaap-domain` carries the type of the marker, the rules live in `kaap-core`. No content leaves the machine for this analysis.
- Highlighting of these messages in the list and in the reading view, so that the user spots a request they did not make.
- The FTS5 index contains the text of these messages: it stays encrypted at rest by SQLCipher ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)), and neither the application logs nor the synchronization log repeat any subject, sender or body.
- Accepted limit: once the application is unlocked, these messages are readable like the others. The marker signals, it does not hide.

### 8. Offline recovery: theft or loss of the code

**Scenario**: the recovery code is photographed, copied into a synchronized note manager or found on paper by a third party, who also obtains the `recovery.key` file and the database (stolen workstation, unencrypted backup). Conversely, the user loses their code and then their OS keyring (reinstallation, deleted profile).

**Measures** ([ADR-0012](../adr/0012-account-security-model.md), rule A.2, and [ADR-0013](../adr/0013-offline-recovery-key-file.md)):
- The code is generated by the cryptographic random generator of the system (160 bits, 32 characters in Crockford Base32), displayed only once and never stored in clear. It is never displayed outside a terminal nor accepted as a command argument.
- `Argon2id` makes each attempt more expensive but does not save a weak code: it is the entropy of the code that makes the offline search impracticable.
- The `recovery.key` file only contains the master key encrypted by `XChaCha20-Poly1305`, with a key derived from the code by `Argon2id`: without the code, it reveals nothing, and the costly derivation slows down a brute-force attack.
- The code alone is not enough: `recovery.key` and the database are also needed. The user is invited to keep the code off the device.
- If the database file exists but the key is absent from the keyring, KAAP refuses to regenerate a key (`StoreError::MasterKeyMissing`) and overwrites nothing.
- No copy of the key or of the code on a server, no online recovery.
- The whole header of `recovery.key` (version, derivation parameters, salt, nonce) is authenticated. An altered file and a wrong code give the same error, and out-of-bounds parameters are refused before any derivation.
- The restored key is written to the keyring only after opening the database read-only. A key already present is never overwritten, and a failure modifies neither the keyring nor the files.
- Accepted limit: replacing the file (`kaap-cli recovery create --replace`) does not invalidate an old copy of `recovery.key` (backup, copy on another medium). With the old code, this copy still opens the database as long as the master key has not changed. If an old code may have leaked, all the old copies of the file must be destroyed. Rotation of the master key is not offered yet.
- Accepted limit: the simultaneous loss of the keyring and of the code makes the local data unrecoverable. The messages stay available at the provider and can be resynchronized into a new profile.

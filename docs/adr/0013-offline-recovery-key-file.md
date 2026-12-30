# 0013: Offline recovery code and format of the `recovery.key` file

- **Status**: Accepted
- **Date**: 2026-12-28

## Context and problem

The SQLCipher master key of a KAAP profile lives only in the system keyring ([ADR-0006](0006-os-keyring-secret-storage.md)). If this keyring is lost (system reinstallation, deleted user profile, reset keyring), the local database stays on disk but becomes undecryptable. KAAP then refuses to open or regenerate anything (`StoreError::MasterKeyMissing`).

[ADR-0012](0012-account-security-model.md) (rule A.2) sets the principle of an offline recovery code, with no server at all. What remains is to fix the format of the code, that of the file that seals the master key, the derivation parameters and the guarantees of the restoration.

## Decision

The `recovery` module of `kaap-store` carries all the logic. `kaap-cli` provides the command-line flow. The corresponding screen in `kaap-ui` remains to be done.

### Recovery code

- 160 bits drawn from the cryptographic generator (`rand::rng()`, that is `ThreadRng`, seeded from the system).
- Crockford Base32 encoding: 32 characters, displayed as 8 groups of 4 separated by hyphens.
- Tolerant input: case, spaces and hyphens are ignored, `O` is read as `0`, `I` and `L` are read as `1`. Any other character outside the alphabet, or a length different from 32, is refused (`RecoveryError::InvalidCodeFormat`).
- The canonical form (32 uppercase ASCII characters) serves as the password for the derivation.
- The `RecoveryCode` type is not clonable, its `Debug` display is masked and its memory is erased on release. The code appears in no error and no log.

### Derivation and encryption

- Derivation: `Argon2id` version 1.3, 64 MiB of memory, 3 passes, parallelism 1, random 16-byte salt, 32-byte key. It runs in `tokio::task::spawn_blocking`.
- The master key is encrypted with `XChaCha20-Poly1305`: random 24-byte nonce, the whole header passed as associated data (AAD).
- The master key is the 32-byte binary value. The keyring keeps it in lowercase hexadecimal (64 characters): only this form, the one KAAP generates, is accepted (`RecoveryError::UnsupportedMasterKey` otherwise).
- The derived key and the master key are held in buffers erased on release.

### Format of the `recovery.key` file

The file is placed next to the database (`kaap.db`). It is exactly 112 bytes. Integers are little-endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | identifier `KAAPRKEY` |
| 8 | 1 | format version (`1`) |
| 9 | 1 | derivation identifier (`1`: Argon2id v1.3) |
| 10 | 1 | encryption identifier (`1`: XChaCha20-Poly1305) |
| 11 | 1 | reserved (`0`) |
| 12 | 4 | Argon2id memory in KiB |
| 16 | 4 | number of Argon2id passes |
| 20 | 4 | Argon2id parallelism |
| 24 | 16 | salt |
| 40 | 24 | nonce |
| 64 | 32 | encrypted master key |
| 96 | 16 | Poly1305 authentication tag |

The first 64 bytes form the authenticated header.

### Defensive reading

Before any derivation and without any allocation depending on the content, the reading refuses:

- a file size different from 112 bytes (`MalformedFile`), checked on the metadata and then at reading, in a fixed buffer;
- an unexpected identifier, algorithm or reserved byte (`MalformedFile`);
- an unknown version (`UnsupportedVersion`);
- Argon2id parameters out of bounds (`ParamsOutOfBounds`): memory from 8 MiB to 1 GiB, 1 to 16 passes, parallelism from 1 to 8.

A wrong code and an altered file (parameters modified within the bounds, salt, nonce, encrypted data or tag) give the same error, `InvalidCodeOrFile`.

### Writing

Atomic write: temporary file created in the same folder, `fsync`, rename, then `fsync` of the folder on Unix. The file is created with `0600` permissions on Unix. On Windows, it inherits the rights of the user's profile folder.

Creation requires an existing profile whose master key is in the keyring and actually opens the database. If `recovery.key` already exists, the replacement must be requested explicitly (`--replace`).

### Restoration

Restoration is only possible if the database and `recovery.key` exist and the master key is absent from the keyring. A present key is never overwritten (`MasterKeyPresent`).

The decrypted key is written to the keyring only after opening the database read-only and finding the KAAP schema in it (`PRAGMA user_version` and `accounts` table). This check rules out a `recovery.key` file coming from another profile (`KeyDoesNotOpenDatabase`) and an empty database file, which would accept any key. A read-only connection never creates a database. On failure, neither the keyring nor the files are modified.

### Flow in `kaap-cli`

- `kaap-cli recovery create [--replace]`: displays the code only once, asks to retype two groups drawn at random (three attempts per group), then writes `recovery.key` only after this confirmation. Once the file is written, the command advises clearing the screen and the terminal history, where the code stays visible.
- `kaap-cli recovery restore`: the code is entered masked, never as a command argument.
- `kaap-cli account add` offers the same flow after the first account of a profile is added. In case of refusal or abandonment, the profile stays usable and a warning indicates the command to run later.
- The code is never displayed if standard input or output is not a terminal.

### Old `recovery.key` file left next to a new database

The file and the database only work as a pair. If the user moves or deletes a database whose key is lost, then creates a new profile at the same place, the old `recovery.key` can stay in place: it does not match the new database, but it remains the only way to reopen the old one.

KAAP cannot know which database a file belongs to without the code. It therefore never deletes or replaces this file on its own:

- the `MasterKeyMissing` message advises moving the database with its `recovery.key`, and moving rather than deleting;
- after the first account is added, if a `recovery.key` is already present, `kaap-cli account add` does not offer a new code and writes nothing. It displays a warning: the file may come from an old database, it must be put away with it, then `kaap-cli recovery create` must be run;
- without `--replace`, `recovery create` refuses to write and warns that the replacement would make the old database unrecoverable if the file belonged to it;
- a restoration attempted with this old file fails without modifying anything (`KeyDoesNotOpenDatabase`), since the decrypted key does not open the new database.

## Alternatives considered

### BIP39-style mnemonic phrase
- **Pros**: words easier to copy and reread than a string of characters, built-in checksum.
- **Cons**: list of 2048 words to embed and maintain, in English by default, for a small gain on a 32-character code typed once. Crockford Base32 already avoids the common confusions (`O` and `0`, `I`, `L` and `1`).

### Encrypt directly with the code, without a costly derivation
- **Pros**: simpler, instant restoration, 160 bits of entropy are enough in theory.
- **Cons**: no margin if the format of the code one day evolves toward a shorter input, and inconsistency with the local vault of [ADR-0006](0006-os-keyring-secret-storage.md), which relies on `Argon2id`. The cost (64 MiB and a few moments of computation) is only paid at creation and at restoration.

### `scrypt` or `PBKDF2` for the derivation
- **Pros**: old and very widespread algorithms.
- **Cons**: `PBKDF2` does not resist GPU attacks, `scrypt` is less flexible to parameterize. `Argon2id` is the current recommendation and the RustCrypto `argon2` crate stays in pure Rust.

### Store the sealed key in the database or in the keyring
- **Pros**: one less file to manage.
- **Cons**: in the database, the sealed key would only be readable with the key it is supposed to give back. In the keyring, it would disappear with it, which is precisely the case to cover.

### Extensible format (JSON, CBOR, variable-length fields)
- **Pros**: evolutions without a new format version.
- **Cons**: wider parsing surface on a file that the attacker can forge. A fixed-size format is validated entirely before any allocation, and the version byte is enough to evolve.

### Bind the file to its database by a cleartext identifier
- **Pros**: KAAP could detect without the code that a `recovery.key` belongs to another database, and say so with certainty.
- **Cons**: it would take an identifier readable without the key, therefore stored outside the encrypted database, in one more file to keep consistent. The systematic warning and the refusal to overwrite cover the risk without changing the format.

### Rotate the master key at each `--replace`
- **Pros**: an old copy of `recovery.key` would become useless.
- **Cons**: the whole database would have to be re-encrypted (`PRAGMA rekey`), a long operation that is risky if interrupted. Postponed: the limit is documented in the threat model.

## Consequences

- Losing the keyring no longer entails losing the local data, without any server holding a key.
- Whoever holds at once the code, `recovery.key` and the database can decrypt it. The code must be kept off the device.
- Replacing `recovery.key` does not invalidate its old copies: with the old code, an old copy still opens the database as long as the master key has not changed (see [THREAT_MODEL.md](../security/THREAT_MODEL.md), threat 8).
- Each creation or restoration uses 64 MiB of memory for the duration of the derivation.
- Two RustCrypto dependencies are added to `kaap-store`: `argon2` and `chacha20poly1305` (see [DEPENDENCIES.md](../architecture/DEPENDENCIES.md)).
- An old `recovery.key` is never deleted or replaced automatically. It is up to the user to put it away with the database it belongs to.
- The code stays visible in the terminal after creation. KAAP advises clearing the screen and the history, without being able to guarantee it.
- Remaining to be done: the creation and restoration screen in `kaap-ui` ([#16](https://github.com/DevRedious/kaap/issues/16)) and, if the need is confirmed, the rotation of the master key.

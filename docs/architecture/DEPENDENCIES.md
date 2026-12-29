# Dépendances du workspace KAAP

Ce document recense la combinaison exacte des dépendances externes retenues dans `Cargo.toml`, leurs licences vérifiées, leur rôle et la justification de compatibilité (en particulier entre `dioxus` / `dioxus-native` et les crates `blitz-*`).

## Matrice de compatibilité Dioxus Native et Blitz

Sur `crates.io`, la branche stable `0.7.10` de `dioxus` (feature `native`) dépend de `dioxus-native = "0.7.10"`, qui requiert la série `0.2.x` de Blitz et `cssparser = "0.35.0"`. Les versions `0.8.0-alpha.*` et `0.3.0-beta.*` étant des pré-versions, la combinaison stable et alignée ci-dessous est retenue dans `Cargo.toml` et figée dans `Cargo.lock` :

| Crate | Version | Licence | Rôle | Raison du choix |
|---|---|---|---|---|
| `dioxus` (`features = ["native"]`) | `0.7.10` | `MIT OR Apache-2.0` | Framework UI déclaratif (VirtualDOM) | Dernière version stable compatible avec `dioxus-native 0.7.10` |
| `dioxus-native` (`autofocus`) | `0.7.10` | `MIT OR Apache-2.0` | Intégration native sans WebView | Exécute Dioxus directement sur Blitz et Vello (ADR-0002) |
| `blitz-dom` | `0.2.4` | `MIT OR Apache-2.0` | DOM, style Stylo, layout Taffy, texte Parley | Version requise par `dioxus-native 0.7.10` |
| `blitz-html` | `0.2.0` | `MIT OR Apache-2.0` | Parseur HTML (`HtmlDocument::from_html`) | Série `0.2.x` alignée sur `blitz-dom 0.2.4` |
| `blitz-paint` | `0.2.1` | `MIT OR Apache-2.0` | Traduction DOM vers scène `anyrender` | Série `0.2.x` alignée sur `blitz-dom 0.2.4` |
| `blitz-shell` | `0.2.3` | `MIT OR Apache-2.0` | Boucle Winit et pont AccessKit | Version requise par `dioxus-native 0.7.10` |
| `blitz-traits` | `0.2.0` | `MIT OR Apache-2.0` | Traits réseau (`NetProvider`) et viewport | Version requise par `dioxus-native 0.7.10` et `blitz-dom 0.2.4` |
| `blitz-net` | `0.2.1` | `MIT OR Apache-2.0` | Client HTTP optionnel pour ressources distantes | Série `0.2.x` alignée (non activé par défaut dans `kaap-render`) |
| `parley` | `0.6.0` | `Apache-2.0 OR MIT` | Contexte typographique (`FontContext`) | Version utilisée par `blitz-dom 0.2.4` pour enregistrer les polices embarquées |
| `cssparser` | `0.35.0` | `MPL-2.0` | Filtrage CSS des balises `<style>` | Version exacte déjà présente via `blitz-dom 0.2.4` / Stylo (zéro duplication) |

## Autres dépendances du workspace

| Crate | Version | Licence | Rôle | Raison du choix |
|---|---|---|---|---|
| `mail-parser` | `1.0.6` | `Apache-2.0 OR MIT` | Parsing RFC 5322 et MIME (`text/html`, `cid:`) | Rapide, décodage paresseux, stable `1.x` |
| `ammonia` | `4.2.7` | `MIT OR Apache-2.0` | Assainissement HTML et `style="..."` | Liste blanche stricte basée sur `html5ever`, supporte `filter_style_properties` |
| `html5ever` | `0.40.1` | `MIT OR Apache-2.0` | Mesure de ce que l'analyseur HTML construit, avant de le construire (`kaap-render`, ADR-0015) | Déjà verrouillé par `ammonia` : même analyseur, aucune nouvelle crate |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | Encodage des pièces `cid:` en `data:` URI (`kaap-render`) et des polices embarquées (`kaap-ui`) | Standard Rust éprouvé |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | Décodage des `data:` URI dans `LocalOnlyNetProvider` | Déjà aligné sur Servo/`blitz-traits` |
| `rusqlite` (`bundled-sqlcipher-vendored-openssl`) | `0.44.0` | `MIT` (SQLCipher BSD-style) | Persistance locale SQLite, FTS5 et chiffrement | Chiffrement complet incluant l'index FTS5 (ADR-0004) |
| `keyring` | `4.2.0` | `MIT OR Apache-2.0` | Stockage des secrets dans le trousseau OS | Support multiplateforme Secret Service, Keychain, Credential Manager (ADR-0006) |
| `tokio` | `1.55.0` | `MIT` | Runtime asynchrone et coordination | Standard de l'écosystème réseau/async Rust (ADR-0003) |
| `thiserror` | `2.0.24` | `MIT OR Apache-2.0` | Erreurs typées dans les bibliothèques | Règle permanente `AGENTS.md` |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | Gestion d'erreurs dans les binaires (`kaap-desktop`, `xtask`) | Règle permanente `AGENTS.md` |
| `uuid` (`features = ["v7"]`) | `1.30.0` | `Apache-2.0 OR MIT` | Identifiants `UUIDv7` ordonnés dans le temps | Tri chronologique naturel et clé primaire adaptée à SQLite |
| `tracing` | `0.1.45` | `MIT` | Instrumentation structurée | Diagnostics propres sans fuite de secrets |
| `tracing-subscriber` | `0.3.24` | `MIT` | Initialisation des journaux dans les binaires | Standard pour `tracing` |
| `cargo_metadata` | `0.23.1` | `MIT` | Inspection du graphe de dépendances dans `xtask` | Vérification automatisée des frontières hexagonales (`check-arch`) |
| `directories` | `6.0.0` | `MIT OR Apache-2.0` | Résolution du dossier de données profil par OS | Emplacement standard XDG/AppData/Application Support pour `kaap.db` |
| `rand` | `0.10.5` | `MIT OR Apache-2.0` | Génération CSPRNG de la clé maître SQLCipher | Initialisation locale automatique sans dépendre d'OpenSSL |
| `secrecy` | `0.10.3` | `Apache-2.0 OR MIT` | Protection en mémoire des secrets et clés DB | Évite la copie non intentionnelle et efface à la libération |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | Mise à zéro mémoire explicite | Effacement sûr des tampons de secrets |
| `argon2` (`alloc`, `zeroize`) | `0.6.0` | `MIT OR Apache-2.0` | Dérivation Argon2id de la clé qui scelle `recovery.key` (ADR-0013) | RustCrypto en Rust pur, sans les features par défaut (`password-hash`, `getrandom`) |
| `chacha20poly1305` (`zeroize`) | `0.11.0` | `Apache-2.0 OR MIT` | Chiffrement authentifié XChaCha20-Poly1305 de la clé maître (ADR-0013) | RustCrypto en Rust pur, chiffrement en place sans allocation, nonce de 192 bits |
| `async-imap` (`runtime-tokio`) | `0.12.0` | `MIT OR Apache-2.0` | Client IMAP asynchrone (ADR-0011) | Intégration native Tokio sans `async-std` |
| `imap-proto` | `0.17.0` | `MIT OR Apache-2.0` | Structures `ENVELOPE`, `BODYSTRUCTURE`, `SPECIAL-USE` | Décodage typé des réponses IMAP et tests unitaires purs |
| `tokio-rustls` (`ring`) | `0.26.6` | `MIT OR Apache-2.0` | Adaptateur TLS asynchrone pour Tokio | Chiffrement `IMAPS` / `STARTTLS` sans OpenSSL |
| `rustls` (`ring`) | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | Pile TLS 1.2/1.3 en Rust | Primitives `ring`, zéro dépendance CMake/`aws-lc-rs` |
| `rustls-platform-verifier` | `0.7.1` | `MIT OR Apache-2.0` | Vérification des certificats via le magasin OS | Validation conforme au système (Linux/macOS/Windows) |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | Types `ServerName` et PKI de `rustls` | Interface standard `rustls 0.23` |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | Consommation des streams `async-imap` | `TryStreamExt` pour collecter `FETCH` / `LIST` |
| `chrono` | `0.4.46` | `MIT OR Apache-2.0` | Horodatages `INTERNALDATE` / RFC 2822 | Requis par `async-imap 0.12.0` et formatage dates CLI |
| `chrono` (`clock`, dans `kaap-desktop` seulement) | `0.4.46` | `MIT OR Apache-2.0` | Heure locale des messages affichés | Ajoute `iana-time-zone 0.1.65` (`MIT OR Apache-2.0`) pour lire le fuseau du système. Sans elle, les heures seraient affichées en UTC |
| `blitz-shell` | `0.2.3` | `MIT OR Apache-2.0` | Boucle d'événements et fenêtre | Déjà verrouillé par `dioxus-native`. Déclaré pour lancer la fenêtre avec nos propres fournisseurs réseau et navigation (ADR-0015) |
| `reqwest` | `0.12.28` | `MIT OR Apache-2.0` | Téléchargement des images distantes d'un mail | Déjà verrouillé par `dioxus-native` à travers `blitz-net`. Déclaré pour remplacer le client de `blitz-net`, qui suit les redirections et résout les noms sans contrôle (ADR-0015). La série `0.13` existe : `0.12` est gardée pour ne pas embarquer deux piles HTTP. N'est atteint qu'à travers le verrou réseau, après « Afficher les images » |
| `webbrowser` | `1.2.8` | `MIT OR Apache-2.0` | Ouverture d'un lien confirmé dans le navigateur du système | Déjà verrouillé par `dioxus-native`. Appelé seulement après confirmation de l'adresse réelle |
| `clap` (`derive`) | `4.6.10` | `MIT OR Apache-2.0` | Parsing des sous-commandes de `kaap-cli` | Interface CLI typée pour `account add`, `sync`, `list` |
| `rpassword` | `8.0.0` | `Apache-2.0` | Lecture masquée du mot de passe IMAP | Évite les mots de passe en arguments CLI ou variables d'environnement |

## Outils de développement de `kaap-ui` et `kaap-desktop`

Ces crates ne servent qu'aux exemples et aux tests (galerie et écrans rendus sans fenêtre, mesures de fluidité). Elles étaient déjà dans `Cargo.lock`, tirées par `dioxus-native`, et n'entrent dans aucun binaire livré.

| Crate | Version | Licence | Rôle |
|---|---|---|---|
| `dioxus-native-dom` | `0.7.10` | `MIT OR Apache-2.0` | Document Blitz piloté par Dioxus, sans fenêtre |
| `blitz-paint` | `0.2.1` | `MIT OR Apache-2.0` | Peinture du document dans une scène |
| `anyrender` et `anyrender_vello_cpu` | `0.6.2` et `0.8.1` | `MIT OR Apache-2.0` | Rendu de la scène en image sur CPU |
| `png` | `0.17.16` | `MIT OR Apache-2.0` | Écriture des captures |
| `keyboard-types` | `0.7.0` | `MIT OR Apache-2.0` | Événements clavier des tests |

## Polices et icônes de l'interface

Les polices `Atkinson Hyperlegible Next` et `Atkinson Hyperlegible Mono` (`assets/brand/fonts/`, licence **SIL OFL 1.1**) sont embarquées dans `kaap-ui`. Les icônes viennent de **Phosphor Icons** (licence **MIT**) : seuls les SVG utilisés sont copiés dans `crates/kaap-ui/assets/icons/`, avec leur licence.

## Polices embarquées

Les polices de repli `Arimo`, `Tinos` et `Cousine` sont embarquées dans `assets/fonts/` sous licence **`Apache-2.0`** (fichiers `*-LICENSE.txt` inclus) et enregistrées directement dans `parley::FontContext` par `kaap-render`, sans dépendre de `fontconfig`.

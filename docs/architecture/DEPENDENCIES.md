# Dépendances du workspace KAAP

Ce document recense la combinaison exacte des dépendances externes retenues dans `Cargo.toml`, leurs licences vérifiées, leur rôle et la justification de compatibilité (en particulier entre `dioxus` / `dioxus-native` et les crates `blitz-*`).

## Matrice de compatibilité Dioxus Native et Blitz

Sur `crates.io`, la branche stable `0.7.10` de `dioxus` (feature `native`) dépend de `dioxus-native = "0.7.10"`, qui requiert la série `0.2.x` de Blitz et `cssparser = "0.35.0"`. Les versions `0.8.0-alpha.*` et `0.3.0-beta.*` étant des pré-versions, la combinaison stable et alignée ci-dessous est retenue dans `Cargo.toml` et figée dans `Cargo.lock` :

| Crate | Version | Licence | Rôle | Raison du choix |
|---|---|---|---|---|
| `dioxus` (`features = ["native"]`) | `0.7.10` | `MIT OR Apache-2.0` | Framework UI déclaratif (VirtualDOM) | Dernière version stable compatible avec `dioxus-native 0.7.10` |
| `dioxus-native` | `0.7.10` | `MIT OR Apache-2.0` | Intégration native sans WebView | Exécute Dioxus directement sur Blitz et Vello (ADR-0002) |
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
| `ammonia` | `4.2.6` | `MIT OR Apache-2.0` | Assainissement HTML et `style="..."` | Liste blanche stricte basée sur `html5ever`, supporte `filter_style_properties` |
| `base64` | `0.22.1` | `MIT OR Apache-2.0` | Encodage des pièces `cid:` en `data:` URI | Standard Rust éprouvé |
| `data-url` | `0.3.2` | `MIT OR Apache-2.0` | Décodage des `data:` URI dans `LocalOnlyNetProvider` | Déjà aligné sur Servo/`blitz-traits` |
| `rusqlite` (`bundled-sqlcipher-vendored-openssl`) | `0.44.0` | `MIT` (SQLCipher BSD-style) | Persistance locale SQLite, FTS5 et chiffrement | Chiffrement complet incluant l'index FTS5 (ADR-0004) |
| `keyring` | `4.2.0` | `MIT OR Apache-2.0` | Stockage des secrets dans le trousseau OS | Support multiplateforme Secret Service, Keychain, Credential Manager (ADR-0006) |
| `tokio` | `1.55.0` | `MIT` | Runtime asynchrone et coordination | Standard de l'écosystème réseau/async Rust (ADR-0003) |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | Erreurs typées dans les bibliothèques | Règle permanente `AGENTS.md` |
| `anyhow` | `1.0.105` | `MIT OR Apache-2.0` | Gestion d'erreurs dans les binaires (`kaap-desktop`, `xtask`) | Règle permanente `AGENTS.md` |
| `uuid` (`features = ["v7"]`) | `1.29.3` | `Apache-2.0 OR MIT` | Identifiants `UUIDv7` ordonnés dans le temps | Tri chronologique naturel et clé primaire adaptée à SQLite |
| `tracing` | `0.1.45` | `MIT` | Instrumentation structurée | Diagnostics propres sans fuite de secrets |
| `tracing-subscriber` | `0.3.24` | `MIT` | Initialisation des journaux dans les binaires | Standard pour `tracing` |
| `cargo_metadata` | `0.23.1` | `MIT` | Inspection du graphe de dépendances dans `xtask` | Vérification automatisée des frontières hexagonales (`check-arch`) |

## Polices embarquées

Les polices de repli `Arimo`, `Tinos` et `Cousine` sont embarquées dans `assets/fonts/` sous licence **`Apache-2.0`** (fichiers `*-LICENSE.txt` inclus) et enregistrées directement dans `parley::FontContext` par `kaap-render`, sans dépendre de `fontconfig`.

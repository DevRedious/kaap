# Registre des décisions d'architecture (ADR)

Conformément aux règles du projet, toute décision structurante d'architecture ou de choix technologique est consignée ici sous la forme d'un ADR (Architecture Decision Record) au format MADR court.

## Index des ADR

| Numéro | Titre | Statut | Date |
|---|---|---|---|
| [0001](0001-rust-core-language.md) | Rust comme langage cœur | Accepté | 2026-12-20 |
| [0002](0002-dioxus-native-ui.md) | Dioxus Native (Blitz et Vello) comme interface utilisateur | Accepté | 2026-12-20 |
| [0003](0003-tokio-async-runtime.md) | Tokio comme runtime asynchrone | Accepté | 2026-12-20 |
| [0004](0004-sqlite-fts5-local-storage.md) | SQLite, FTS5 et SQLCipher pour le stockage local | Accepté | 2026-12-20 |
| [0005](0005-hexagonal-architecture-provider-adapters.md) | Architecture hexagonale et adaptateurs fournisseurs séparés | Accepté | 2026-12-20 |
| [0006](0006-os-keyring-secret-storage.md) | Stockage des secrets dans le trousseau OS (crate `keyring`) | Accepté | 2026-12-20 |
| [0007](0007-optional-notification-relay.md) | Relais de notifications optionnel sans stockage des corps de mails | Proposé | 2026-12-20 |
| [0008](0008-html-mail-rendering-pipeline.md) | Pipeline de rendu des emails HTML (`kaap-render`) | Accepté | 2026-12-20 |
| [0009](0009-domain-model-and-ports.md) | Modèle du domaine et découpage des ports hexagonaux | Accepté | 2026-12-21 |
| [0010](0010-optional-local-ai.md) | IA locale optionnelle avec `mistral.rs` | Proposé | 2026-12-21 |
| [0011](0011-imap-adapter-and-dev-cli.md) | Adaptateur IMAP (`kaap-provider-imap`) et CLI développeur (`kaap-cli`) | Accepté | 2026-12-21 |
| [0012](0012-account-security-model.md) | Modèle de sécurité des comptes et des accès (client et futur service) | Accepté | 2026-12-21 |
| [0013](0013-offline-recovery-key-file.md) | Code de récupération hors ligne et format du fichier `recovery.key` | Accepté | 2026-12-28 |
| [0014](0014-ui-components-theme-and-blitz-limits.md) | Composants d'interface, jetons de thème et limites de Blitz | Accepté | 2026-12-29 |
| [0015](0015-inbox-screen-wiring-and-mail-isolation.md) | Écran de boîte de réception, liaison aux services et isolation du contenu des mails | Accepté | 2026-12-29 |

## Modèle MADR court

```markdown
# NNNN : Titre court de la décision

- **Statut** : Proposé | Accepté | Remplacé par ADR-XXXX | Rejeté
- **Date** : YYYY-MM-DD

## Contexte et problème

Description concise du besoin, des contraintes techniques et de l'enjeu.

## Décision retenue

Choix formulé clairement et périmètre d'application.

## Alternatives envisagées

### Option A
- **Avantages** : ...
- **Inconvénients** : ...

### Option B
- **Avantages** : ...
- **Inconvénients** : ...

## Conséquences

Impacts positifs, dettes acceptées et risques à surveiller.

## Critères de validation (si statut Proposé)

Points à vérifier expérimentalement avant de passer au statut Accepté.
```

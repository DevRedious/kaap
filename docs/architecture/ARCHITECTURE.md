# Architecture technique de KAAP

KAAP suit une architecture hexagonale (Ports et Adaptateurs). Le cœur applicatif ne dépend ni de l'interface graphique, ni de SQLite, ni d'un protocole réseau particulier. Cette séparation garantit la testabilité du domaine métier et l'ajout indépendant de nouveaux fournisseurs ou plateformes.

## Vue d'ensemble des crates

L'espace de travail Rust est découpé autour d'un noyau pur, d'un pipeline de rendu email isolé et de crates adaptateurs spécialisés :

- `kaap-domain` : entités métier (`AccountId`, `MessageId`, `FolderId`, `ThreadId`, `AttachmentId`, `Account`, `Folder`, `MessageSummary`, `AttachmentMeta`, `MailAddress`, `Timestamp`), règles métier et erreurs typées du domaine. Aucune dépendance I/O, base de données, réseau, runtime asynchrone ou UI.
- `kaap-provider` : trait commun des fournisseurs (`ProviderAdapter`), endpoint IMAP (`ImapEndpoint`, `ImapTlsMode`), curseurs (`ImapCursor`) et types de synchronisation (`SyncCursor`, `SyncDelta`, `SyncedMessage`, `RemoteMessageId`, `FlagChange`, `MailMutation`, `ProviderCapabilities`, `ProviderError`).
- `kaap-core` : cas d'usage applicatifs (`SyncService`, `OutboxService`, recherche) et définition des **ports** (traits asynchrones `MailStore`, `OutboxStore`, `SearchIndex`, `SecretStore`, et horloge `Clock`) vers l'extérieur.
- `kaap-store` : adaptateur de persistance locale sur SQLite, FTS5 et SQLCipher (`rusqlite` avec `bundled-sqlcipher-vendored-openssl`) amorçage partagé du profil applicatif OS (`open_or_init_profile_store`, `default_profile_db_path`) et code de récupération hors ligne de la clé maître (module `recovery`, fichier `recovery.key`, [ADR-0013](../adr/0013-offline-recovery-key-file.md)).
- `kaap-provider-imap` : adaptateur fournisseur IMAP sur `async-imap`, `tokio-rustls` (`ring`) et `rustls-platform-verifier` (`IMAPS` 993 / `STARTTLS` obligatoire, mapping `SPECIAL-USE`, `ENVELOPE` et `BODYSTRUCTURE`).
- `kaap-secrets` : port et adaptateur de stockage des mots de passe, jetons OAuth et clé SQLCipher via le trousseau OS (`keyring`), complété en v0.2 par un coffre chiffré optionnel (`Argon2id` + `XChaCha20-Poly1305`).
- `kaap-render` : pipeline autonome de préparation et de rendu des emails (`mail-parser`, résolution `cid:` vers `data:`, assainissement `ammonia` + `cssparser`, normalisation Blitz, polices de repli `Arimo`/`Tinos`/`Cousine` embarquées, `LocalOnlyNetProvider`, construction `HtmlDocument::from_html`). Ne dépend d'aucun crate UI (`kaap-ui`, `dioxus`, `dioxus-native`, `blitz-shell`).
- `kaap-ui` : jetons de thème typés (sombre, clair, système), feuille de style, icônes et composants de présentation en **Dioxus Native** (moteur Blitz, rendu Vello). Les composants reçoivent des valeurs et émettent des rappels, sans accès au stockage, au trousseau ni au réseau. Limites de Blitz et contournements : [ADR-0014](../adr/0014-ui-components-theme-and-blitz-limits.md). L'écran de boîte de réception (`kaap_ui::inbox`) reçoit des modèles de vue et émet des actions ; `check-arch` interdit à `kaap-ui` toute dépendance vers les ports, le stockage, le trousseau ou IMAP.
- `apps/kaap-desktop` : racine de composition desktop. Sa bibliothèque ouvre le profil chiffré, exécute les travaux (lectures locales, synchronisation, chargement des messages) sur le runtime Tokio, tient l'état de la fenêtre en deux transitions synchrones (`begin`, `finish`) et lance la fenêtre avec un verrou réseau et un intercepteur de liens ([ADR-0015](../adr/0015-inbox-screen-wiring-and-mail-isolation.md)).
- `apps/kaap-cli` : CLI développeur assemblant `kaap-core`, `kaap-store`, `kaap-secrets` et `kaap-provider-imap` (zéro dépendance UI) pour l'ajout vérifié de compte IMAP, la synchronisation incrémentale, la lecture hors ligne et le code de récupération (`recovery create`, `recovery restore`).
- `apps/mobile` : placeholder pour les futures cibles Android et iOS (v0.4).
- `backend/relay` : placeholder pour le relais de notifications optionnel sans stockage des corps de mails (v0.6).
- Futurs crates prévus par la feuille de route : adaptateurs fournisseurs (`kaap-provider-gmail` en v0.2, `kaap-provider-graph` en v0.3), adaptateur entrant `kaap-mcp` (v0.5) et future crate d'IA locale `kaap-ai` (statut : planifiée, voir [ADR-0010](../adr/0010-optional-local-ai.md)).

```mermaid
flowchart TD
    DESKTOP["apps/kaap-desktop"]
    CLI["apps/kaap-cli (CLI développeur IMAP)"]
    MOBILE["apps/mobile (placeholder v0.4)"]
    UI["kaap-ui (Dioxus Native / Blitz + Vello)"]
    RENDER["kaap-render (Pipeline mail HTML sans UI)"]

    subgraph Core["Noyau métier et ports"]
        CORE["kaap-core (Services & Ports)"]
        PROV["kaap-provider (Traits fournisseurs)"]
        DOM["kaap-domain (Modèle pur, zéro I/O)"]
        CORE --> PROV
        CORE --> DOM
        PROV --> DOM
    end

    STORE["kaap-store (SQLite + FTS5 + SQLCipher)"]
    SECRETS["kaap-secrets (Trousseau OS / Coffre v0.2)"]
    IMAP["kaap-provider-imap (async-imap + rustls)"]

    DESKTOP --> UI
    DESKTOP --> RENDER
    DESKTOP --> CORE
    DESKTOP --> STORE
    DESKTOP --> SECRETS
    CLI --> CORE
    CLI --> STORE
    CLI --> SECRETS
    CLI --> IMAP
    MOBILE --> UI
    UI --> RENDER
    UI --> DOM
    RENDER --> DOM

    IMAP --> CORE
    IMAP --> PROV
    IMAP --> DOM
    STORE --> CORE
    STORE --> PROV
    STORE --> DOM
    SECRETS --> CORE
    SECRETS --> DOM
```

Voir aussi [DEPENDENCIES.md](DEPENDENCIES.md) pour la matrice exacte des versions et licences retenues.

## Les ports (traits) du cœur

Les frontières entre `kaap-core` et les adaptateurs sortants s'appuient sur les traits suivants :

1. **Port de stockage principal (`MailStore`)** : persistance transactionnelle des comptes (`Account`), dossiers (`Folder`), résumés de messages paginés (`MessageSummary`), MIME brut (`Vec<u8>`) et curseurs de synchronisation (`SyncCursor`).
2. **Port de file d'actions hors ligne (`OutboxStore`)** : gestion durable de la file `pending_actions` via `enqueue(PendingAction)`, `next_due(now)`, `mark_done`, `mark_failed`, `mark_paused_auth` et `reschedule(id, next_attempt_at)` pour piloter le service `OutboxService`.
3. **Port d'indexation et de recherche (`SearchIndex`)** : recherche plein texte locale par compte (`search(account_id, query, limit) -> Vec<MessageId>`), découpée du stockage relationnel pour isoler les requêtes FTS5.
4. **Port d'horloge (`Clock`)** : fourniture déterministe de l'instant courant (`now() -> Timestamp` en millisecondes Unix UTC) afin de tester sans délai ni aléa les politiques de backoff exponentiel de `OutboxService`.
5. **Port fournisseur (`ProviderAdapter` dans `kaap-provider`)** : capacités du protocole, vérification d'authentification (`verify_auth`), listage des dossiers (`list_folders`), synchronisation incrémentale (`sync_incremental`), téléchargement du MIME brut à la demande (`fetch_message_raw`), soumission d'un message sortant (`send_message`) et application de mutations (`apply_mutation`).
6. **Port secrets (`SecretStore`)** : lecture, écriture et suppression d'un secret identifié par un compte et un type de jeton, sans jamais exposer le secret dans le stockage SQLite.

Les adaptateurs fournissent l'implémentation concrète de ces traits. Pour les tests unitaires et d'intégration du cœur, des doublures de test en mémoire peuvent implémenter ces traits uniquement dans les modules `#[cfg(test)]`, sans jamais simuler du réseau en production. L'outil `xtask` (`cargo run -p xtask -- check-arch`) vérifie automatiquement via `cargo_metadata` que `kaap-domain` n'importe aucune dépendance I/O/UI, que `kaap-core` et `kaap-provider` restent isolés de `kaap-provider-imap` et des crates réseau/TLS, que `kaap-provider-imap` reste indépendant du stockage/trousseau/UI et que `kaap-render` ne dépend d'aucun crate UI.

## Flux principaux

### 1. Synchronisation entrante

La synchronisation suit un modèle incrémental piloté par le curseur stocké localement (`UidValidity` / dernier `UID` pour IMAP, `historyId` pour Gmail, `deltaLink` pour Graph).

```mermaid
sequenceDiagram
    participant P as ProviderAdapter
    participant A as kaap-core
    participant S as SecretStore (kaap-secrets)
    participant D as MailStore (kaap-store / SQLCipher)
    participant UI as kaap-ui (Dioxus Native)

    A->>D: Lire le curseur de sync du compte
    A->>S: Récupérer le jeton ou mot de passe
    A->>P: Sync incrémentale depuis le curseur
    P-->>A: Nouveaux messages, flags modifiés, suppressions, nouveau curseur
    A->>D: Transaction atomique (maj messages + FTS5 + curseur)
    A-->>UI: Événement de mise à jour des fils
```

### 2. Envoi et mutations hors ligne

Toute action utilisateur passe d'abord par une écriture locale durable afin que l'interface réponde immédiatement même sans réseau.

```mermaid
sequenceDiagram
    participant UI as kaap-ui (Dioxus Native)
    participant A as kaap-core
    participant D as MailStore / Outbox
    participant P as ProviderAdapter

    UI->>A: Demande d'envoi (ou archivage / lecture)
    A->>D: Enregistrer brouillon + action dans pending_actions
    A-->>UI: Confirmation locale immédiate (statut en attente)
    Note over A,P: Dès qu'une connexion est disponible
    A->>D: Lire la prochaine action en attente
    A->>P: Exécuter l'envoi ou la mutation distante
    alt Succès
        P-->>A: Identifiant distant / confirmation
        A->>D: Marquer l'action terminée et maj le message
        A-->>UI: Statut synchronisé
    else Erreur transitoire
        P-->>A: Erreur réseau ou quota
        A->>D: Planifier nouvelle tentative (backoff)
    end
```

### 3. Lecture et recherche locale

- **Lecture d'un message** : `kaap-desktop` charge le message brut depuis la base locale, ou le télécharge une fois puis le range. `kaap-render` le prépare hors du fil de l'interface (`prepare_eml_embedded` : `mail-parser`, résolution `cid:`, assainissement `ammonia` + `cssparser`, sans feuille de style, classe, identifiant ni adresse distante). `kaap-ui` insère ce fragment dans la zone de lecture. Les éléments distants ne sont demandés qu'après « Afficher les images », pour ce message seulement.
- **Recherche locale** : la recherche ne dépend pas du serveur distant. `kaap-desktop` interroge le port `SearchIndex`, implémenté par `kaap-store` sur la table virtuelle FTS5 (expéditeur, objet, aperçu), chiffrée au repos via SQLCipher. Les listes filtrées et paginées passent par le port `MessageQuery`.

## Modèle de threading et d'exécution Tokio

L'interface graphique Dioxus Native / Blitz s'exécute sur une boucle événementielle Winit sur le thread principal. Aucune opération bloquante (réseau, chiffrement lourd, SQLite) ne doit s'exécuter sur ce thread.

- **Thread principal (UI)** : exécute le VirtualDOM Dioxus Native, la résolution de style/layout Blitz et le rendu Vello.
- **Runtime Tokio multi-thread** : hébergé par le binaire d'application (`apps/kaap-desktop`), il exécute les tâches réseau (IMAP IDLE, clients HTTP/TLS, worker de la file sortante, rafraîchissement périodique).
- **Opérations SQLite / SQLCipher** : les appels synchrones à `rusqlite` sont isolés sur un worker dédié via `tokio::task::spawn_blocking` pour éviter de bloquer les threads workers de Tokio et sérialiser proprement les écritures.
- **Pont UI <-> Cœur** : la communication est asynchrone par messages typés via des canaux bornés `tokio::sync::mpsc` et réveil non bloquant de la boucle UI.

## Gestion hors ligne et file d'actions en attente

La file `pending_actions` garantit qu'aucune intention utilisateur n'est perdue lors d'une coupure réseau ou d'une fermeture de l'application :

- **Persistance avant exécution** : chaque envoi ou modification d'état est écrit dans SQLite avant toute tentative réseau.
- **Idempotence et ordre** : chaque action porte un identifiant unique `UUIDv7` généré localement, un type, une charge utile sérialisée, un compteur de tentatives et une date d'éligibilité.
- **Reprise sur erreur** : les erreurs réseau temporaires déclenchent un backoff exponentiel borné. Les erreurs d'authentification mettent l'action en pause et demandent une ré-authentification à l'utilisateur. Les erreurs permanentes passent l'action en état d'échec exploitable par l'utilisateur sans bloquer le reste de la file.

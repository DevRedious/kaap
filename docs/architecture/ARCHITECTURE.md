# Architecture technique de KAAP

KAAP suit une architecture hexagonale (Ports et Adaptateurs). Le cœur applicatif ne dépend ni de l'interface graphique, ni de SQLite, ni d'un protocole réseau particulier. Cette séparation garantit la testabilité du domaine métier et l'ajout indépendant de nouveaux fournisseurs ou plateformes.

## Vue d'ensemble des crates

L'espace de travail Rust est découpé autour d'un noyau pur, d'un pipeline de rendu email isolé et de crates adaptateurs spécialisés :

- `kaap-domain` : entités métier (`Account`, `Folder`, `Thread`, `Message`, `Attachment`, `Draft`), curseurs de synchronisation, file d'actions en attente et erreurs typées du domaine. Aucune dépendance I/O ou asynchrone lourde.
- `kaap-app` : cas d'usage applicatifs (synchronisation, recherche, envoi, gestion des comptes, dépilement hors ligne) et définition des **ports** (traits Rust) vers l'extérieur.
- `kaap-render` : pipeline autonome de préparation et de rendu des emails (`mail-parser`, résolution `cid:` vers `data:`, assainissement DOM/CSS, normalisation Blitz, alias de polices, `LocalOnlyNetProvider`, construction `HtmlDocument::from_html`), sans dépendance à l'interface applicative `kaap-ui`.
- `kaap-ui` : composants d'interface partagés en **Dioxus Native** (moteur Blitz, rendu Vello).
- `kaap-storage-sqlite` : adaptateur de persistance locale sur SQLite, FTS5 et SQLCipher (`rusqlite`).
- `kaap-secrets-keyring` : adaptateur de stockage des mots de passe, jetons OAuth et clé SQLCipher via le trousseau OS (`keyring`), complété en v0.2 par un coffre chiffré optionnel (`Argon2id` + `ChaCha20-Poly1305`).
- `kaap-provider-imap` : adaptateur IMAP/IDLE et SMTP.
- `kaap-provider-gmail` : adaptateur Gmail API (v0.2).
- `kaap-provider-graph` : adaptateur Microsoft Graph (v0.3).
- `kaap-notify` : adaptateur de notifications locales OS et client optionnel vers un relais sans contenu (v0.6).
- `kaap-mcp` : adaptateur entrant exposant les cas d'usage permissionnés via MCP (v0.5).
- `apps/desktop` et `apps/mobile` : points d'entrée binaires assemblant `kaap-ui`, `kaap-render`, le runtime Tokio et les adaptateurs.

```mermaid
flowchart TD
    APPS["apps/desktop & apps/mobile"]
    UI["kaap-ui (Dioxus Native / Blitz + Vello)"]
    RENDER["kaap-render (Pipeline mail HTML sans UI)"]
    MCP["kaap-mcp (Adaptateur entrant v0.5)"]

    subgraph Core["Cœur applicatif"]
        APP["kaap-app (Cas d'usage & Ports)"]
        DOM["kaap-domain (Modèle pur & Règles métier)"]
        APP --> DOM
    end

    SQL["kaap-storage-sqlite (SQLite + FTS5 + SQLCipher)"]
    KEY["kaap-secrets-keyring (Trousseau OS / Coffre v0.2)"]
    IMAP["kaap-provider-imap (IMAP / SMTP)"]
    GMAIL["kaap-provider-gmail (Gmail API)"]
    GRAPH["kaap-provider-graph (MS Graph)"]
    NOTIF["kaap-notify (Notifications OS & Relais v0.6)"]

    APPS --> UI
    APPS --> RENDER
    UI --> APP
    UI --> RENDER
    MCP --> APP

    APP --> SQL
    APP --> KEY
    APP --> IMAP
    APP --> GMAIL
    APP --> GRAPH
    APP --> NOTIF
```

## Les ports (traits) du cœur

Les frontières entre `kaap-app` et les adaptateurs sortants s'appuient sur quatre ensembles de traits :

1. **Port de stockage (`MailStore` / `OutboxStore`)** : persistance transactionnelle des comptes, dossiers, messages, pièces jointes, index de recherche plein texte, curseurs de synchronisation et file d'actions en attente.
2. **Port fournisseur (`MailProvider`)** : capacités du protocole, vérification d'authentification, récupération incrémentale des deltas ou UIDs, téléchargement d'un corps de message ou d'une pièce jointe à la demande, soumission d'un message sortant et application de mutations (lu, archive, suppression, déplacement).
3. **Port secrets (`SecretStore`)** : lecture, écriture et suppression d'un secret identifié par un compte et un type de jeton, sans jamais exposer le secret dans le stockage SQLite.
4. **Port notifications (`NotificationSink`)** : émission de notifications locales sur l'appareil et gestion optionnelle des abonnements à un relais externe.

Les adaptateurs fournissent l'implémentation concrète de ces traits. Pour les tests unitaires et d'intégration du cœur, des doublures de test en mémoire peuvent implémenter ces traits uniquement dans les modules `#[cfg(test)]` ou dans un crate de test dédié, sans jamais simuler du réseau en production.

## Flux principaux

### 1. Synchronisation entrante

La synchronisation suit un modèle incrémental piloté par le curseur stocké localement (`UidValidity` / dernier `UID` pour IMAP, `historyId` pour Gmail, `deltaLink` pour Graph).

```mermaid
sequenceDiagram
    participant P as MailProvider
    participant A as kaap-app
    participant S as SecretStore
    participant D as MailStore (SQLCipher)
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
    participant A as kaap-app
    participant D as MailStore / Outbox
    participant P as MailProvider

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

- **Lecture d'un message** : `kaap-ui` récupère les données brutes MIME ou les parties déjà extraites auprès de `kaap-app` et confie à `kaap-render` la préparation (extraction `mail-parser`, résolution `cid:`, assainissement, normalisation Blitz, table d'alias de polices) puis le rendu HTML dans Blitz avec `LocalOnlyNetProvider` actif par défaut.
- **Recherche locale** : la recherche ne dépend pas du serveur distant par défaut. `kaap-ui` interroge `kaap-app`, qui traduit la requête en recherche structurée et plein texte sur `MailStore` (table virtuelle FTS5 chiffrée au repos via SQLCipher, avec filtres par compte, dossier, date et pièces jointes) et renvoie les résultats paginés.

## Modèle de threading et d'exécution Tokio

L'interface graphique Dioxus Native / Blitz s'exécute sur une boucle événementielle Winit sur le thread principal. Aucune opération bloquante (réseau, chiffrement lourd, SQLite) ne doit s'exécuter sur ce thread.

- **Thread principal (UI)** : exécute le VirtualDOM Dioxus Native, la résolution de style/layout Blitz et le rendu Vello.
- **Runtime Tokio multi-thread** : hébergé par le binaire d'application (`apps/desktop` ou `apps/mobile`), il exécute les tâches réseau (IMAP IDLE, clients HTTP/TLS, worker de la file sortante, rafraîchissement périodique).
- **Opérations SQLite / SQLCipher** : les appels synchrones à `rusqlite` sont isolés sur un pool ou un thread dédié via `tokio::task::spawn_blocking` (ou un acteur SQLite dédié sur un canal borné) pour éviter de bloquer les threads workers de Tokio et sérialiser proprement les écritures.
- **Pont UI <-> Cœur** : la communication est asynchrone par messages typés. L'UI envoie des commandes sur un canal `tokio::sync::mpsc` ; le cœur notifie les projections d'état vers les tâches/signaux Dioxus via des canaux bornés et un réveil Winit/Blitz (`BlitzShellProxy` / waker asynchrone) sans bloquer le thread principal.

## Gestion hors ligne et file d'actions en attente

La file `pending_actions` garantit qu'aucune intention utilisateur n'est perdue lors d'une coupure réseau ou d'une fermeture de l'application :

- **Persistance avant exécution** : chaque envoi ou modification d'état est écrit dans SQLite avant toute tentative réseau.
- **Idempotence et ordre** : chaque action porte un identifiant unique généré localement, un type, une charge utile sérialisée, un compteur de tentatives et une date d'éligibilité. Les mutations sur un même message respectent leur ordre de création.
- **Reprise sur erreur** : les erreurs réseau temporaires déclenchent un backoff exponentiel borné. Les erreurs d'authentification mettent l'action en pause et demandent une ré-authentification à l'utilisateur. Les erreurs permanentes (destinataire invalide, message déjà purgé côté serveur) passent l'action en état d'échec exploitable par l'utilisateur sans bloquer le reste de la file.

# Architecture technique de KAAP

KAAP suit une architecture hexagonale (Ports et Adaptateurs). Le cœur applicatif ne dépend ni de l'interface graphique, ni de SQLite, ni d'un protocole réseau particulier. Cette séparation garantit la testabilité du domaine métier et l'ajout indépendant de nouveaux fournisseurs ou plateformes.

## Vue d'ensemble des crates

L'espace de travail Rust est découpé autour d'un noyau pur et de crates adaptateurs spécialisés :

- `kaap-domain` : entités métier (`Account`, `Folder`, `Thread`, `Message`, `Attachment`, `Draft`), curseurs de synchronisation, file d'actions en attente et erreurs typées du domaine. Aucune dépendance I/O ou asynchrone lourde.
- `kaap-app` : cas d'usage applicatifs (synchronisation, recherche, envoi, gestion des comptes, dépilement hors ligne) et définition des **ports** (traits Rust) vers l'extérieur.
- `kaap-storage-sqlite` : adaptateur de persistance locale sur SQLite et FTS5.
- `kaap-secrets-keyring` : adaptateur de stockage des mots de passe et jetons OAuth via le trousseau du système d'exploitation.
- `kaap-provider-imap` : adaptateur IMAP/IDLE et SMTP.
- `kaap-provider-gmail` : adaptateur Gmail API (v0.2).
- `kaap-provider-graph` : adaptateur Microsoft Graph (v0.3).
- `kaap-notify` : adaptateur de notifications locales OS et client optionnel vers un relais sans contenu (v0.4+).
- `kaap-mcp` : adaptateur entrant exposant les cas d'usage permissionnés via MCP (v0.5).
- `apps/desktop` et `apps/mobile` : points d'entrée binaires assemblant l'interface Slint, le runtime Tokio et les adaptateurs.

```mermaid
flowchart TD
    UI["apps/desktop & apps/mobile (Slint UI)"]
    MCP["kaap-mcp (Adaptateur entrant v0.5)"]

    subgraph Core["Cœur applicatif"]
        APP["kaap-app (Cas d'usage & Ports)"]
        DOM["kaap-domain (Modèle pur & Règles métier)"]
        APP --> DOM
    end

    SQL["kaap-storage-sqlite (SQLite + FTS5)"]
    KEY["kaap-secrets-keyring (Trousseau OS)"]
    IMAP["kaap-provider-imap (IMAP / SMTP)"]
    GMAIL["kaap-provider-gmail (Gmail API)"]
    GRAPH["kaap-provider-graph (MS Graph)"]
    NOTIF["kaap-notify (Notifications OS & Relais)"]

    UI --> APP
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
    participant D as MailStore (SQLite)
    participant UI as Interface Slint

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
    participant UI as Interface Slint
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

### 3. Recherche locale

La recherche ne dépend pas du serveur distant par défaut : l'UI interroge `kaap-app`, qui traduit la requête en recherche structurée et plein texte sur `MailStore` (table virtuelle FTS5 avec filtres par compte, dossier, date et pièces jointes) et renvoie les résultats paginés.

## Modèle de threading et d'exécution Tokio

L'interface graphique Slint possède sa propre boucle événementielle sur le thread principal. Aucune opération bloquante (réseau, chiffrement lourd, SQLite) ne doit s'exécuter sur ce thread.

- **Thread principal (UI)** : gère uniquement le rendu Slint, les saisies utilisateur et l'affichage des modèles de vue.
- **Runtime Tokio multi-thread** : hébergé par le binaire d'application (`apps/desktop` ou `apps/mobile`), il exécute les tâches réseau (IMAP IDLE, clients HTTP/TLS, worker de la file sortante, rafraîchissement périodique).
- **Opérations SQLite** : les appels synchrones à SQLite (comme via `rusqlite`) sont isolés sur un pool ou un thread dédié via `tokio::task::spawn_blocking` (ou un acteur SQLite dédié sur un canal borné) pour éviter de bloquer les threads workers de Tokio et sérialiser proprement les écritures.
- **Pont UI <-> Cœur** : la communication est asynchrone et unidirectionnelle par messages typés. L'UI envoie des commandes sur un canal `tokio::sync::mpsc`; le cœur publie des événements ou des états projetés via un canal et déclenche un réveil non bloquant de la boucle UI (`slint::invoke_from_event_loop`).

## Gestion hors ligne et file d'actions en attente

La file `pending_actions` garantit qu'aucune intention utilisateur n'est perdue lors d'une coupure réseau ou d'une fermeture de l'application :

- **Persistance avant exécution** : chaque envoi ou modification d'état est écrit dans SQLite avant toute tentative réseau.
- **Idempotence et ordre** : chaque action porte un identifiant unique généré localement, un type, une charge utile sérialisée, un compteur de tentatives et une date d'éligibilité. Les mutations sur un même message respectent leur ordre de création.
- **Reprise sur erreur** : les erreurs réseau temporaires déclenchent un backoff exponentiel borné. Les erreurs d'authentification mettent l'action en pause et demandent une ré-authentification à l'utilisateur. Les erreurs permanentes (destinataire invalide, message déjà purgé côté serveur) passent l'action en état d'échec exploitable par l'utilisateur sans bloquer le reste de la file.

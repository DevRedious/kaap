# Périmètre produit et feuille de route

Ce document définit le découpage incrémental de KAAP, du MVP desktop jusqu'aux intégrations étendues, ainsi que ce que le projet refuse explicitement de couvrir.

## Feuille de route par jalons

### v0.1 : MVP desktop Linux (IMAP/SMTP mono-compte)

Objectif : prouver la chaîne complète de bout en bout sur un socle architectural propre, utilisable au quotidien pour un compte standard.

- Un seul compte configuré via IMAP (avec synchronisation incrémentale de base et IDLE si disponible) et envoi SMTP.
- Interface en Dioxus Native (Blitz + Vello) et lecture sûre des messages via `kaap-render` (assainissement HTML/CSS, normalisation Blitz, résolution `cid:` locale, blocage par défaut des images, CSS externes, polices web et pixels de suivi).
- Bandeau d'éléments distants bloqués avec action explicite « Afficher » (par message ou expéditeur) et cadres neutres conservant les dimensions et textes `alt`.
- Bascule en affichage texte brut et ouverture des liens dans le navigateur système après affichage de l'URL réelle.
- Recherche locale instantanée via SQLite FTS5 sur base chiffrée par SQLCipher.
- Envoi simple : rédaction, réponse et réponse à tous en texte brut, avec file d'envoi hors ligne persistante.
- Stockage des identifiants et de la clé SQLCipher dans le trousseau système Linux (`org.freedesktop.secrets` obligatoire en v0.1, erreur explicite s'il est absent).
- Application desktop ciblant Linux en priorité.

### v0.2 : Gmail API, OAuth 2.0, multi-comptes et coffre local optionnel

Objectif : introduire un premier fournisseur moderne par API et généraliser l'espace de travail unifié.

- Adaptateur Gmail s'appuyant sur Gmail API, OAuth 2.0 avec PKCE et synchronisation incrémentale via `historyId`.
- Gestion de plusieurs comptes simultanés (combinaison IMAP/SMTP et Gmail) dans des vues unifiées ou filtrées par compte.
- Renouvellement silencieux et sécurisé des jetons OAuth via le trousseau système.
- Ajout d'un coffre local optionnel activable explicitement par l'utilisateur sous Linux sans Secret Service, protégé par mot de passe maître (`Argon2id` + `XChaCha20-Poly1305`).

### v0.3 : Microsoft Graph

Objectif : couvrir les comptes professionnels Microsoft 365 et Outlook.com.

- Adaptateur Microsoft Graph avec OAuth 2.0 et synchronisation incrémentale via Delta Query.
- Alignement des dossiers, libellés et états de lecture sur le modèle de domaine commun.
- Support desktop étendu et stabilisé sur Linux, Windows et macOS.

### v0.4 : Mobile (Android et iOS)

Objectif : partager le cœur Rust sur mobile avec une ergonomie adaptée au tactile.

- Interfaces Android et iOS en Dioxus Native réutilisant les crates de domaine, de stockage, de rendu et de synchronisation.
- Synchronisation périodique locale adaptée aux contraintes d'énergie et d'arrière-plan mobiles (sans serveur relais).

### v0.5 : Couche de services locale et MCP

Objectif : ouvrir KAAP à des assistants ou scripts autorisés sans sacrifier la maîtrise des données.

- Exposition d'une API de services locale via MCP (Model Context Protocol).
- Permissions granulaires par compte, par dossier et par type d'action (lecture seule par défaut, validation explicite pour la création de brouillons ou l'envoi).
- Journal d'audit local de chaque requête traitée par le serveur MCP.

### v0.6 : Relais de notifications optionnel (proposé)

Objectif : permettre des notifications push rapides sur mobile sans compromettre la vie privée.

- Relais optionnel et auto-hébergeable envoyant uniquement des signaux de réveil sans aucun stockage des corps de mails, pièces jointes ni jetons durables (voir [ADR-0007](../adr/0007-optional-notification-relay.md)).

## Non-objectifs explicites

Pour éviter la dérive fonctionnelle et préserver la maintenabilité du cœur Rust, les éléments suivants sont exclus du périmètre :

- **Pas de client web ni de serveur webmail hébergé** : KAAP reste une application native installée sur les appareils de l'utilisateur.
- **Pas de stockage permanent des messages sur un serveur KAAP** : aucun miroir cloud, aucune indexation distante ni copie de sauvegarde hébergée des boîtes mail.
- **Pas de télémétrie ni de traceurs** : aucune collecte analytique d'usage, aucun rapport d'erreur envoyé sans action volontaire de l'utilisateur.
- **Pas de suite bureautique tout-en-un dans le MVP** : pas de calendrier, de gestionnaire de tâches avancé, de carnet d'adresses complet ni de messagerie instantanée en v0.1.
- **Pas de chiffrement PGP ou S/MIME dans les premières versions** : le chiffrement de bout en bout des messages pourra être évalué ultérieurement, une fois le socle stabilisé.
- **Pas de moteur d'édition Sieve côté serveur** : la gestion de règles complexes côté serveur fournisseur n'est pas un objectif initial.
- **Pas d'implémentation de serveur mail** : KAAP est un client (MUA) et ne remplace ni un serveur IMAP ni un relais SMTP (MTA).
- **Pas d'accès IA silencieux** : aucune analyse automatique des messages par un modèle distant ou local sans activation et autorisation explicite.

## Licence

Licence à décider avant la première release publique. La licence Royalty-Free de Slint n'est plus un sujet puisque Slint est écarté.

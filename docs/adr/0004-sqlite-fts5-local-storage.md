# 0004 : SQLite, FTS5 et SQLCipher pour le stockage local

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

KAAP est un client local-first : les comptes, dossiers, en-têtes, fils de discussion, corps de messages, curseurs de synchronisation et actions hors ligne doivent être stockés de façon transactionnelle sur l'appareil, avec une recherche plein texte rapide sans connexion réseau et un chiffrement complet des données au repos.

## Décision retenue

Utiliser **SQLite** avec **FTS5** et le chiffrement complet de la base par **SQLCipher** via la crate `rusqlite` (`0.44.0`, licence `MIT`), en activant la feature **`bundled-sqlcipher-vendored-openssl`** sur toutes les plateformes en v0.1 afin de garantir des builds reproductibles sans dépendre des versions d'OpenSSL système ni de SQLCipher préinstallé. À l'initialisation d'un profil, une clé aléatoire est générée par un CSPRNG et conservée dans le trousseau du système d'exploitation (voir [ADR-0006](0006-os-keyring-secret-storage.md)).

Ce choix sera réévalué ultérieurement pour le packaging **Flatpak** et les **paquets natifs de distributions Linux**, où le lien dynamique vers l'OpenSSL du runtime/système (`bundled-sqlcipher` sans OpenSSL vendored) peut être exigé par les politiques d'empaquetage.

Une solution de chiffrement applicatif ciblé (chiffrer uniquement les corps de messages et pièces jointes en Rust pur) est explicitement écartée : elle laisserait en clair sur disque l'index plein texte FTS5 (qui contient les mots des messages), ainsi que les sujets, expéditeurs et destinataires.

## Alternatives envisagées

### SQLite + FTS5 avec chiffrement applicatif ciblé (rejetée)
- **Avantages** : aucune dépendance C cryptographique supplémentaire ni contrainte de compilation OpenSSL sur mobile.
- **Inconvénients** : l'index FTS5 et les métadonnées restent lisibles en clair dans le fichier `.db`, annulant la protection au repos de l'essentiel du contenu des emails.

### redb (rejetée)
- **Avantages** : 100 % Rust pur (`MIT` / `Apache-2.0`), zéro dépendance C, ACID, compilation croisée simple.
- **Inconvénients** : aucun moteur de requête relationnelle ni index plein texte intégré ; nécessiterait un second moteur FTS (`tantivy`) difficile à synchroniser atomiquement avec les transactions.

### sled (rejetée)
- **Avantages** : 100 % Rust pur, modèle clé-valeur embarqué.
- **Inconvénients** : pas de requêtes relationnelles ni FTS5 natif, historique d'instabilité de format disque inacceptable pour des données utilisateur critiques.

## Conséquences

- Chiffrement transparent au repos de l'ensemble du fichier SQLite, y compris les tables virtuelles FTS5, les métadonnées et la file `pending_actions`.
- Les écritures et recherches synchrones `rusqlite` restent isolées sur un worker dédié ou via `tokio::task::spawn_blocking`.
- L'intégration de SQLCipher Community Edition (licence BSD-style avec attribution) et d'OpenSSL vendored impose d'afficher les mentions de licence correspondantes dans l'écran « À propos » lors de la distribution publique.

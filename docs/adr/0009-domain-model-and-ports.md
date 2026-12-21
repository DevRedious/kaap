# 0009 : Modèle du domaine et découpage des ports hexagonaux

- **Statut** : Accepté
- **Date** : 2026-12-21

## Contexte et problème

Pour implémenter la synchronisation incrémentale, la lecture de messages, la recherche locale et l'envoi ou les mutations hors ligne sans couplage réseau ou SQLite, `kaap-domain`, `kaap-provider` et `kaap-core` doivent fixer leurs frontières de données et leurs ports sortants avant l'arrivée des premiers adaptateurs (`kaap-provider-imap`, évolution de `kaap-store`). Plusieurs choix structurants se posent : représentation des dates dans un domaine sans dépendance lourde, frontière entre récupération réseau MIME et parsing HTML, testabilité du backoff et granularité des ports de persistance.

## Décision retenue

1. **`Timestamp` en `i64` (millisecondes Unix UTC) sans crate de date** : `kaap-domain` définit un newtype `Timestamp(i64)` validé non négatif (`>= 0`) et doté d'arithmétique contrôlée (`checked_add_millis`), en conservant ses dépendances strictement limitées à `thiserror` et `uuid`. Le formatage calendaire pour l'interface relève de `kaap-ui`.
2. **MIME brut (`Vec<u8>`) échangé entre `ProviderAdapter` et `kaap-render`** : `ProviderAdapter::fetch_message_raw` et `MailStore::{store_raw_message, load_raw_message}` manipulent les octets RFC 5322 / MIME bruts sans dépendre de `mail-parser`. Le parsing, la résolution `cid:`, l'assainissement et la normalisation restent entièrement isolés dans `kaap-render`.
3. **Port `Clock` injecté dans `kaap-core`** : `OutboxService` lit l'instant courant via le trait `Clock::now() -> Timestamp` au lieu d'appeler directement l'horloge système, permettant des tests unitaires déterministes du backoff exponentiel borné.
4. **Ports séparés `MailStore`, `OutboxStore` et `SearchIndex`** : les responsabilités de stockage relationnel (comptes, dossiers, résumés paginés, MIME brut, curseurs), de file d'attente transactionnelle (`pending_actions`) et d'index plein texte (`FTS5`) sont séparées en trois traits distincts dans `kaap-core`.

## Alternatives envisagées

### Intégrer `chrono` ou `time` dans `kaap-domain`
- **Avantages** : arithmétique calendaire, fuseaux horaires et formatage directement disponibles sur les entités du domaine.
- **Inconvénients** : ajoute des dépendances et leurs arbres transitifs dans le noyau pur, alors que le stockage SQLite, les calculs de backoff et l'ordre des messages n'exigent qu'un horodatage monotone Unix UTC et que l'UI seule formate les dates pour l'affichage.

### Parser le MIME dès `ProviderAdapter` ou `kaap-core`
- **Avantages** : le domaine pourrait manipuler directement des corps HTML ou texte extraits sans passer par `kaap-render`.
- **Inconvénients** : couplerait `kaap-provider` ou `kaap-core` à `mail-parser` et mêlerait extraction MIME, sécurité HTML et transport réseau, alors que la conservation du MIME brut garantit aussi la ré-interprétation fidèle après évolution du pipeline de rendu.

### Port unique monolithique `MailStore` regroupant outbox et recherche FTS5
- **Avantages** : un seul trait à injecter dans tous les services et moins de types de traits dans `kaap-core`.
- **Inconvénients** : oblige tout test ou doublure en mémoire à implémenter à la fois l'index plein texte, la file de reprise et le CRUD des dossiers, et fige la même implémentation si la recherche ou l'outbox évolue vers un index dédié.

## Conséquences

- `kaap-domain` reste strictement limité à `thiserror` et `uuid`, validé automatiquement par `xtask check-arch`.
- `OutboxService` et `SyncService` sont testables de bout en bout en mémoire et de manière instantanée grâce aux doublures de `MailStore`, `OutboxStore`, `Clock` et `ProviderAdapter` cantonnées dans `#[cfg(test)]`.
- En contrepartie, `kaap-store` implémente plusieurs traits sur `SqliteStore` (et la couche applicative coordonne `MailStore` et `SearchIndex` lors de l'indexation des nouveaux corps).

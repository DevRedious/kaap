# 0004 : SQLite et FTS5 pour le stockage local

- **Statut** : Proposé
- **Date** : 2026-12-20

## Contexte et problème

KAAP est un client local-first : les comptes, dossiers, en-têtes, fils de discussion, corps de messages, curseurs de synchronisation et actions hors ligne doivent être stockés de façon transactionnelle sur l'appareil, avec une recherche plein texte rapide sans connexion réseau. Il faut également statuer sur le chiffrement au repos de cette base.

## Décision retenue

Utiliser **SQLite** avec son module **FTS5** derrière le port `MailStore` (`kaap-storage-sqlite`). Le choix du chiffrement au repos reste **à valider** entre SQLCipher (chiffrement complet au niveau page) et un chiffrement applicatif ciblé en Rust pur.

## Alternatives envisagées

### SQLite + FTS5 (option retenue)
- **Avantages** : moteur embarqué ultra-éprouvé, transactions ACID strictes, schéma relationnel adapté aux fils/dossiers/flags, recherche plein texte FTS5 intégrée avec classement BM25, même fichier portable sur desktop et mobile.
- **Inconvénients** : nécessite d'isoler les écritures synchrones hors des threads async Tokio ; l'intégration avec SQLCipher introduit une dépendance C/OpenSSL plus lourde à compiler sur Android/iOS, tandis que le chiffrement applicatif complique l'indexation FTS5 si les données indexées restent en clair dans la table virtuelle.

### redb
- **Avantages** : 100 % Rust pur (licence MIT/Apache-2.0), zéro dépendance C, ACID, API clé-valeur simple et rapide, compilation croisée triviale.
- **Inconvénients** : aucun moteur de requête relationnelle ni index plein texte intégré ; il faudrait ajouter et maintenir manuellement un moteur FTS séparé (ex. `tantivy`), augmentant la complexité transactionnelle entre les deux stores et l'empreinte disque/RAM.

### sled
- **Avantages** : 100 % Rust pur, modèle clé-valeur embarqué.
- **Inconvénients** : pas de requêtes relationnelles ni FTS5 natif ; historique d'instabilité de format disque et statut de réécriture longue durée rendant le risque trop élevé pour des données utilisateur critiques.

## Conséquences

- Conception immédiate d'un schéma SQLite propre (mode WAL, clés étrangères activées, migrations versionnées) isolé derrière les traits de `kaap-app`.
- Le chiffrement au repos fait l'objet d'une validation dédiée avant la sortie de la v0.1 complète.

## Critères de validation

1. **SQLCipher vs chiffrement applicatif** : évaluer le coût de compilation croisée (Linux, Windows, macOS, Android, iOS) de SQLCipher face à une approche hybride (chiffrement Rust pur des corps/pièces jointes + décision claire sur les métadonnées et l'index FTS5).
2. **Gestion de la clé de base locale** : vérifier comment la clé est stockée dans le trousseau OS (ADR-0006) ou dérivée sans dégrader l'expérience de lancement ni bloquer la synchronisation en arrière-plan.
3. **Performance FTS5** : mesurer les temps d'indexation et de requête sur un volume représentatif (50 000 à 100 000 messages générés synthétiquement en benchmark).

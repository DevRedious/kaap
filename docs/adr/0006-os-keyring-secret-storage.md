# 0006 : Stockage des secrets dans le trousseau OS (crate `keyring`)

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

KAAP manipule des secrets critiques : mots de passe IMAP/SMTP, refresh tokens et access tokens OAuth 2.0, ainsi que la clé de chiffrement de la base SQLCipher locale ([ADR-0004](0004-sqlite-fts5-local-storage.md)). Stocker ces secrets en clair dans un fichier de configuration ou dans la base exposerait l'ensemble des comptes.

## Décision retenue

Déléguer la conservation des secrets au trousseau natif du système d'exploitation derrière le port `SecretStore` via l'écosystème **`keyring`** (`keyring-core` et backends natifs : Secret Service sous Linux, Keychain sous macOS et iOS, Credential Manager sous Windows, Android Keystore sous Android) :

- **En v0.1 (desktop Linux)** : un service compatible `org.freedesktop.secrets` (Secret Service, ex. GNOME Keyring ou KWallet) est obligatoire. S'il est absent ou verrouillé, KAAP refuse l'enregistrement des secrets et affiche un message d'erreur explicite guidant l'utilisateur.
- **En v0.2** : ajout d'un coffre chiffré local optionnel, à activer explicitement par l'utilisateur pour les environnements Linux dépourvus de Secret Service, protégé par un mot de passe maître (`Argon2id` + `XChaCha20-Poly1305`). `XChaCha20-Poly1305` est retenu pour son nonce de 192 bits, qui peut être tiré au hasard à chaque chiffrement sans risque pratique de collision.

## Alternatives envisagées

### Coffre chiffré obligatoire dès la v0.1 (rejetée)
- **Avantages** : fonctionne immédiatement sur les installations Linux minimales sans Secret Service.
- **Inconvénients** : impose la saisie d'un mot de passe maître à chaque lancement même sur un poste KDE/GNOME déjà déverrouillé et retarde le MVP v0.1.

### Stockage direct dans SQLite (rejetée)
- **Avantages** : sauvegarde dans un seul fichier.
- **Inconvénients** : même avec SQLCipher, la clé de la base doit rester isolée hors du fichier de base lui-même.

### Fichier de configuration ou variables d'environnement (rejetée)
- **Avantages** : simple pour des scripts CLI.
- **Inconvénients** : inadapté et vulnérable à la lecture accidentelle ou aux sauvegardes non chiffrées.

## Conséquences

- Les jetons OAuth, mots de passe et la clé SQLCipher bénéficient de l'isolation du trousseau OS sur les postes desktop standards dès la v0.1.
- La v0.2 débloque l'usage sur les configurations Linux sans daemon Secret Service sans affaiblir le comportement par défaut sécurisé.

# 0006 : Stockage des secrets dans le trousseau OS (crate `keyring`)

- **Statut** : Proposé
- **Date** : 2026-12-20

## Contexte et problème

KAAP manipule des secrets critiques : mots de passe IMAP/SMTP, refresh tokens et access tokens OAuth 2.0, et potentiellement une clé de chiffrement de la base locale. Stocker ces secrets en clair dans un fichier de configuration ou dans la base SQLite exposerait tous les comptes en cas de lecture d'un fichier applicatif ou d'une sauvegarde.

## Décision retenue

Déléguer la conservation des secrets au trousseau natif du système d'exploitation derrière le port `SecretStore` via l'écosystème **`keyring`** (`keyring` / `keyring-core` et ses backends natifs : Secret Service / KWallet sous Linux, Keychain sous macOS et iOS, Credential Manager sous Windows, Android Keystore sous Android).

## Alternatives envisagées

### Coffre chiffré géré par l'application (mot de passe maître)
- **Avantages** : comportement uniforme sur toutes les plateformes, fonctionne sur un système Linux minimal sans daemon Secret Service.
- **Inconvénients** : impose à l'utilisateur de saisir un mot de passe maître à chaque ouverture ou empêche la synchronisation en arrière-plan ; l'application doit gérer elle-même dérivation de clé (Argon2), format de coffre et rotation, avec un risque d'erreur cryptographique.

### Stockage direct dans SQLite (chiffré ou non)
- **Avantages** : simplicité d'implémentation, sauvegarde tout-en-un.
- **Inconvénients** : en clair, c'est inacceptable ; même chiffré via SQLCipher, il faudrait toujours stocker ou saisir la clé de la base quelque part, déplaçant le problème sans l'isoler au niveau OS.

### Fichier de configuration ou variables d'environnement
- **Avantages** : trivial en CLI.
- **Inconvénients** : inadapté à une application graphique multi-comptes grand public et dangereux face au vol de fichiers locaux ou aux sauvegardes non chiffrées.

## Conséquences

- Les jetons et mots de passe bénéficient du verrouillage de session et des mécanismes matériels ou système de chaque OS (Keychain, Keystore, TPM/Credential Manager).
- Sous Linux, dépendance à la présence d'un service compatible `org.freedesktop.secrets` (GNOME Keyring, KWallet ou KeePassXC activé) ou choix d'un backend de repli documenté.

## Critères de validation

1. **Linux KDE Wayland** : vérifier la fiabilité de `keyring` avec KWallet et Secret Service (taille maximale des jetons OAuth JSON, comportement si le portefeuille est verrouillé).
2. **Mobile** : valider l'intégration effective de `android-native-keyring-store` (Android Keystore) et `apple-native-keyring-store` (iOS Keychain) avec les contraintes de sandbox et de réveil en arrière-plan.
3. **Cas limites Linux sans daemon** : définir la conduite à tenir claire (refus explicite ou coffre chiffré de repli optionnel) si aucun daemon Secret Service n'est disponible.

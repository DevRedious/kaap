# 0013 : Code de récupération hors ligne et format du fichier `recovery.key`

- **Statut** : Accepté
- **Date** : 2026-12-28

## Contexte et problème

La clé maître SQLCipher d'un profil KAAP vit uniquement dans le trousseau du système ([ADR-0006](0006-os-keyring-secret-storage.md)). Si ce trousseau est perdu (réinstallation du système, profil utilisateur supprimé, trousseau réinitialisé), la base locale reste sur le disque mais devient indéchiffrable. KAAP refuse alors d'ouvrir ou de régénérer quoi que ce soit (`StoreError::MasterKeyMissing`).

L'[ADR-0012](0012-account-security-model.md) (règle A.2) pose le principe d'un code de récupération hors ligne, sans aucun serveur. Il reste à fixer le format du code, celui du fichier qui scelle la clé maître, les paramètres de dérivation et les garanties de la restauration.

## Décision retenue

Le module `recovery` de `kaap-store` porte toute la logique. `kaap-cli` fournit le parcours en ligne de commande. L'écran correspondant dans `kaap-ui` reste à faire.

### Code de récupération

- 160 bits tirés du générateur cryptographique (`rand::rng()`, c'est-à-dire `ThreadRng`, initialisé depuis le système).
- Encodage Base32 Crockford : 32 caractères, affichés en 8 groupes de 4 séparés par des tirets.
- Saisie tolérante : la casse, les espaces et les tirets sont ignorés, `O` est lu `0`, `I` et `L` sont lus `1`. Tout autre caractère hors alphabet, ou une longueur différente de 32, est refusé (`RecoveryError::InvalidCodeFormat`).
- La forme canonique (32 caractères ASCII en majuscules) sert de mot de passe à la dérivation.
- Le type `RecoveryCode` n'est pas clonable, son affichage `Debug` est masqué et sa mémoire est effacée à la libération. Le code n'apparaît dans aucune erreur ni aucun journal.

### Dérivation et chiffrement

- Dérivation : `Argon2id` version 1.3, 64 Mio de mémoire, 3 passes, parallélisme 1, sel aléatoire de 16 octets, clé de 32 octets. Elle s'exécute dans `tokio::task::spawn_blocking`.
- Chiffrement de la clé maître : `XChaCha20-Poly1305`, nonce aléatoire de 24 octets, tout l'en-tête passé en données associées (AAD).
- La clé maître est la valeur binaire de 32 octets. Le trousseau la conserve en hexadécimal minuscule (64 caractères) : seule cette forme, celle que KAAP génère, est acceptée (`RecoveryError::UnsupportedMasterKey` sinon).
- La clé dérivée et la clé maître sont tenues dans des tampons effacés à la libération.

### Format du fichier `recovery.key`

Le fichier est placé à côté de la base (`kaap.db`). Il fait exactement 112 octets. Les entiers sont en petit-boutiste.

| Décalage | Taille | Champ |
|---|---|---|
| 0 | 8 | identifiant `KAAPRKEY` |
| 8 | 1 | version du format (`1`) |
| 9 | 1 | identifiant de dérivation (`1` : Argon2id v1.3) |
| 10 | 1 | identifiant de chiffrement (`1` : XChaCha20-Poly1305) |
| 11 | 1 | réservé (`0`) |
| 12 | 4 | mémoire Argon2id en Kio |
| 16 | 4 | nombre de passes Argon2id |
| 20 | 4 | parallélisme Argon2id |
| 24 | 16 | sel |
| 40 | 24 | nonce |
| 64 | 32 | clé maître chiffrée |
| 96 | 16 | étiquette d'authentification Poly1305 |

Les 64 premiers octets forment l'en-tête authentifié.

### Lecture défensive

Avant toute dérivation et sans aucune allocation dépendant du contenu, la lecture refuse :

- une taille de fichier différente de 112 octets (`MalformedFile`), vérifiée sur les métadonnées puis à la lecture, dans un tampon fixe ;
- un identifiant, un algorithme ou un octet réservé inattendu (`MalformedFile`) ;
- une version inconnue (`UnsupportedVersion`) ;
- des paramètres Argon2id hors bornes (`ParamsOutOfBounds`) : mémoire de 8 Mio à 1 Gio, 1 à 16 passes, parallélisme de 1 à 8.

Un mauvais code et un fichier altéré (paramètres modifiés dans les bornes, sel, nonce, données chiffrées ou étiquette) donnent la même erreur, `InvalidCodeOrFile`.

### Écriture

Écriture atomique : fichier temporaire créé dans le même dossier, `fsync`, renommage, puis `fsync` du dossier sous Unix. Le fichier est créé avec les permissions `0600` sous Unix. Sous Windows, il hérite des droits du dossier de profil de l'utilisateur.

La création exige un profil existant dont la clé maître est dans le trousseau et ouvre réellement la base. Si `recovery.key` existe déjà, le remplacement doit être demandé explicitement (`--replace`).

### Restauration

La restauration n'est possible que si la base et `recovery.key` existent et que la clé maître est absente du trousseau. Une clé présente n'est jamais écrasée (`MasterKeyPresent`).

La clé déchiffrée n'est écrite dans le trousseau qu'après avoir ouvert la base en lecture seule et y avoir trouvé le schéma KAAP (`PRAGMA user_version` et table `accounts`). Cette vérification écarte un fichier `recovery.key` venant d'un autre profil (`KeyDoesNotOpenDatabase`) et un fichier de base vide, qui accepterait n'importe quelle clé. Une connexion en lecture seule ne crée jamais de base. En cas d'échec, ni le trousseau ni les fichiers ne sont modifiés.

### Parcours dans `kaap-cli`

- `kaap-cli recovery create [--replace]` : affiche le code une seule fois, demande de ressaisir deux groupes tirés au hasard (trois essais par groupe), puis écrit `recovery.key` seulement après cette confirmation. Une fois le fichier écrit, la commande conseille d'effacer l'écran et l'historique du terminal, où le code reste visible.
- `kaap-cli recovery restore` : le code est saisi de façon masquée, jamais en argument de commande.
- `kaap-cli account add` propose le même parcours après l'ajout du premier compte d'un profil. En cas de refus ou d'abandon, le profil reste utilisable et un avertissement indique la commande à lancer plus tard.
- Le code n'est jamais affiché si l'entrée ou la sortie standard n'est pas un terminal.

### Ancien fichier `recovery.key` resté à côté d'une nouvelle base

Le fichier et la base ne fonctionnent qu'en paire. Si l'utilisateur déplace ou supprime une base dont la clé est perdue, puis crée un nouveau profil au même endroit, l'ancien `recovery.key` peut rester sur place : il ne correspond pas à la nouvelle base, mais il reste le seul moyen de rouvrir l'ancienne.

KAAP ne peut pas savoir à quelle base appartient un fichier sans le code. Il ne supprime et ne remplace donc jamais ce fichier de lui-même :

- le message de `MasterKeyMissing` conseille de déplacer la base avec son `recovery.key`, et de déplacer plutôt que de supprimer ;
- après l'ajout du premier compte, si un `recovery.key` est déjà présent, `kaap-cli account add` ne propose pas de nouveau code et n'écrit rien. Il affiche un avertissement : le fichier peut venir d'une ancienne base, il faut le ranger avec elle, puis lancer `kaap-cli recovery create` ;
- sans `--replace`, `recovery create` refuse d'écrire et prévient que le remplacement rendrait l'ancienne base irrécupérable si le fichier lui appartenait ;
- une restauration tentée avec cet ancien fichier échoue sans rien modifier (`KeyDoesNotOpenDatabase`), puisque la clé déchiffrée n'ouvre pas la nouvelle base.

## Alternatives envisagées

### Phrase mnémonique de type BIP39
- **Avantages** : mots plus faciles à recopier et à relire qu'une suite de caractères, somme de contrôle intégrée.
- **Inconvénients** : liste de 2048 mots à embarquer et à maintenir, en anglais par défaut, pour un gain faible sur un code de 32 caractères saisi une fois. Le Base32 Crockford évite déjà les confusions courantes (`O` et `0`, `I`, `L` et `1`).

### Chiffrer directement avec le code, sans dérivation coûteuse
- **Avantages** : plus simple, restauration instantanée, 160 bits d'entropie suffisent en théorie.
- **Inconvénients** : aucune marge si le format du code évolue un jour vers une saisie plus courte, et incohérence avec le coffre local de l'[ADR-0006](0006-os-keyring-secret-storage.md), qui repose sur `Argon2id`. Le coût (64 Mio et quelques instants de calcul) n'est payé qu'à la création et à la restauration.

### `scrypt` ou `PBKDF2` pour la dérivation
- **Avantages** : algorithmes anciens et très répandus.
- **Inconvénients** : `PBKDF2` ne résiste pas aux attaques sur GPU, `scrypt` est moins souple à paramétrer. `Argon2id` est la recommandation actuelle et la crate RustCrypto `argon2` reste en Rust pur.

### Stocker la clé scellée dans la base ou dans le trousseau
- **Avantages** : un fichier de moins à gérer.
- **Inconvénients** : dans la base, la clé scellée ne serait lisible qu'avec la clé qu'elle doit rendre. Dans le trousseau, elle disparaîtrait avec lui, ce qui est précisément le cas à couvrir.

### Format extensible (JSON, CBOR, champs de longueur variable)
- **Avantages** : évolutions sans nouvelle version de format.
- **Inconvénients** : surface d'analyse plus large sur un fichier que l'attaquant peut forger. Un format de taille fixe se valide entièrement avant toute allocation, et l'octet de version suffit pour évoluer.

### Lier le fichier à sa base par un identifiant en clair
- **Avantages** : KAAP pourrait détecter sans le code qu'un `recovery.key` appartient à une autre base, et le dire avec certitude.
- **Inconvénients** : il faudrait un identifiant lisible sans la clé, donc stocké hors de la base chiffrée, dans un fichier de plus à garder cohérent. L'avertissement systématique et le refus d'écraser couvrent le risque sans changer le format.

### Faire tourner la clé maître à chaque `--replace`
- **Avantages** : une ancienne copie de `recovery.key` deviendrait inutile.
- **Inconvénients** : il faudrait rechiffrer toute la base (`PRAGMA rekey`), opération longue et risquée en cas d'interruption. Reporté : la limite est documentée dans le modèle de menaces.

## Conséquences

- La perte du trousseau n'entraîne plus la perte des données locales, sans qu'aucun serveur ne détienne de clé.
- Quiconque détient à la fois le code, `recovery.key` et la base peut la déchiffrer. Le code doit être conservé hors de l'appareil.
- Remplacer `recovery.key` n'invalide pas ses anciennes copies : avec l'ancien code, une ancienne copie ouvre toujours la base tant que la clé maître n'a pas changé (voir [THREAT_MODEL.md](../security/THREAT_MODEL.md), menace 8).
- Chaque création ou restauration mobilise 64 Mio de mémoire le temps de la dérivation.
- Deux dépendances RustCrypto s'ajoutent à `kaap-store` : `argon2` et `chacha20poly1305` (voir [DEPENDENCIES.md](../architecture/DEPENDENCIES.md)).
- Un ancien `recovery.key` n'est jamais supprimé ni remplacé automatiquement. C'est à l'utilisateur de le ranger avec la base à laquelle il appartient.
- Le code reste visible dans le terminal après la création. KAAP conseille d'effacer l'écran et l'historique, sans pouvoir le garantir.
- Restent à faire : l'écran de création et de restauration dans `kaap-ui` ([#16](https://github.com/DevRedious/kaap/issues/16)) et, si le besoin se confirme, la rotation de la clé maître.

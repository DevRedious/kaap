# Modèle de menaces (Threat Model)

Ce document recense les actifs critiques manipulés par KAAP, les principaux scénarios de menace et les contre-mesures retenues dès la conception.

## Actifs à protéger

| Actif | Sensibilité | Emplacement cible |
|---|---|---|
| Mots de passe IMAP/SMTP et jetons OAuth 2.0 (access et refresh) | Critique | Trousseau OS (`keyring`) ou coffre chiffré optionnel en v0.2 |
| Base locale des messages, brouillons et index FTS5 | Élevée | Disque local chiffré par SQLCipher ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)) |
| Pièces jointes téléchargées ou mises en cache | Élevée | Stockage applicatif local isolé |
| Clé aléatoire de déverrouillage SQLCipher | Critique | Trousseau OS ([ADR-0006](../adr/0006-os-keyring-secret-storage.md)) |
| Intégrité des actions sortantes (envoi, suppression, déplacement) | Élevée | File `pending_actions` et couche applicative |
| Vie privée réseau (IP, horaires d'ouverture de mails) | Moyenne à élevée | Trafic réseau sortant contrôlé par `LocalOnlyNetProvider` |

## Menaces identifiées et mesures

### 1. Vol de jetons, mots de passe et clé de base locale

**Scénario** : exfiltration d'un refresh token OAuth, d'un mot de passe ou de la clé SQLCipher via la lecture de la base locale, d'un fichier de configuration, des journaux applicatifs ou d'une capture d'écran de diagnostic.

**Mesures** :
- Stockage exclusif des secrets et de la clé SQLCipher dans le trousseau natif du système d'exploitation via `kaap-secrets-keyring` (voir [ADR-0006](../adr/0006-os-keyring-secret-storage.md)), avec obligation de Secret Service sous Linux en v0.1 et coffre local optionnel `Argon2id` + `XChaCha20-Poly1305` en v0.2.
- Interdiction formelle d'écrire des jetons, mots de passe ou en-têtes `Authorization` dans SQLite, dans les fichiers de configuration en clair ou dans les logs.
- Utilisation du flux OAuth 2.0 avec PKCE sur desktop et mobile, sans secret client embarqué lorsque le fournisseur le permet, et demande de scopes minimaux.
- Révocation explicite des jetons côté fournisseur lors de la suppression d'un compte quand l'API le supporte.

### 2. HTML malveillant, CSS dangereux et pièces jointes piégées

**Scénario** : un email reçu contient du HTML, du CSS ou une pièce jointe visant à exécuter du JavaScript, soumettre un formulaire, charger une ressource externe ou exploiter un parseur.

**Mesures** :
- Considérer tout contenu d'email et toute pièce jointe comme une entrée hostile et non fiable.
- Exclusion complète de tout moteur JavaScript (le crate `blitz-vibey-script` n'est pas compilé ni activé dans KAAP).
- Assainissement strict dans `kaap-render` ([ADR-0008](../adr/0008-html-mail-rendering-pipeline.md)) : `ammonia` pour le DOM et `style="..."` (`filter_style_properties`), complété par un filtrage dédié du contenu `<style>` supprimant `@import` et toute `url(...)` distante. Suppression des balises `<script>`, `<iframe>`, `<object>`, `<embed>`, `<form>` et des gestionnaires `on*`.
- Utilisation exclusive de `HtmlDocument::from_html` (jamais `from_markup`) et possibilité de basculer instantanément vers la vue texte brut.
- Validation défensive des parseurs MIME (`mail-parser`) et limites de taille/profondeur.
- Ouverture des pièces jointes uniquement sur action explicite, dans un répertoire temporaire non exécutable, avec alerte sur les extensions à risque.

### 3. Pixels de suivi, polices web et liens trompeurs

**Scénario** : à la simple ouverture d'un message, une image distante de 1x1 pixel, une feuille de style externe, une police web (`@font-face`) ou un préchargement révèle au serveur tiers l'adresse IP, l'heure de lecture et l'environnement client ; ou un lien masque une destination frauduleuse sous un texte rassurant ou des caractères homographes.

**Mesures** :
- Blocage par défaut de toute requête réseau (`http://`, `https://`, `file://`) par `LocalOnlyNetProvider` dans `kaap-render` : images distantes, CSS externes, polices web et pixels de suivi sont bloqués avant toute sortie réseau. Seules les `data:` URI (issues des pièces `cid:` résolues localement) sont servies.
- Chaque image bloquée conserve ses dimensions et affiche un cadre neutre avec son texte `alt`, accompagné d'un bandeau indiquant le nombre d'éléments bloqués et proposant l'action explicite « Afficher » (ponctuelle ou par expéditeur approuvé).
- Désactivation de tout préchargement automatique de liens.
- Ouverture des liens uniquement dans le navigateur système après affichage explicite de l'URL cible réelle et alerte en cas de divergence texte/cible ou d'URL homographe (punycode).

### 4. Accès abusif ou détourné via le serveur MCP (v0.5)

**Scénario** : un client IA ou un outil connecté via MCP tente de lire des comptes non autorisés, d'envoyer des messages à l'insu de l'utilisateur ou de subir une injection de prompt dissimulée dans le corps d'un mail reçu (indirect prompt injection) déclenchant une exfiltration de données ou une action destructive.

**Mesures** :
- Serveur MCP désactivé par défaut et activable explicitement par l'utilisateur.
- Contrôle d'accès granulaire par compte, par dossier et par capacité (lecture, création de brouillon, recherche).
- Séparation stricte entre opérations de lecture et effets de bord irréversibles : l'envoi d'un mail ou la suppression définitive ne peuvent pas s'exécuter silencieusement sans validation humaine explicite (le mode brouillon est privilégié).
- Transport local uniquement (stdio ou socket locale authentifiée), jamais exposé sur le réseau.
- Journalisation locale consultable de tous les appels MCP et des données consultées.

### 5. Compromission locale et transport réseau

**Scénario** : interception du trafic IMAP/SMTP/HTTPS sur un réseau public ou lecture directe des fichiers locaux sur un poste partagé ou volé.

**Mesures** :
- Connexions chiffrées obligatoires (TLS 1.2/1.3 avec validation stricte des certificats système, pas de contournement ni de rétrogradation en clair non autorisée).
- Chiffrement complet au repos de la base SQLite et de l'index FTS5 via **SQLCipher** ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)).
- Isolation des fichiers applicatifs dans les répertoires standard XDG / système avec permissions restrictives.

### 6. Session locale oubliée ou partagée

**Scénario** : KAAP reste ouvert sur un poste déverrouillé, prêté ou partagé entre plusieurs personnes. Un tiers présent devant l'écran lit les messages, déclenche une réinitialisation de mot de passe sur un service tiers et en récupère le lien dans la boîte de réception.

**Mesures** ([ADR-0012](../adr/0012-account-security-model.md), règles A.3 à A.5) :
- Verrouillage optionnel de l'application à l'ouverture et après inactivité, déverrouillé par passkey ou biométrie du système.
- Limite assumée : ce verrouillage est une barrière d'interface, pas une protection cryptographique. Un processus exécuté dans la session de l'utilisateur peut lire le trousseau, donc la clé SQLCipher. La protection contre un logiciel malveillant local repose sur le système (verrouillage de session, comptes séparés, chiffrement du disque).
- Écran « Comptes connectés » avec révocation en un clic, qui supprime le compte et tous ses secrets du trousseau.
- Journal local des synchronisations, sans contenu de message, pour repérer une activité inattendue.

### 7. Mails sensibles affichés ou indexés

**Scénario** : un message de réinitialisation de mot de passe, un code de connexion ou une alerte de changement d'adresse de récupération apparaît dans la liste, dans un aperçu ou dans les résultats de recherche FTS5. Une personne qui regarde l'écran, une capture d'écran ou une copie de la base déchiffrée expose ces contenus, qui ouvrent l'accès à d'autres comptes.

**Mesures** ([ADR-0012](../adr/0012-account-security-model.md), règle A.7) :
- Détection 100 % locale des messages sensibles : `kaap-domain` porte le type du marqueur, les règles vivent dans `kaap-core`. Aucun contenu ne quitte la machine pour cette analyse.
- Mise en évidence de ces messages dans la liste et dans la vue de lecture, pour que l'utilisateur repère une demande qu'il n'a pas faite.
- L'index FTS5 contient le texte de ces messages : il reste chiffré au repos par SQLCipher ([ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)), et ni les journaux applicatifs ni le journal des synchronisations ne reprennent de sujet, d'expéditeur ou de corps.
- Limite assumée : une fois l'application déverrouillée, ces messages sont lisibles comme les autres. Le marqueur signale, il ne masque pas.

### 8. Récupération hors ligne : vol ou perte du code

**Scénario** : le code de récupération est photographié, copié dans un gestionnaire de notes synchronisé ou retrouvé sur papier par un tiers, qui obtient aussi le fichier `recovery.key` et la base (poste volé, sauvegarde non chiffrée). À l'inverse, l'utilisateur perd son code puis son trousseau OS (réinstallation, profil supprimé).

**Mesures** ([ADR-0012](../adr/0012-account-security-model.md), règle A.2, et [ADR-0013](../adr/0013-offline-recovery-key-file.md)) :
- Le code est généré par le générateur aléatoire cryptographique du système (160 bits, 32 caractères en Base32 Crockford), affiché une seule fois et jamais stocké en clair. Il n'est jamais affiché hors d'un terminal ni accepté en argument de commande.
- `Argon2id` renchérit chaque essai mais ne sauve pas un code faible : c'est l'entropie du code qui rend la recherche hors ligne impraticable.
- Le fichier `recovery.key` ne contient que la clé maître chiffrée par `XChaCha20-Poly1305`, avec une clé dérivée du code par `Argon2id` : sans le code, il ne révèle rien, et la dérivation coûteuse freine une attaque par force brute.
- Le code seul ne suffit pas : il faut aussi `recovery.key` et la base. L'utilisateur est invité à conserver le code hors de l'appareil.
- Si le fichier de base existe mais que la clé est absente du trousseau, KAAP refuse de régénérer une clé (`StoreError::MasterKeyMissing`) et n'écrase rien.
- Aucune copie de la clé ni du code sur un serveur, aucune récupération en ligne.
- Tout l'en-tête de `recovery.key` (version, paramètres de dérivation, sel, nonce) est authentifié. Un fichier altéré et un mauvais code donnent la même erreur, et les paramètres hors bornes sont refusés avant toute dérivation.
- La clé restaurée n'est écrite dans le trousseau qu'après avoir ouvert la base en lecture seule. Une clé déjà présente n'est jamais écrasée, et un échec ne modifie ni le trousseau ni les fichiers.
- Limite assumée : remplacer le fichier (`kaap-cli recovery create --replace`) n'invalide pas une ancienne copie de `recovery.key` (sauvegarde, copie sur un autre support). Avec l'ancien code, cette copie ouvre toujours la base tant que la clé maître n'a pas changé. Si un ancien code a pu fuiter, il faut détruire toutes les anciennes copies du fichier. La rotation de la clé maître n'est pas encore proposée.
- Limite assumée : la perte simultanée du trousseau et du code rend les données locales irrécupérables. Les messages restent disponibles chez le fournisseur et peuvent être resynchronisés dans un nouveau profil.

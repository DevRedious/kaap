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
- Stockage exclusif des secrets et de la clé SQLCipher dans le trousseau natif du système d'exploitation via `kaap-secrets-keyring` (voir [ADR-0006](../adr/0006-os-keyring-secret-storage.md)), avec obligation de Secret Service sous Linux en v0.1 et coffre local optionnel `Argon2id` + `ChaCha20-Poly1305` en v0.2.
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

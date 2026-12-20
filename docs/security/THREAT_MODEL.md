# Modèle de menaces (Threat Model)

Ce document recense les actifs critiques manipulés par KAAP, les principaux scénarios de menace et les contre-mesures retenues dès la conception.

## Actifs à protéger

| Actif | Sensibilité | Emplacement cible |
|---|---|---|
| Mots de passe IMAP/SMTP et jetons OAuth 2.0 (access et refresh) | Critique | Trousseau du système d'exploitation |
| Base locale des messages, brouillons et index FTS5 | Élevée | Disque local de l'appareil (chiffrement à trancher dans ADR-0004) |
| Pièces jointes téléchargées ou mises en cache | Élevée | Stockage applicatif local isolé |
| Clés de chiffrement locales éventuelles | Critique | Trousseau OS / dérivation sécurisée |
| Intégrité des actions sortantes (envoi, suppression, déplacement) | Élevée | File `pending_actions` et couche applicative |
| Vie privée réseau (IP, horaires d'ouverture de mails) | Moyenne à élevée | Trafic réseau sortant |

## Menaces identifiées et mesures

### 1. Vol de jetons et de mots de passe

**Scénario** : exfiltration d'un refresh token OAuth ou d'un mot de passe applicatif via la lecture de la base SQLite, d'un fichier de configuration, des journaux applicatifs ou d'une capture d'écran de diagnostic.

**Mesures** :
- Stockage exclusif des secrets dans le trousseau natif du système d'exploitation via `kaap-secrets-keyring` (voir [ADR-0006](../adr/0006-os-keyring-secret-storage.md)).
- Interdiction formelle d'écrire des jetons, mots de passe ou en-têtes `Authorization` dans SQLite, dans les fichiers de configuration en clair ou dans les logs.
- Utilisation du flux OAuth 2.0 avec PKCE sur desktop et mobile, sans secret client embarqué lorsque le fournisseur le permet, et demande de scopes minimaux.
- Révocation explicite des jetons côté fournisseur lors de la suppression d'un compte quand l'API le supporte.

### 2. HTML malveillant et pièces jointes piégées

**Scénario** : un email reçu contient du HTML ou une pièce jointe visant à exécuter du code (XSS dans une vue web), détourner la mise en page (UI redressing), déclencher des requêtes réseau involontaires ou exploiter le parseur MIME.

**Mesures** :
- Considérer tout contenu d'email et toute pièce jointe comme une entrée hostile et non fiable.
- Aucune exécution de JavaScript, aucun chargement de `<script>`, `<iframe>`, `<object>`, `<embed>` ou formulaire HTML actif.
- Assainissement strict du HTML par liste blanche de balises et d'attributs sûrs avant rendu, avec possibilité de basculer instantanément en affichage texte brut.
- Si un moteur de rendu HTML isolé ou une WebView est utilisé après évaluation de Slint (ADR-0002), application d'une Content Security Policy stricte bloquant tout script et toute requête externe par défaut.
- Validation défensive des parseurs MIME et limites de taille/profondeur pour éviter les dénis de service par bombes de décompression ou récursion.
- Ouverture des pièces jointes uniquement sur action explicite, dans un répertoire temporaire non exécutable, avec alerte sur les extensions à risque.

### 3. Pixels de suivi et fuites de métadonnées réseau

**Scénario** : à la simple ouverture d'un message, une image distante de 1x1 pixel, une feuille de style externe ou un préchargement DNS révèle au serveur de l'expéditeur l'adresse IP, l'heure de lecture et l'environnement client de l'utilisateur.

**Mesures** :
- Blocage par défaut de toute ressource distante (images, CSS, polices, médias, préchargement) lors de l'affichage d'un message.
- Chargement des images distantes uniquement après consentement explicite de l'utilisateur (ponctuel sur le message ou mémorisé pour un expéditeur donné).
- Désactivation de tout préchargement automatique de liens.
- Avertissement visible avant ouverture d'un lien lorsque le texte affiché diverge de l'URL cible réelle ou utilise des caractères homographes (punycode).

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
- Stratégie de chiffrement au repos de la base locale à arrêter avant la v0.1 complète (voir [ADR-0004](../adr/0004-sqlite-fts5-local-storage.md)).
- Isolation des fichiers applicatifs dans les répertoires standard XDG / système avec permissions restrictives.

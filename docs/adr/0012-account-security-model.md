# 0012 : Modèle de sécurité des comptes et des accès (client et futur service)

- **Statut** : Accepté
- **Date** : 2026-12-21

## Contexte et problème

Une boîte aux lettres centralise aujourd'hui les liens de réinitialisation de mot de passe, les alertes bancaires, les codes de connexion et les notifications critiques de la plupart des services tiers. Lorsqu'un compte mail est compromis ou simplement déverrouillé sans garde-fou, il devient de fait une **« clé maîtresse »** donnant accès à l'ensemble de l'identité numérique de l'utilisateur.

Ce risque se pose sur deux plans pour KAAP :

1. **Côté client local dès aujourd'hui** : KAAP conserve des identifiants multi-comptes (IMAP/SMTP en v0.1, puis OAuth 2.0 Gmail et Microsoft Graph en v0.2/v0.3) et une base SQLCipher chiffrée sur l'appareil ([ADR-0004](0004-sqlite-fts5-local-storage.md), [ADR-0006](0006-os-keyring-secret-storage.md), [ADR-0011](0011-imap-adapter-and-dev-cli.md)). Une session locale oubliée, un secret mal effacé en mémoire, un mode de récupération naïf ou l'absence de visibilité sur les accès fragiliserait tous les comptes rattachés.
2. **Côté futur service KAAP** : tout composant serveur optionnel (tel que le relais de notifications [ADR-0007](0007-optional-notification-relay.md) ou un futur service KAAP authentifié) ne doit jamais reproduire les faiblesses classiques des webmails grand public (mot de passe unique, SMS de secours, récupération circulaire par e-mail ou sessions opaques).

KAAP ne doit jamais devenir une « clé maîtresse » vulnérable comme une boîte Gmail classique.

## Décision retenue

KAAP adopte un modèle de sécurité explicite structuré en deux volets : les règles applicables dès maintenant dans le **client KAAP**, et les principes non négociables imposés à tout **futur service KAAP**.

### A. Client KAAP (applicable dès maintenant)

1. **Aucun secret en clair et protection mémoire** :
   - Les mots de passe, jetons OAuth et la clé maître SQLCipher sont stockés exclusivement dans le trousseau du système d'exploitation (`kaap-secrets` via `keyring`, [ADR-0006](0006-os-keyring-secret-storage.md)), jamais dans la base SQLite ni dans des fichiers de configuration.
   - En mémoire vive, les clés de base et valeurs issues de `SecretStore` sont encapsulées dans des types non clonables (`SecretString` de `secrecy` / `zeroize`) dont l'affichage `Debug` est masqué et dont les tampons sont effacés à la libération (voir [ADR-0004](0004-sqlite-fts5-local-storage.md)).
2. **Aucune récupération en ligne de la base locale** :
   - La clé maître SQLCipher réside uniquement dans le trousseau OS. Si le fichier de base existe déjà alors que la clé est absente du trousseau, KAAP refuse d'écraser ou de régénérer la clé et retourne `StoreError::MasterKeyMissing`.
   - À l'initialisation d'un nouveau profil, un **code de récupération hors ligne** dérivé pour déverrouiller ou rechiffrer la clé maître locale est généré une seule fois et affiché à l'utilisateur afin qu'il le conserve hors ligne (à implémenter). Aucun serveur KAAP ni aucune procédure en ligne ne détient de copie de cette clé.
3. **Verrouillage optionnel de l'application** :
   - L'utilisateur peut activer un verrouillage local à l'ouverture ou après inactivité, déverrouillé par **passkey** ou **biométrie du système** (Windows Hello, Touch ID / Keychain, PAM/fprintd/Secret Service ou polkit sous Linux, biométrie native sur Android/iOS).
4. **Écran « Comptes connectés »** :
   - Liste l'ensemble des comptes configurés (fournisseur, adresse, serveur, état d'authentification) et la date de dernière synchronisation.
   - Propose une **révocation en un clic** qui déconnecte le compte, révoque le jeton côté fournisseur lorsque le protocole le permet, et supprime localement le compte, sa configuration et tous ses secrets dans le trousseau OS.
5. **Journal local des synchronisations** :
   - Enregistre localement chaque tentative de synchronisation : horodatage, compte concerné, serveur ou point de terminaison contacté, et résultat (succès, échec réseau, échec d'authentification).
   - Ce journal ne contient **aucun contenu de message** (ni sujet, ni expéditeur, ni corps) et reste consultable par l'utilisateur pour auditer l'activité réelle du client.
6. **Jamais de SMS et transition OAuth 2.0** :
   - KAAP n'utilise et n'accepte jamais le SMS comme facteur d'authentification ou de validation.
   - Les comptes Gmail (v0.2) et Microsoft (v0.3) basculeront vers **OAuth 2.0 avec PKCE** et périmètres (scopes) minimaux. Les mots de passe d'application en IMAP restent tolérés uniquement comme solution de développement en v0.1.
7. **Détection locale des mails sensibles** :
   - Les messages à enjeu critique pour la sécurité des comptes tiers (demande de réinitialisation de mot de passe, alerte de nouvelle connexion, modification d'adresse ou de moyen de récupération, changement de facteurs MFA) sont identifiés et mis en évidence visuellement dans l'interface.
   - Cette analyse est **100 % locale** sur les en-têtes et le texte déjà téléchargés sur l'appareil (règles déterministes ou futur classifieur local optionnel, jamais de télémétrie ni d'envoi vers un serveur externe).

### B. Futur service KAAP (principes non négociables)

Si un service hébergé KAAP est déployé ultérieurement (relais de notifications sans corps de mail, synchronisation chiffrée de métadonnées ou service de compte), les règles suivantes s'imposent sans dérogation :

1. **Authentification forte par défaut** :
   - **Passkeys** et **clés de sécurité matérielles FIDO2 / WebAuthn** en mécanisme standard.
   - **TOTP** accepté comme second facteur.
   - **SMS strictement interdit**.
   - Un **mot de passe seul n'est jamais suffisant** pour ouvrir une session.
2. **Récupération sans canal circulaire ni SMS** :
   - Récupération exclusivement via **codes de secours à usage unique** (stockés hachés côté serveur) ou **clé physique FIDO2 de secours** préalablement enregistrée.
   - **Aucune récupération par e-mail ni par SMS**.
3. **Maîtrise des sessions actives** :
   - Écran ou API listant les appareils et sessions actives (nom d'appareil, date de création, dernière activité, adresse IP approximative ou pays selon politique de rétention minimale).
   - **Révocation à distance** immédiate par l'utilisateur (session individuelle ou révocation globale).
   - **Alerte systématique** à chaque nouvelle connexion sur un appareil non reconnu.
4. **Applications tierces à moindre privilège** :
   - Jetons d'accès à **périmètre explicite et minimal** (scopes granulaires) et **durée de vie limitée** (expiration bornée, rotation des refresh tokens).
   - Liste visible des applications et jetons autorisés avec révocation immédiate par l'utilisateur.
5. **Contrôle des mots de passe compromis** :
   - Tout mot de passe saisi lors de la création ou de la rotation d'un secret est vérifié contre les bases de fuites connues via l'API **Have I Been Pwned (HIBP)** selon le protocole de **k-anonymat** (préfixe SHA-1 de 5 caractères uniquement, jamais le mot de passe ni son hachage complet sur le réseau).

## Alternatives envisagées

### Récupération classique par e-mail secondaire ou SMS (rejetée)
- **Avantages** : parcours familier pour les utilisateurs grand public et taux de support réduit en cas d'oubli.
- **Inconvénients** : recrée précisément la vulnérabilité « clé maîtresse » (échange de SIM, compromission de l'adresse de secours qui entraîne la chute de l'ensemble du compte).

### Mot de passe seul côté service avec sauvegarde serveur de la clé locale (rejetée)
- **Avantages** : permet de restaurer l'historique SQLCipher depuis n'importe quel appareil neuf sans effort.
- **Inconvénients** : transforme le serveur KAAP en point de compromission unique détenant ou pouvant réinitialiser l'accès aux archives locales, contraire au principe local-first et au modèle de menaces.

### Verrouillage applicatif biométrique obligatoire dès l'ouverture (rejetée)
- **Avantages** : protection maximale même face à un poste laissé déverrouillé sans surveillance.
- **Inconvénients** : friction pénalisante sur un poste mono-utilisateur déjà protégé par chiffrement disque et session OS verrouillée ; le mécanisme reste donc optionnel et activable par l'utilisateur dans le client.

## Conséquences

- **Client local durci dès les premières versions** : le modèle actuel (`kaap-secrets` + `secrecy`/`zeroize` + `StoreError::MasterKeyMissing` dans `kaap-store`) est conforme au socle attendu et sert de référence pour la suite des développements UI/OAuth.
- **Responsabilité utilisateur sur le code de récupération hors ligne** : si l'utilisateur perd à la fois son trousseau OS et son code de récupération hors ligne, les données locales chiffrées par SQLCipher sont définitivement irrécupérables (propriété assumée pour éviter toute porte dérobée en ligne).
- **Contraintes d'architecture pour tout service futur** : le futur backend KAAP (`backend/relay` ou service de compte) devra intégrer WebAuthn/FIDO2, la gestion explicite des sessions et le contrôle HIBP par k-anonymat avant toute ouverture publique.
- **Mise à jour continue de `THREAT_MODEL.md`** : les scénarios de session locale, de mails sensibles et de récupération hors ligne complètent le modèle de menaces du dépôt.

## Tâches à créer

### Côté client KAAP

- [ ] **Code de récupération hors ligne (`kaap-store`, `kaap-secrets`, `kaap-ui`, `kaap-cli`)** : générer un code de récupération à usage local lors de l'initialisation d'une nouvelle base SQLCipher, stocker le matériau dérivé nécessaire au déverrouillage de secours, afficher le code une seule fois avec confirmation utilisateur et fournir une commande/écran de restauration en cas de `MasterKeyMissing`.
- [ ] **Verrouillage optionnel de l'application (`kaap-secrets`, `kaap-ui`, `apps/kaap-desktop`)** : intégrer le réglage de verrouillage par passkey ou biométrie système (délai d'inactivité et verrouillage au lancement).
- [ ] **Écran « Comptes connectés » (`kaap-core`, `kaap-ui`)** : afficher les comptes configurés, l'horodatage de dernière synchronisation réussie/en échec et l'action de révocation en un clic supprimant compte, endpoint, cache local et secrets du trousseau OS (plus révocation OAuth côté fournisseur).
- [ ] **Journal local des synchronisations (`kaap-store`, `kaap-core`, `kaap-ui`)** : ajouter une table dédiée (`sync_logs` : horodatage, compte, serveur/hôte, résultat typé, zéro donnée de message) et une vue de consultation dans l'interface.
- [ ] **Adaptateurs OAuth 2.0 PKCE (`kaap-provider-gmail`, `kaap-provider-graph`)** : implémenter l'authentification OAuth 2.0 PKCE avec scopes minimaux pour Gmail (v0.2) et Microsoft Graph (v0.3) afin de remplacer les mots de passe d'application IMAP hors développement.
- [ ] **Détecteur local des mails sensibles (`kaap-core` / `kaap-domain`, `kaap-ui`)** : concevoir un analyseur 100 % local classant les messages critiques (réinitialisation de mot de passe, nouvelle connexion, changement d'adresse ou facteur de récupération) et afficher un indicateur dédié dans la liste et la vue de lecture.

### Côté futur service KAAP

- [ ] **Authentification WebAuthn / FIDO2 + TOTP** : implémenter l'inscription et la connexion par passkeys / clés FIDO2 en standard, TOTP en alternative, en interdisant le SMS et le mot de passe seul.
- [ ] **Mécanisme de récupération hors e-mail / hors SMS** : implémenter la génération de codes de secours (hachés en base) et l'enregistrement de clés physiques FIDO2 de secours sans aucun canal email ou SMS.
- [ ] **Registre et révocation des sessions** : persister les sessions actives par appareil, notifier chaque nouvelle connexion et exposer la révocation unitaire ou globale à distance.
- [ ] **Jetons OAuth / API pour applications tierces** : implémenter l'émission de jetons à périmètre granulaire et durée limitée, avec écran de suivi et révocation.
- [ ] **Vérification HIBP par k-anonymat** : intégrer le contrôle des mots de passe compromis via préfixe SHA-1 de 5 caractères côté service avant acceptation de tout secret utilisateur.

# 0012 : Modèle de sécurité des comptes et des accès (client et futur service)

- **Statut** : Accepté
- **Date** : 2026-12-21

## Contexte et problème

Une boîte aux lettres centralise aujourd'hui les liens de réinitialisation de mot de passe, les alertes bancaires, les codes de connexion et les notifications critiques de la plupart des services tiers. Lorsqu'un compte mail est compromis ou simplement déverrouillé sans garde-fou, il devient de fait une **« clé maîtresse »** donnant accès à l'ensemble de l'identité numérique de l'utilisateur.

Ce risque se pose sur deux plans pour KAAP :

1. **Côté client local dès aujourd'hui** : KAAP conserve les identifiants d'un compte IMAP/SMTP unique en v0.1, puis de plusieurs comptes à partir de la v0.2 (multi-comptes et OAuth 2.0 Gmail en v0.2, Microsoft Graph en v0.3, conformément à [SCOPE.md](../product/SCOPE.md)), ainsi qu'une base SQLCipher chiffrée sur l'appareil ([ADR-0004](0004-sqlite-fts5-local-storage.md), [ADR-0006](0006-os-keyring-secret-storage.md), [ADR-0011](0011-imap-adapter-and-dev-cli.md)). Une session locale oubliée, un secret mal effacé en mémoire, un mode de récupération naïf ou l'absence de visibilité sur les accès fragiliserait tous les comptes rattachés.
2. **Côté futur service KAAP** : tout composant serveur optionnel (tel que le relais de notifications [ADR-0007](0007-optional-notification-relay.md) ou un futur service KAAP authentifié) ne doit jamais reproduire les faiblesses classiques des webmails grand public (mot de passe unique, SMS de secours, récupération circulaire par e-mail ou sessions opaques).

KAAP ne doit jamais devenir une « clé maîtresse » vulnérable comme une boîte Gmail classique.

## Décision retenue

KAAP adopte un modèle de sécurité explicite structuré en deux volets : les règles du **client KAAP**, dont chacune porte son statut d'implémentation, et les principes non négociables imposés à tout **futur service KAAP**.

### A. Client KAAP

Chaque règle indique son statut : **en place** (présent dans le code) ou **à implémenter**.

1. **Aucun secret en clair et protection mémoire** (statut : en place) :
   - Les mots de passe, jetons OAuth et la clé maître SQLCipher sont stockés exclusivement dans le trousseau du système d'exploitation (`kaap-secrets` via `keyring`, [ADR-0006](0006-os-keyring-secret-storage.md)), jamais dans la base SQLite ni dans des fichiers de configuration.
   - En mémoire vive, les clés de base et valeurs issues de `SecretStore` sont encapsulées dans des types non clonables (`SecretString` de `secrecy` / `zeroize`) dont l'affichage `Debug` est masqué et dont les tampons sont effacés à la libération (justification dans [THIRD_PARTY.md](../../THIRD_PARTY.md), introduction dans la [PR #6](https://github.com/DevRedious/kaap/pull/6)).
2. **Aucune récupération en ligne de la base locale** :
   - Refus de régénération (statut : en place) : la clé maître SQLCipher réside dans le trousseau OS. Si le fichier de base existe déjà alors que la clé est absente du trousseau, KAAP refuse d'écraser ou de régénérer la clé et retourne `StoreError::MasterKeyMissing`.
   - Code de récupération hors ligne (statut : en place dans `kaap-store` et `kaap-cli`, écran `kaap-ui` à implémenter) : à l'initialisation d'un nouveau profil, KAAP génère un code de récupération à partir du générateur aléatoire cryptographique du système, avec au moins 128 bits d'entropie (jamais un code numérique court), l'affiche une seule fois et ne le stocke jamais en clair. La clé maître est chiffrée dans un fichier `recovery.key` placé à côté de la base. La clé de chiffrement est dérivée du code par `Argon2id` et le chiffrement est `XChaCha20-Poly1305`, comme pour le coffre local de l'[ADR-0006](0006-os-keyring-secret-storage.md). Aucun serveur KAAP ni aucune procédure en ligne ne détient de copie de cette clé. Le format du code (160 bits en Base32 Crockford), celui du fichier et les paramètres de dérivation sont fixés par l'[ADR-0013](0013-offline-recovery-key-file.md).
3. **Verrouillage optionnel de l'application** (statut : à implémenter) :
   - L'utilisateur peut activer un verrouillage local à l'ouverture ou après inactivité, déverrouillé par **passkey** ou **biométrie du système** (Windows Hello, Touch ID / Keychain, PAM/fprintd/Secret Service ou polkit sous Linux, biométrie native sur Android/iOS).
   - Ce verrouillage est une **barrière d'interface, pas une protection cryptographique** : la clé maître reste dans le trousseau, et un processus exécuté dans la session de l'utilisateur peut le lire. Il protège contre un regard ou un accès opportuniste au poste, pas contre un logiciel malveillant local.
4. **Écran « Comptes connectés »** (statut : à implémenter) :
   - Liste l'ensemble des comptes configurés (fournisseur, adresse, serveur, état d'authentification) et la date de dernière synchronisation.
   - Propose une **révocation en un clic** qui déconnecte le compte, révoque le jeton côté fournisseur lorsque le protocole le permet, et supprime localement le compte, sa configuration et tous ses secrets dans le trousseau OS.
5. **Journal local des synchronisations** (statut : à implémenter) :
   - Enregistre localement chaque tentative de synchronisation : horodatage, compte concerné, serveur ou point de terminaison contacté, et résultat (succès, échec réseau, échec d'authentification).
   - Ce journal ne contient **aucun contenu de message** (ni sujet, ni expéditeur, ni corps) et reste consultable par l'utilisateur pour auditer l'activité réelle du client.
6. **Jamais de SMS et transition OAuth 2.0** (statut : à implémenter) :
   - KAAP n'utilise et n'accepte jamais le SMS comme facteur d'authentification ou de validation.
   - Les comptes Gmail (v0.2) et Microsoft (v0.3) basculeront vers **OAuth 2.0 avec PKCE** et périmètres (scopes) minimaux. Les mots de passe d'application en IMAP restent tolérés uniquement comme solution de développement en v0.1.
7. **Détection locale des mails sensibles** (statut : à implémenter) :
   - Les messages à enjeu critique pour la sécurité des comptes tiers (demande de réinitialisation de mot de passe, alerte de nouvelle connexion, modification d'adresse ou de moyen de récupération, changement de facteurs MFA) sont identifiés et mis en évidence visuellement dans l'interface.
   - `kaap-domain` porte seulement le type du marqueur. Les règles de détection vivent dans `kaap-core`.
   - Cette analyse est **100 % locale** sur les en-têtes et le texte déjà téléchargés sur l'appareil (règles déterministes ou futur classifieur local optionnel, jamais de télémétrie ni d'envoi vers un serveur externe).

### B. Futur service KAAP (principes non négociables)

Si un service hébergé KAAP est déployé ultérieurement (relais de notifications sans corps de mail, synchronisation chiffrée de métadonnées ou service de compte), les règles suivantes s'imposent sans dérogation :

1. **Authentification forte par défaut** :
   - **Passkeys** et **clés de sécurité matérielles FIDO2 / WebAuthn** par défaut.
   - Le **mot de passe n'existe qu'en secours** et exige toujours un deuxième facteur (**TOTP** ou clé FIDO2). Un mot de passe seul n'ouvre jamais de session.
   - **SMS strictement interdit**.
2. **Récupération sans canal circulaire ni SMS** :
   - Récupération exclusivement via **codes de secours à usage unique** (stockés hachés côté serveur) ou **clé physique FIDO2 de secours** préalablement enregistrée.
   - **Aucune récupération par e-mail ni par SMS**.
3. **Maîtrise des sessions actives** :
   - Écran ou API listant les appareils et sessions actives (nom d'appareil, date de création, dernière activité, adresse IP approximative ou pays selon politique de rétention minimale).
   - **Révocation à distance** immédiate par l'utilisateur (session individuelle ou révocation globale).
   - **Alerte systématique** à chaque nouvelle connexion sur un appareil non reconnu, envoyée par notification sur les appareils déjà reconnus, jamais par e-mail ni par SMS.
4. **Applications tierces à moindre privilège** :
   - Jetons d'accès à **périmètre explicite et minimal** (scopes granulaires) et **durée de vie limitée** (expiration bornée, rotation des refresh tokens).
   - Liste visible des applications et jetons autorisés avec révocation immédiate par l'utilisateur.
5. **Contrôle des mots de passe compromis** :
   - Le mot de passe de secours (règle B.1) est vérifié, à sa création et à chaque changement, contre les bases de fuites connues via l'API **Have I Been Pwned (HIBP)** selon le protocole de **k-anonymat** (préfixe SHA-1 de 5 caractères uniquement, jamais le mot de passe ni son hachage complet sur le réseau).

## Alternatives envisagées

### Récupération classique par e-mail secondaire ou SMS (rejetée)
- **Avantages** : parcours familier pour les utilisateurs grand public et taux de support réduit en cas d'oubli.
- **Inconvénients** : recrée précisément la vulnérabilité « clé maîtresse » (échange de SIM, compromission de l'adresse de secours qui entraîne la chute de l'ensemble du compte).

### Mot de passe seul côté service avec sauvegarde serveur de la clé locale (rejetée)
- **Avantages** : permet de restaurer l'historique SQLCipher depuis n'importe quel appareil neuf sans effort.
- **Inconvénients** : transforme le serveur KAAP en point de compromission unique détenant ou pouvant réinitialiser l'accès aux archives locales, contraire au principe local-first et au modèle de menaces.

### Verrouillage applicatif biométrique obligatoire dès l'ouverture (rejetée)
- **Avantages** : protection renforcée face à un poste laissé déverrouillé sans surveillance.
- **Inconvénients** : friction pénalisante sur un poste mono-utilisateur déjà protégé par chiffrement disque et session OS verrouillée ; le mécanisme reste donc optionnel et activable par l'utilisateur dans le client.

## Conséquences

- **Socle déjà en place côté client** : le modèle actuel (`kaap-secrets` + `secrecy`/`zeroize` + `StoreError::MasterKeyMissing` dans `kaap-store`) couvre la règle A.1 et le refus de régénération de la règle A.2. Le code de récupération hors ligne de la règle A.2 est en place dans `kaap-store` et `kaap-cli` ([ADR-0013](0013-offline-recovery-key-file.md)), son écran dans `kaap-ui` reste à faire. Les autres règles de la partie A restent à implémenter.
- **Responsabilité utilisateur sur le code de récupération hors ligne** : si l'utilisateur perd à la fois son trousseau OS et son code de récupération, les données locales chiffrées par SQLCipher sont définitivement irrécupérables (propriété assumée pour éviter toute porte dérobée en ligne). À l'inverse, quiconque détient le code et le fichier `recovery.key` peut déchiffrer la base : le code doit être conservé hors de l'appareil.
- **Contraintes d'architecture pour tout service futur** : le futur backend KAAP (`backend/relay` ou service de compte) devra intégrer WebAuthn/FIDO2, la gestion explicite des sessions et le contrôle HIBP par k-anonymat avant toute ouverture publique.
- **Modèle de menaces complété** : [THREAT_MODEL.md](../security/THREAT_MODEL.md) décrit les scénarios de session locale oubliée ou partagée, de mails sensibles affichés ou indexés et de récupération hors ligne (menaces 6 à 8).
- **Suivi des travaux dans les issues GitHub** :
  - Client KAAP : code de récupération hors ligne ([#16](https://github.com/DevRedious/kaap/issues/16)), verrouillage optionnel ([#17](https://github.com/DevRedious/kaap/issues/17)), écran « Comptes connectés » ([#18](https://github.com/DevRedious/kaap/issues/18)), journal local des synchronisations ([#19](https://github.com/DevRedious/kaap/issues/19)), adaptateurs OAuth 2.0 PKCE ([#20](https://github.com/DevRedious/kaap/issues/20)), détection locale des mails sensibles ([#21](https://github.com/DevRedious/kaap/issues/21)).
  - Futur service KAAP : authentification WebAuthn / FIDO2 et TOTP ([#22](https://github.com/DevRedious/kaap/issues/22)), récupération sans e-mail ni SMS ([#23](https://github.com/DevRedious/kaap/issues/23)), registre et révocation des sessions ([#24](https://github.com/DevRedious/kaap/issues/24)), jetons à périmètre limité pour applications tierces ([#25](https://github.com/DevRedious/kaap/issues/25)), vérification HIBP du mot de passe de secours ([#26](https://github.com/DevRedious/kaap/issues/26)).

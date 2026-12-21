# 0011 : Adaptateur IMAP (`kaap-provider-imap`) et CLI développeur (`kaap-cli`)

- **Statut** : Accepté
- **Date** : 2026-12-21

## Contexte et problème

La feuille de route (v0.1) exige un premier adaptateur fournisseur complet pour la synchronisation IMAP entrante, respectant l'architecture hexagonale (ADR-0005), le runtime Tokio (ADR-0003), la persistance SQLCipher (ADR-0004) et le trousseau OS (ADR-0006).

Contraintes retenues :

- Aucune dépendance à OpenSSL sur la couche réseau IMAP et aucune connexion en clair acceptée (`IMAPS` TLS implicite par défaut sur le port `993`, `STARTTLS` obligatoire sur les autres ports tels que `143`).
- Vérification des certificats TLS appuyée sur le magasin de confiance du système d'exploitation via `rustls-platform-verifier`.
- Synchronisation incrémentale pilotée par un curseur combinant `UIDVALIDITY` et le dernier `UID` connu, avec détection fiable des réinitialisations de boîte (`UIDVALIDITY` modifié).
- Initialisation bornée sur `INBOX` (200 derniers messages au premier passage) par lecture d'enveloppes (`ENVELOPE`, `FLAGS`, `INTERNALDATE`, `BODYSTRUCTURE`) sans télécharger ni parser les corps MIME lors du listing.
- Un outil CLI développeur (`apps/kaap-cli`) indépendant de Dioxus Native doit permettre d'enregistrer un compte après vérification d'authentification réelle, de synchroniser la base locale et de lister les messages hors ligne.

## Décision retenue

1. **Adaptateur `crates/kaap-provider-imap`** implémentant `kaap_provider::ProviderAdapter` avec :
   - `async-imap 0.12.0` (`runtime-tokio`) et `imap-proto 0.17.0` ;
   - `tokio-rustls 0.26.6`, `rustls 0.23.49` (fournisseur cryptographique `ring`, sans `aws-lc-rs` ni OpenSSL), `rustls-platform-verifier 0.7.1` et `rustls-pki-types 1.16.0` ;
   - résolution des rôles `SPECIAL-USE` (`\Sent`, `\Drafts`, `\Archive`, `\Trash`, `\Junk` et `INBOX`) ;
   - décodage des mots encodés RFC 2047 (`B` et `Q`) dans les en-têtes `Subject` et noms d'expéditeurs ;
   - timeouts explicites par opération réseau (`30s` par défaut) et journalisation sans fuite de mot de passe ou de corps de mail.
2. **Contrat de synchronisation enrichi (`kaap-provider` et `kaap-store`, migration v2)** :
   - `ImapEndpoint` (`host`, `port`, `ImapTlsMode`) persisté dans la table `imap_endpoints` ;
   - identité distante `RemoteMessageId::Imap { mailbox, uid_validity, uid }` indexée dans `message_remote_ids` avec contrainte d'unicité `(account_id, provider, remote_scope, remote_key)` pour rendre `apply_sync_delta` idempotent ;
   - curseur encodé `imap:v1:<uid_validity>:<last_uid>` déclenchant une resynchronisation de la boîte (`resynced_folders`) lorsque `UIDVALIDITY` change.
3. **Amorçage profil partagé (`kaap-store`)** :
   - emplacement applicatif OS via `directories 6.0.0` (`default_profile_db_path()`) et `open_or_init_profile_store()` générant au premier lancement une clé maître aléatoire (`rand 0.9.5`) enregistrée dans le trousseau OS.
4. **Binaire `apps/kaap-cli`** (`clap 4.6.10`, `rpassword 7.5.5`, `chrono 0.4.46`) :
   - `kaap-cli account add --email <addr> --host <host> [--port 993]` saisit le mot de passe masqué au terminal, exécute `verify_auth` avant toute écriture disque ou trousseau, puis enregistre compte, endpoint et secret ;
   - `kaap-cli sync` synchronise les comptes IMAP configurés via `SyncService` ;
   - `kaap-cli list [--limit 20]` lit uniquement la base SQLCipher locale sans appel réseau.
5. **Contrôle automatisé des frontières (`xtask check-arch`)** :
   - interdit à `kaap-domain`, `kaap-core` et `kaap-provider` toute dépendance sur `kaap-provider-imap` ou les crates réseau/TLS ;
   - interdit à `kaap-provider-imap` toute dépendance sur `kaap-store`, `kaap-secrets`, `kaap-ui` ou `openssl-sys`.

## Alternatives envisagées

### Client IMAP synchrone (`imap` sur `spawn_blocking`)
- **Avantages** : code réseau synchrone simple.
- **Inconvénients** : immobilise un thread de pool par session et complique l'annulation par timeout et la future gestion `IDLE` sous Tokio.

### Stack TLS `native-tls` / OpenSSL ou `rustls` avec `aws-lc-rs`
- **Avantages** : API familière sur certaines distributions.
- **Inconvénients** : `native-tls` réintroduit une dépendance système OpenSSL sous Linux et `aws-lc-rs` exige CMake/compilateur C supplémentaire pour la construction croisée. Le couple `rustls` + `ring` + `rustls-platform-verifier` reste plus léger tout en respectant le magasin de certificats OS.

### Téléchargement MIME intégral durant `sync_incremental`
- **Avantages** : aperçu immédiat du corps sans requête supplémentaire.
- **Inconvénients** : latence et bande passante prohibitives sur de grosses boîtes dès l'affichage de la liste. Le contrat conserve `fetch_message_raw` à la demande lors de l'ouverture d'un message.

## Conséquences

- Les binaires `apps/kaap-desktop` et `apps/kaap-cli` partagent le même profil SQLCipher et le même trousseau OS sans couplage aux interfaces graphiques.
- Le chargement complet des corps MIME, l'envoi SMTP (`kaap-provider-smtp` ou adaptateur sortant dédié) et `IMAP IDLE` restent hors périmètre de cette étape et s'appuieront sur `fetch_message_raw` et `OutboxService`.
- Deux points issus de `cargo deny check` sont tracés et encadrés dans `deny.toml` et `THIRD_PARTY.md` :
  - `webpki-root-certs 1.0.12` (tiré transitivement par `rustls-platform-verifier`) sous licence `CDLA-Permissive-2.0` ajoutée en exception ciblée ;
  - avis informatif de maintenance `RUSTSEC-2026-0543` sur `chrono 0.4.46` (exigé transitivement par `async-imap 0.12.0` sans vulnérabilité signalée), à réévaluer lors d'une future version d'`async-imap`.

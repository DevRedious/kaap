# 0010 : IA locale optionnelle avec `mistral.rs`

- **Statut** : Proposé
- **Date** : 2026-12-21

## Contexte et problème

KAAP souhaite proposer des fonctions d'assistance à la lecture, en particulier la traduction et le résumé de mails, sans jamais envoyer le contenu des messages hors de la machine de l'utilisateur. Les courriers étant chiffrés au repos et déchiffrés localement, toute fonctionnalité d'IA doit respecter les mêmes principes local-first et de confidentialité stricte. L'intégration doit également rester compatible avec la cible 100 % Rust multiplateforme (Linux, Windows, macOS) et ne pas alourdir ni pénaliser les postes modestes.

## Décision retenue

L'implémentation de cette fonctionnalité est planifiée après l'obtention d'un client mail fonctionnel (synchronisation, stockage chiffré et affichage opérationnels), selon les principes suivants :

1. **Fonctionnalité optionnelle désactivée par défaut** : l'IA locale est inactive à l'installation et doit être activée explicitement par l'utilisateur dans les réglages.
2. **Moteur d'inférence `mistral.rs`** : utilisation de `mistral.rs` (pur Rust, fondé sur `candle`), exploitant les formats quantifiés `GGUF`, avec exécution sur CPU par défaut et accélération GPU (CUDA ou Metal) lorsqu'elle est disponible. Ce choix préserve une pile 100 % Rust et des builds simples sur les trois systèmes desktop.
3. **Port hexagonal et crate adaptateur isolée** : définition d'un port dans `kaap-core` (par exemple un trait `LanguageModel` exposant `translate` et `summarize` retournant un flux de tokens) et implémentation du moteur dans une future crate adaptateur `kaap-ai`. Ni `kaap-core` ni `kaap-domain` ne doivent importer `kaap-ai`, règle qui devra être imposée par `xtask check-arch`.
4. **Modèle cible** : modèle multilingue de 3 à 4 milliards de paramètres, quantifié en 4 bits (environ 2 à 3 Go). Le choix exact du modèle est reporté au moment de l'implémentation.
5. **Téléchargement à la demande sans inclusion dans l'installeur** : les poids du modèle ne sont jamais livrés dans le binaire ni dans l'installeur. Ils sont téléchargés à la demande dans le dossier de données local après affichage explicite de la licence du modèle à l'utilisateur et avec vérification systématique de l'empreinte SHA-256.
6. **Barrière matérielle en deux temps avant activation** :
   - contrôle rapide des ressources via `sysinfo` (RAM disponible et nombre de cœurs CPU) ;
   - micro-benchmark réel de génération courte mesurant le débit en tokens par seconde, classant la machine en trois niveaux : `rapide`, `lent mais utilisable`, ou `indisponible sur ce PC`.
7. **Exécution asynchrone et gestion mémoire** : l'inférence s'exécute hors du thread d'interface pour préserver la réactivité de l'UI, avec affichage progressif du flux de tokens généré et déchargement automatique du modèle de la mémoire après une période d'inactivité.

## Alternatives envisagées

### `llama.cpp` via bindings Rust
- **Avantages** : débit souvent supérieur en inférence CPU seule et large compatibilité avec l'écosystème `GGUF`.
- **Inconvénients** : introduit une dépendance C/C++ et une chaîne de compilation native (CMake, compilateur C++) à maintenir sur Linux, Windows et macOS, à l'encontre de la stratégie pur Rust de KAAP.

### API distante compatible OpenAI
- **Avantages** : aucune charge CPU/GPU ni empreinte disque locale, mise en œuvre rapide et modèles de grande taille accessibles.
- **Inconvénients** : envoie les corps de mails déchiffrés vers des serveurs tiers, en contradiction directe avec la promesse de confidentialité et le principe local-first de KAAP (option rejetée).

### Modèle embarqué dans l'installeur
- **Avantages** : fonctionnalité disponible hors ligne dès le premier lancement sans étape de téléchargement ultérieure.
- **Inconvénients** : fait passer la taille de l'installeur à plusieurs gigaoctets pour l'ensemble des utilisateurs, y compris ceux qui n'activent pas l'IA (option rejetée).

## Conséquences

- Aucun contenu de mail ne quitte la machine lors des opérations de traduction ou de résumé.
- Le poids binaire et les temps de compilation ajoutés par `mistral.rs` et `candle` devront être surveillés (éventuellement derrière une feature Cargo optionnelle).
- La licence de chaque modèle redistribué ou pointé au téléchargement devra être vérifiée au cas par cas, certains modèles ouverts imposant des restrictions d'usage ou de redistribution incompatibles avec le projet.

## Critères de validation

Points à vérifier avant de passer cet ADR au statut Accepté et d'intégrer `kaap-ai` dans l'espace de travail :

1. `cargo deny check` accepte `mistral.rs`, `candle` et l'ensemble de leurs dépendances transitives (licences et avis de sécurité).
2. La compilation complète passe au vert en CI sur les trois OS cibles (Ubuntu, Windows, macOS).
3. Le débit mesuré en tokens par seconde lors du micro-benchmark est jugé utilisable sur une machine desktop de référence sans GPU dédié.
4. La licence du modèle retenu autorise sa redistribution par téléchargement à la demande avec affichage de ses termes.

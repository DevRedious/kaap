# Vision produit de KAAP

## Le problème

L'usage quotidien du courrier électronique repose aujourd'hui sur un compromis insatisfaisant. D'un côté, les interfaces web des grands fournisseurs imposent de passer d'un onglet à l'autre, rendent la recherche multi-comptes pénible et maintiennent l'ensemble de l'historique sous la dépendance d'une connexion et d'un fournisseur unique. De l'autre, les clients lourds traditionnels ou basés sur Electron consomment beaucoup de mémoire, vieillissent mal sur mobile ou introduisent des couches intermédiaires qui centralisent les messages sur des serveurs tiers pour alimenter des notifications ou des fonctions d'intelligence artificielle.

À cette fragmentation s'ajoute une perte de contrôle croissante : traceurs publicitaires intégrés aux messages, chargement automatique de ressources distantes et assistants IA qui lisent les boîtes de réception sans permission fine ni traçabilité.

## Utilisateur cible

KAAP s'adresse d'abord aux personnes qui gèrent plusieurs boîtes mail au quotidien et accordent une importance concrète à la rapidité, à la maîtrise de leurs données et à la sobriété logicielle :

- développeurs, administrateurs systèmes et profils techniques travaillant principalement sur Linux, macOS ou Windows ;
- indépendants, chercheurs et petites structures qui combinent des comptes professionnels (Microsoft 365, Google Workspace) et personnels ou auto-hébergés (IMAP/SMTP) ;
- utilisateurs soucieux de confidentialité qui veulent pouvoir travailler hors ligne, exploiter leurs archives localement et activer une assistance IA uniquement sous contrôle explicite.

## La promesse

KAAP réunit plusieurs fournisseurs de messagerie dans un espace de travail natif, réactif et multiplateforme, écrit entièrement en Rust. Les messages, les index de recherche et l'état de l'espace de travail résident sur l'appareil de l'utilisateur. L'application fonctionne hors ligne avec la même fluidité qu'en ligne, synchronise uniquement ce qui a changé dès que le réseau le permet et reste libre de toute dépendance cachée à un service cloud tiers.

## Principes directeurs

### 1. Local-first

La source de vérité opérationnelle sur l'appareil est la base locale. La consultation des fils de discussion, le tri, la recherche plein texte et la rédaction de brouillons ou de réponses ne doivent jamais attendre un aller-retour réseau. Les actions effectuées hors ligne sont enregistrées dans une file persistante et rejouées proprement dès que la connectivité revient.

### 2. Indépendance vis-à-vis des fournisseurs

Gmail, Microsoft Graph, IMAP/SMTP et d'éventuels fournisseurs transactionnels sont intégrés chacun dans un adaptateur dédié. Le domaine métier et le stockage local ne manipulent que des concepts normalisés par KAAP. Aucun type issu d'une API externe ne fuit dans le cœur applicatif, ce qui permet d'ajouter ou de retirer un protocole sans remettre en cause le reste du client.

### 3. Vie privée par défaut

KAAP ne contient ni télémétrie, ni traçage d'usage, ni miroir distant des boîtes mail. Les contenus distants (images, pixels de suivi, feuilles de style externes) sont bloqués par défaut à l'ouverture d'un message. Les secrets d'authentification restent dans le trousseau du système d'exploitation et ne sont jamais stockés en base SQLite ni journalisés.

### 4. IA permissionnée et optionnelle

KAAP est un client mail complet sans aucune intelligence artificielle. Lorsqu'un utilisateur souhaite connecter un assistant externe ou automatiser des tâches, l'exposition se fait par une couche de services locale et permissionnée (via MCP), avec contrôle explicite des comptes accessibles, séparation nette entre lecture et écriture, et journalisation locale des accès.

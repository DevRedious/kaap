# 0015 : Écran de boîte de réception, liaison aux services et isolation du contenu des mails

- **Statut** : Accepté
- **Date** : 2026-12-29

## Contexte et problème

La boîte de réception est le premier écran branché sur de vraies données : base locale chiffrée, synchronisation IMAP, recherche, lecture des messages. Trois questions se posent d'un coup.

1. **Qui parle aux services ?** `kaap-ui` ne doit importer ni le stockage, ni le trousseau, ni le réseau ([ADR-0005](0005-hexagonal-architecture-provider-adapters.md), [ADR-0014](0014-ui-components-theme-and-blitz-limits.md)).
2. **Comment afficher un mail écrit par un inconnu** dans une fenêtre qui contient aussi l'interface, sans qu'il puisse la modifier, l'imiter ou appeler l'extérieur ([ADR-0008](0008-html-mail-rendering-pipeline.md)) ?
3. **Comment rester fluide** avec des milliers de messages, sans bloquer le fil de l'interface ?

Un constat a pesé sur la deuxième question : `dioxus_native::launch_cfg` (version verrouillée `0.7.10`) installe d'office un fournisseur réseau qui télécharge tout ce que le document référence (`blitz-net`, donc `reqwest`) et un fournisseur de navigation qui ouvre tout lien cliqué dans le navigateur, sans rien montrer. Cette fonction n'offre aucun moyen de les remplacer.

## Décision retenue

### Modèles de vue et actions

- `kaap-ui` expose l'écran (`kaap_ui::inbox::AppScreen`, `InboxScreen`), des **modèles de vue** sans comportement (`AppView`, `InboxView`, `ListView`, `ReadingView`, `SyncView`...) et une énumération d'**actions** (`InboxAction`). L'écran dessine le modèle et émet l'action, rien d'autre.
- `apps/kaap-desktop` devient la racine de composition, avec une bibliothèque testable :
  - `backend` : les travaux (`Job`) exécutés sur le runtime asynchrone et leurs réponses (`JobResult`) ;
  - `state` : l'état de la fenêtre et ses deux transitions, `begin(action)` et `finish(résultat)`, toutes deux synchrones et courtes, plus `view()` qui produit le modèle de vue ;
  - `net` : le verrou réseau et l'intercepteur de liens ;
  - `shell` : le lancement de la fenêtre ;
  - `app` : le composant racine qui relie le tout.
- `cargo run -p xtask -- check-arch` vérifie désormais que `kaap-ui` ne dépend, même indirectement, ni des ports (`kaap-core`, `kaap-provider`), ni du stockage, ni du trousseau, ni d'IMAP.

### Aucun appel bloquant sur le fil de l'interface

- Une action passe par `begin`, qui modifie l'état tout de suite (par exemple « chargement ») et rend la liste des travaux à lancer.
- Chaque travail s'exécute sur le runtime Tokio (`Handle::spawn`). Le fil de l'interface attend seulement la fin de la tâche, sans la faire tourner.
- La réponse passe par `finish`. Chaque demande de liste ou de message porte un numéro : une réponse en retard sur une demande plus récente est ignorée.
- L'analyse MIME et l'assainissement d'un message tournent dans `spawn_blocking`, comme les requêtes SQLite.

### Liste paginée

- La liste affiche **50 messages par page** (`PAGE_SIZE`), avec « messages précédents » et « messages suivants », et les touches J et K (ou les flèches) qui passent d'une page à l'autre aux extrémités.
- La virtualisation par défilement a été écartée : Blitz ne remonte pas la position de défilement à Dioxus. La pagination garde un document de taille fixe quel que soit le nombre de messages.
- Nouveau port `kaap_core::MessageQuery` (liste filtrée, comptage), implémenté par `SqliteStore`.

### Recherche FTS5

- La table `messages_fts` existait mais n'était jamais alimentée, et `SearchIndex` n'avait pas d'implémentation. La migration 3 la recrée avec l'expéditeur, l'objet et l'aperçu, indexée par `rowid`, et y reporte les messages déjà stockés. Chaque écriture d'un résumé met l'index à jour.
- Le texte saisi est découpé en mots, chacun devient un préfixe entre guillemets : la syntaxe FTS5 n'est jamais interprétée.
- Limite connue : la synchronisation IMAP ne rapporte pas d'aperçu du corps. La recherche porte donc sur l'expéditeur et l'objet. Le corps y entrera quand il sera indexé au téléchargement.

### Isolation du contenu des mails

Le mail est inséré dans le document de l'application, sous forme de fragment HTML. Quatre barrières se superposent.

1. **Un seul chemin d'entrée.** `MailBody` ne se construit qu'à partir d'un `EmbeddedMail` de `kaap-render` (`MailBody::from_embedded`). Aucun champ public ne permet d'y glisser du HTML brut.
2. **Un fragment qui ne peut pas restyler l'interface.** `prepare_eml_embedded` retire les blocs `<style>`, les attributs `class` et `id`, en plus des balises et attributs déjà refusés. Seuls restent les styles en ligne de la liste blanche, qui ne contient ni `position` ni `z-index`. Le conteneur du mail coupe ce qui dépasse.
3. **Aucune adresse distante dans le fragment** tant que le lecteur ne l'a pas demandé : les `src` distants sont supprimés, les `url()` distantes des styles sont retirées. Les liens (`href`) restent, car les suivre est un geste explicite.
4. **Un verrou réseau au niveau du document** (`GatedNetProvider`). Les adresses `data:` sont décodées sur place. Toute autre demande est refusée, sauf si le lecteur a cliqué sur « Afficher les images » pour le message affiché, et seulement en `http` ou `https`. Le verrou se referme dès qu'un autre message est ouvert.

Un mail mis en forme est affiché sur une page claire dans les deux thèmes (jetons du thème clair), car il est écrit pour un fond clair. Un mail en texte brut prend les couleurs du thème.

### Liens

Un clic sur un lien n'ouvre rien. `LinkInterceptor` transmet l'adresse réelle à l'interface, qui l'affiche dans une boîte de dialogue. Le bouton par défaut est « Annuler ». Seul « Ouvrir dans le navigateur » appelle le navigateur du système, et seulement pour `http`, `https` et `mailto`.

### Lancement de la fenêtre

`kaap-desktop` n'appelle plus `dioxus_native::launch_cfg`. Le module `shell` assemble la même fenêtre avec les éléments publics de `dioxus-native` et `blitz-shell` (`DioxusDocument`, `DioxusNativeApplication`, `DioxusNativeWindowRenderer`, `WindowConfig`), en fournissant le verrou réseau et l'intercepteur de liens. Aucune version n'a changé.

### Clavier

- La fonction `autofocus` de `dioxus-native` est activée. À l'ouverture, le focus est sur le premier message, ou sur la recherche si la liste est vide.
- Blitz n'a pas d'appel pour donner le focus. L'écran remonte donc l'élément visé avec `autofocus` quand le modèle le demande (`FocusRequest`). C'est ce qui permet la touche `/` vers la recherche, et de rendre le focus quand l'élément qui le portait disparaît (changement de page, fermeture de la boîte de dialogue).

### Actions sur les messages

Aucune n'est proposée dans cette version. L'adaptateur IMAP sait appliquer une mutation, mais la file d'actions durable (`OutboxStore`) n'a pas d'implémentation SQLite et la synchronisation ne rapporte pas les changements d'état. Brancher les boutons directement sur le serveur contournerait le modèle hors ligne de l'[ADR-0009](0009-domain-model-and-ports.md). Les pièces jointes sont listées (nom, taille) sans être ouvrables.

## Alternatives envisagées

### Rendre le mail dans un second document Blitz, affiché comme une image

- **Avantages** : isolation complète, feuilles de style du mail conservées.
- **Raison du rejet** : le texte ne serait ni sélectionnable ni lisible par un lecteur d'écran, les liens demanderaient un test de position maison, et chaque affichage coûterait un rendu complet. À réévaluer si Blitz propose un sous-document.

### Garder les blocs `<style>` en préfixant leurs sélecteurs

- **Avantages** : meilleure fidélité des mails qui s'appuient sur des classes.
- **Raison du rejet** : réécrire des sélecteurs est fragile, et une erreur donne au mail la main sur l'interface. La perte de fidélité est préférée à ce risque.

### Désactiver la fonction `net` de `dioxus-native`

- **Avantages** : plus aucun client HTTP dans le document.
- **Raison du rejet** : les adresses `data:` passent aussi par le fournisseur réseau, donc les polices de l'interface ne se chargeraient plus, et « Afficher les images » deviendrait impossible.

### Liste virtualisée

- **Raison du rejet** : pas d'événement de défilement dans Blitz. La pagination donne un coût constant.

## Conséquences

- **Positives** :
  - Un mail ne peut déclencher aucune requête avant le clic du lecteur : un test l'établit en enregistrant toutes les demandes du document, et un autre vérifie le verrou.
  - `kaap-ui` reste testable sans services, et l'état se teste sans fenêtre avec une vraie base chiffrée dans un dossier temporaire.
- **Négatives ou risques** :
  - Les mails qui dépendent de feuilles de style s'affichent plus simplement.
  - Le lancement maison devra suivre les évolutions de `dioxus-native`.
  - Une image distante bloquée laisse un espace vide, sans texte de remplacement.
- **Suivi** :
  - Implémenter `OutboxStore` en SQLite pour proposer « lu », « favori », « archiver » et « supprimer ».
  - Indexer le corps des messages téléchargés.
  - Relance automatique de la synchronisation après une erreur.
  - Écran d'accueil, restauration par code de récupération et réglages (PR suivante), qui remplaceront les messages renvoyant à `kaap-cli`.

## Mesures

Relevées sur 5 000 messages générés dans une base temporaire, avec `cargo run --release -p kaap-desktop --example inbox_bench`. Voir la description de la PR pour les chiffres de la machine de développement.

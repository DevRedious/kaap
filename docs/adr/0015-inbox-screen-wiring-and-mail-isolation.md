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

### Images distantes : adresses publiques seulement

« Afficher les images » ne donne pas à un mail l'accès à la machine ni au réseau local. Trois contrôles s'appliquent, même verrou ouvert.

1. **L'adresse demandée** (`is_public_target`). Sont refusés : `localhost`, `*.localhost`, `*.local`, et toute adresse littérale qui n'est pas publique, en IPv4 comme en IPv6 : non spécifiée, bouclage, privée, lien local, espace partagé `100.64.0.0/10`, multidiffusion, diffusion, plages réservées, ainsi que les formes IPv6 qui enveloppent une telle adresse IPv4 (mappée, compatible, 6to4, NAT64). Les écritures détournées d'une adresse IPv4 (`http://2130706433/`, `http://0x7f.0.0.1/`) sont normalisées avant le contrôle.
2. **Chaque redirection** (`may_follow_redirect`) : même contrôle sur la cible, cinq redirections au plus.
3. **La résolution de nom** (`PublicResolver`) : un nom qui pointe vers une adresse non publique est refusé en entier, même si d'autres de ses adresses sont publiques. Les adresses rendues par ce contrôle sont celles que la connexion utilise : une seconde résolution ne peut pas répondre autre chose.

Constat sur `blitz-net` (`0.2.1`) : son client suit jusqu'à dix redirections sans regarder la cible, se connecte là où le nom pointe, et ne se configure pas. Une image `https://exemple.test/a.png` pouvait donc mener à l'interface d'un routeur. `kaap-desktop` ne l'utilise plus : `GuardedFetcher` s'appuie directement sur `reqwest`, dans la version déjà verrouillée par `dioxus-native`, avec les trois contrôles ci-dessus. Il n'envoie ni cookie ni référent, n'accepte que `GET`, borne une réponse à 30 secondes et 16 Mio.

Limites connues :

- Si le système définit un mandataire HTTP (`HTTP_PROXY`, `HTTPS_PROXY`), c'est lui qui résout les noms : le contrôle de résolution ne s'applique alors pas. Le mandataire est respecté, car le contourner ferait fuiter l'adresse IP de la machine que l'utilisateur a voulu masquer.
- TLS repose sur la pile par défaut de `reqwest` (celle du système), comme le faisait `blitz-net`, et non sur `rustls` comme IMAP.
- Les redirections et la résolution ne sont pas testées contre un vrai serveur distant. Les tests portent sur les fonctions de décision, sur le refus de `localhost` par la résolution, et sur un serveur local qui ne doit recevoir aucune connexion.


### Liens

Un clic sur un lien n'ouvre rien. `LinkInterceptor` transmet l'adresse réelle à l'interface, qui l'affiche dans une boîte de dialogue. Le bouton par défaut est « Annuler ». Seul « Ouvrir dans le navigateur » appelle le navigateur du système, et seulement pour `http`, `https` et `mailto`.

La boîte de dialogue montre d'abord le **domaine réel, seul**, en grand, puis l'adresse complète. Trois avertissements peuvent s'ajouter (`kaap_desktop::link::inspect`) :

- le texte du lien se lit comme une adresse d'un autre domaine ;
- l'adresse contient un identifiant avant « @ » (`https://banque.example@autre.example/`) ;
- le domaine est en punycode (`xn--`), donc peut imiter un autre nom.

Blitz ne transmet que l'adresse du lien cliqué, pas son texte. `kaap-render` liste donc les liens du message préparé avec leur texte (`EmbeddedMail::links`), et l'état compare l'adresse cliquée à cette liste. Si plusieurs liens du message mènent à la même adresse, tous leurs textes sont examinés, et un seul texte trompeur suffit à avertir.

Limites connues : sans la liste des suffixes publics, deux domaines sont tenus pour le même site quand l'un est un sous-domaine de l'autre (`news.example.org` et `example.org`). Un mot qui ressemble à un domaine sans en être un (`Node.js`) peut déclencher l'avertissement, sauf pour les extensions de fichier courantes. Un avertissement à tort a été préféré à un avertissement manquant.

### Pièces jointes

Une partie du message est retirée de la liste des pièces jointes seulement si c'est une image que le corps HTML affiche réellement : son adresse `cid:` doit survivre à l'assainissement dans un `src` d'image ou un style en ligne. Un `Content-ID` seul ne prouve rien, plusieurs services en posent sur des pièces jointes ordinaires. Un PDF référencé par `cid:` reste listé, comme une image référencée par un simple lien.

### Lancement de la fenêtre

`kaap-desktop` n'appelle plus `dioxus_native::launch_cfg`. Le module `shell` assemble la même fenêtre avec les éléments publics de `dioxus-native` et `blitz-shell` (`DioxusDocument`, `DioxusNativeApplication`, `DioxusNativeWindowRenderer`, `WindowConfig`), en fournissant le verrou réseau et l'intercepteur de liens. Aucune version n'a changé.

### Clavier et focus

- La fonction `autofocus` de `dioxus-native` est activée. À l'ouverture, le focus est sur le premier message, ou sur la recherche si la liste est vide. Dans ce cas, les premiers messages qui arrivent le reprennent.
- Blitz n'a pas d'appel pour donner le focus. L'écran remonte donc l'élément visé avec `autofocus` quand le modèle le demande (`FocusRequest`).
- **Une demande de focus ne sert qu'une fois.** L'écran garde les clés sous lesquelles la recherche, la ligne visée et le bouton de la boîte de dialogue sont montés (`FocusKeys`). Une clé ne change que si une nouvelle demande nomme son élément. Un élément simplement redessiné, ou retiré puis remis (liste rechargée pendant une recherche), garde sa clé, ne porte pas `autofocus` et ne reprend donc jamais le focus. Avant ce changement, taper une lettre dans la recherche rechargeait la liste, et la ligne ouverte reprenait le focus à son retour.
- **Un clic rend toujours le clavier.** Blitz retire le focus à chaque clic hors d'un champ de saisie, boutons compris, et une touche pressée sans focus est remise à la racine du document, au-dessus de l'écran : les raccourcis ne répondaient plus. La racine de l'écran émet donc `RestoreFocus` à chaque clic. L'état rend le focus à la boîte de dialogue si elle est ouverte, sinon à la ligne ouverte, et attend l'arrivée de la liste si elle est en cours de lecture.
- La recherche se distingue : un clic dans son texte émet `SearchFocused` (le champ a déjà le focus et le curseur est à l'endroit du clic, rien n'est remonté), un clic sur ce qui est dessiné par-dessus (loupe, texte d'invite, capsule) émet `FocusSearch`.
- Raccourcis : J, K, les flèches et `/` (avec ou sans Maj, pavé numérique compris), sauf pendant une saisie et quand la boîte de dialogue est ouverte. Le caractère `/` n'est pas écrit dans le champ.

### Zone de lecture

- La zone de lecture est une colonne flexible qui défile. Ses enfants ont `flex-shrink: 0` : sans cela, le cadre du mail, qui a `overflow: hidden`, rétrécissait à la hauteur restante et la suite du mail devenait inaccessible.
- Le conteneur qui défile est remonté à chaque changement de message (clé égale à l'identifiant du message), parce que Blitz garde la position de défilement d'un conteneur réutilisé. « Afficher les images » et « Texte brut » gardent la position.

### Réparation de la structure pour Blitz

Blitz (`blitz-dom 0.2.4`) ne construit pas les boîtes anonymes que CSS prévoit autour des parties de tableau mal placées. `kaap_render::structure::repair` réécrit donc le fragment assaini. Chaque cas a été reproduit avec un mail fictif avant d'être corrigé.

| Structure dans le mail | Ce que fait Blitz | Réparation |
|---|---|---|
| `<table style="display:block">`, ou `display` modifié sur `tr`, `td`, `tbody` | Les lignes n'ont plus de tableau : leurs nœuds de texte sont mis en page un par un, donc **masqués et écrits sur la sortie standard**. Une cellule passée en bloc est ignorée avec son contenu. | Les balises de tableau gardent leur affichage natif (sauf `display: none`). |
| `display: table-row`, `table-row-group`, `table-header-group`, `table-footer-group`, `table-column` hors d'un tableau | Même fuite : texte masqué et écrit sur la sortie standard. | L'élément devient un bloc. |
| Texte, bloc ou tableau posé directement dans un tableau CSS ou dans une ligne | Ignoré, jamais dessiné. | Enveloppé dans une cellule, et dans une ligne si besoin. |
| `<caption>`, `display: table-caption` | Ignoré, jamais dessiné. | Affiché comme un bloc centré au-dessus du tableau. |
| `display: contents` | Traitement incomplet (noté `TODO` dans Blitz). | La déclaration est retirée. |
| `align="center"` sur `table` | Centre le contenu des cellules, pas le tableau. | Traduit en marges automatiques. |
| `align` sur `div`, `p`, titres ; valeur en majuscules | L'attribut était retiré par l'assainissement, et Blitz ne lit que les minuscules. | Attribut autorisé et mis en minuscules. `<td align="center">` et `<center>` étaient déjà gérés. |

Les espaces entre les parties d'un tableau sont retirés. Un texte non vide n'est jamais supprimé, et les espaces entre les mots sont conservés. Un test met en page chaque cas avec Blitz et vérifie que le texte y figure avec une taille non nulle. Un autre relance le binaire de test et vérifie que rien n'est écrit sur la sortie standard ni sur la sortie d'erreur, avec un témoin non réparé qui prouve que le test verrait la fuite.

### Ce que Blitz écrit dans le terminal

Relevé des `println!`, `eprintln!` et `dbg!` de `blitz-dom 0.2.4`, `blitz-html 0.2.0`, `blitz-shell 0.2.3` et `blitz-paint 0.2.1` atteignables depuis un mail.

| Endroit | Ce qui est écrit | État |
|---|---|---|
| `layout/mod.rs`, nœud de texte mis en page seul | **Le texte du nœud** (`dbg!`) | Évité par la réparation ci-dessus pour les structures connues. Rien ne garantit qu'il n'en existe pas d'autre. |
| `events/mouse.rs`, lien dont l'adresse ne se résout pas | **L'adresse du lien** | Évité : `kaap-render` ne garde un `href` que s'il est une adresse `http`, `https` ou `mailto` complète. |
| `events/mouse.rs`, clic sur un lien sans adresse | **Les attributs de l'élément** (`title`, `style`) | Évité : un `<a>` sans `href` devient un `<span>`. |
| `blitz-shell`, Alt+H puis clic | **Attributs et texte de l'élément cliqué** (`debug_log_node`) | **Non corrigé.** Raccourci de débogage codé en dur dans la fenêtre. Alt+T écrit l'arbre de mise en page, Alt+D dessine les boîtes. |
| `blitz-html`, erreurs d'analyse | Un message fixe de `html5ever`, sans contenu | Sans risque. |
| `layout/table.rs`, `document.rs` | Messages fixes | Sans risque. |
| `layout/construct.rs`, SVG illisible | Le source du SVG | Hors d'atteinte d'un mail : `<svg>` n'est pas une balise autorisée. |
| `node/element.rs`, propriété CSS inconnue | Le nom et la valeur de la propriété | Hors d'atteinte d'un mail : seulement pour les styles posés par l'interface. |

Deux points restent ouverts, sans correctif possible de notre côté sans toucher à Blitz : la fuite du premier cas pour une structure non encore identifiée, et les raccourcis Alt+H et Alt+T.

**Dette acceptée** : Blitz n'est pas modifié. Alt+H suivi d'un clic et Alt+T écrivent donc du contenu de mail dans le terminal de qui lance KAAP depuis un terminal. Un brouillon de signalement pour l'amont est dans [docs/upstream/blitz-debug-output.md](../upstream/blitz-debug-output.md), non publié.

### Limites d'un mail

Un mail vient d'un inconnu et quelques kilo-octets suffisaient à arrêter l'application. Les limites sont dans `kaap_render::limits`. Un mail qui les dépasse n'est pas perdu : son texte brut est affiché, avec un message.

**Ce qui arrêtait l'application**, chaque cas reproduit par un test :

| Cause | Effet sans limite |
|---|---|
| Éléments imbriqués | Débordement de pile dans la réparation de structure (5 000 `<div>` sur 2 Mio), puis dans Blitz. Un débordement de pile arrête le processus, rien ne le rattrape. |
| Balises de mise en forme jamais fermées | L'analyseur HTML rouvre chaque `<b>` ouvert dans chaque bloc qui suit : 27 ko donnent un million d'éléments, 83 ko en donnent neuf millions et 177 Mo de HTML. |
| Fonctions CSS imbriquées dans un `style` | Débordement de pile dans `ammonia` (`sanitize_function`) et dans notre filtre de feuilles de style. |
| `width: calc(50% - 10px)` sur une cellule de la première ligne d'un tableau | `unreachable!()` dans `blitz-dom` (`layout/table.rs`) : panique sur le fil de l'interface. |
| `colspan` dont la somme dépasse 65 535 sur une ligne | Dépassement d'un compteur 16 bits dans `blitz-dom` : panique en debug, colonnes fausses en release. |
| Image jointe référencée N fois par `cid:` | Écrite N fois dans le HTML : 2 000 références à une image de 300 ko font 800 Mo. |
| Un seul paragraphe ou un texte brut très long | Blitz met en page un texte d'un seul tenant en un temps qui croît avec le carré de sa longueur : 7 s pour 256 Kio, 133 s pour 1 Mio, en release. |

**Pile consommée par Blitz**, mesurée avec `cargo run -p kaap-ui --example stack_probe` (analyse, styles, mise en page, dessin, pointeur, libération, dans un processus par essai). Niveaux d'imbrication supportés :

| Forme | Debug, 1 Mio | Debug, 2 Mio | Debug, 8 Mio | Release, 1 Mio | Release, 8 Mio |
|---|---|---|---|---|---|
| `<div>` | 152 | 308 | 1 248 | 300 | 2 464 |
| `<table>` (4 éléments par niveau) | 33 | 68 | 276 | 128 | 1 040 |
| `<ul><li>` (2 éléments) | 76 | 154 | 624 | 150 | 1 232 |
| `display: flex` | 158 | 324 | 1 328 | 264 | 2 176 |
| `display: grid` | 42 | 87 | 352 | 212 | 1 728 |
| `<b>` | 800 | 1 632 | 6 528 | 1 824 | 14 848 |

Soit environ 6,7 ko de pile par élément en debug (24 ko pour une grille) et 3,4 ko en release. La première étape qui cède est toujours la mise en page. `ammonia`, `html5ever` et `mail-parser` ne dépendent pas de la profondeur pour leur pile : ils parcourent leurs arbres avec des listes. Le temps de `html5ever` croît en revanche avec la profondeur multipliée par la taille (151 s pour 100 000 `<div>` en debug).

**Limites retenues** :

| Limite | Valeur | Au-delà |
|---|---|---|
| Taille de la partie HTML | 2 Mio | Texte brut |
| Éléments construits par l'analyseur sur le HTML brut | 40 000 | Texte brut |
| Profondeur atteinte par l'analyseur sur le HTML brut | 1 024 | Texte brut |
| Profondeur affichée (`MAX_DEPTH`), une grille comptant pour 4 | 256 | Niveaux en trop aplatis, texte gardé |
| Profondeur relue par Blitz après réparation | 320 | Texte brut |
| Éléments affichés | 20 000 | Texte brut |
| Texte d'un mail HTML | 256 Kio | Texte brut |
| Texte mis en page d'un seul tenant | 16 Kio | Texte brut |
| Texte brut affiché | 512 Kio | Coupé, avec un message |
| Imbrication de parenthèses, crochets et accolades dans un style | 8 | Style retiré |
| Colonnes d'une ligne, étendue d'une cellule | 1 000 | Ramené à la limite |
| Images `cid:` écrites dans le HTML | 16 Mio | Références suivantes non résolues |
| Parties MIME (réglages par défaut de `mail-parser 1.1.2`) | 64 niveaux, 10 000 parties | Le reste n'est pas analysé |

- **Marge de pile** : 256 éléments demandent 1,7 à 2 Mio en debug et moins de 0,9 Mio en release. Le fil principal a 8 Mio sous Linux et macOS. Sous Windows il n'en a qu'un par défaut : `apps/kaap-desktop/build.rs` demande 8 Mio à l'éditeur de liens, et un test lit l'en-tête de l'exécutable pour le vérifier. La marge est donc d'environ 4 en debug et 9 en release. Un test affiche des mails à la limite sur une pile de 4 Mio.
- **Pourquoi 256** : une lettre d'information à 50 tableaux imbriqués compte 200 niveaux d'éléments, plus son contenu. Elle passe sans qu'un octet change, ce qu'un test vérifie pour 30, 40 et 50 tableaux.
- **Compter ce que l'analyseur construit** : le nombre de balises écrites ne dit rien du document obtenu. `shape::measure` fait tourner l'analyseur d'`ammonia` (`html5ever 0.40.1`) sur un récepteur qui compte sans rien garder, par morceaux de 32 octets, et s'arrête dès qu'une limite est franchie. La mesure est faite deux fois : sur le HTML brut avant `ammonia`, et sur le fragment final, que Blitz relit avec son propre analyseur.
- **Aplatissement** : fait sur la sortie d'`ammonia`, dans `structure`, qui n'utilise plus aucune fonction récursive (nœuds dans une liste plate, y compris pour la libération). Un élément trop profond est retiré, son contenu remonte au dernier niveau gardé, et un saut de ligne sépare le texte de deux blocs retirés.
- **Styles** : le style est maintenant lu sans échappement HTML, en suivant chaînes, échappements et les trois sortes de blocs. Auparavant un `display` placé après une chaîne contenant une parenthèse échappait à la réparation. Quand un élément porte plusieurs `display`, ou un `display` que le module ne connaît pas, une seule déclaration est laissée.
- **Texte brut** : affiché par blocs de 2 Kio coupés sur une fin de ligne, ce qui rend la mise en page proportionnelle à la longueur (0,26 s par Mio en release). Un test vérifie qu'aucune ligne ni ligne vide n'est ajoutée ou perdue aux coupes.
- **Temps de préparation** : proportionnel à la taille, vérifié par un test (huit fois plus d'éléments, moins de vingt-quatre fois le temps). Le mail le plus lent de la suite se prépare en moins d'une demi-seconde en debug.

**Ce que les limites ne règlent pas** :

- Blitz refait toute la mise en page à chaque image (la fonction `incremental` de `blitz-dom` n'est pas activée). À la limite de 20 000 éléments, une image coûte 0,1 à 0,25 s en release.
- La mise en page des tableaux imbriqués en `width="100%"`, forme habituelle des lettres d'information, croît bien plus vite que leur nombre : 15 ms pour 10 niveaux, 0,16 s pour 20, 0,66 s pour 30, 0,9 s pour 40 et 50, par image, en release. En debug c'est dix fois plus.
- Seuls les `unreachable!`, `panic!` et `todo!` de la mise en page et du dessin de Blitz ont été relus. Les `unwrap` et les accès par indice ne l'ont pas été.
- `prepare_eml` (document complet, hors de l'application) applique les limites sans aplatir ni réparer la structure.

### Sujets et noms venus d'IMAP

- `imap-proto` rend le contenu d'une chaîne entre guillemets sans retirer les échappements `\"` et `\\`, et donne le même type à un littéral, qui n'est pas échappé. Les deux ne sont plus distinguables après l'analyse.
- `unescape_imap_string` tranche sur le contenu : dans une chaîne entre guillemets, tout antislash est suivi de `"` ou `\`, tout guillemet est échappé, et il n'y a pas de saut de ligne. Des octets qui enfreignent une de ces règles viennent forcément d'un littéral et sont rendus tels quels.
- Cas ambigu restant : un littéral dont le texte ne contient que des paires `\"` ou `\\` bien formées est lu comme une chaîne entre guillemets et perd un antislash par paire. Lire le sujet dans l'en-tête brut (`BODY.PEEK[HEADER.FIELDS (SUBJECT FROM)]`) lèverait l'ambiguïté.
- S'applique au sujet, au nom, à la partie locale et au domaine des adresses.
- Messages déjà en base : la migration 4 efface les curseurs de synchronisation. La synchronisation suivante relit toutes les enveloppes et met les résumés à jour sur place. Les corps déjà téléchargés sont conservés.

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
  - Même après « Afficher les images », un mail n'atteint ni la machine ni le réseau local.
  - Un mail ne peut déclencher aucune requête avant le clic du lecteur : un test l'établit en enregistrant toutes les demandes du document, et un autre vérifie le verrou.
  - `kaap-ui` reste testable sans services, et l'état se teste sans fenêtre avec une vraie base chiffrée dans un dossier temporaire.
- **Négatives ou risques** :
  - Les mails qui dépendent de feuilles de style s'affichent plus simplement.
  - Le lancement maison devra suivre les évolutions de `dioxus-native`.
  - Une image distante bloquée laisse un espace vide, sans texte de remplacement.
  - Les images servies depuis le réseau local (messagerie interne d'entreprise) ne s'affichent pas. Aucun réglage ne lève ce refus dans cette version.
  - La réparation de structure change la mise en page de quelques mails : un tableau en `display: block` reste un tableau, des cellules empilées par `display: block` restent côte à côte.
  - La première synchronisation après la migration 4 relit toutes les enveloppes de la boîte.
  - Un mail HTML légitime très lourd (plus de 20 000 éléments, plus de 256 Kio de texte, ou un paragraphe de plus de 16 Kio) s'affiche en texte brut.
  - Une cellule de tableau dont la largeur est calculée (`calc()`, `min()`...) prend la largeur de son contenu.
  - Raccourcis de débogage de Blitz (Alt+H, Alt+T) : dette acceptée, voir plus haut.
- **Suivi** :
  - Publier le signalement en amont sur les écritures de contenu dans le terminal, une fois le brouillon relu.
  - Signaler en amont les deux paniques de `layout/table.rs` et essayer la fonction `incremental` de Blitz.
  - Enregistrement des pièces jointes et mémorisation du choix « Afficher les images », dans une PR à part.
  - Implémenter `OutboxStore` en SQLite pour proposer « lu », « favori », « archiver » et « supprimer ».
  - Indexer le corps des messages téléchargés.
  - Relance automatique de la synchronisation après une erreur.
  - Écran d'accueil, restauration par code de récupération et réglages (PR suivante), qui remplaceront les messages renvoyant à `kaap-cli`.

## Mesures

Relevées sur 5 000 messages générés dans une base temporaire, avec `cargo run --release -p kaap-desktop --example inbox_bench`. Voir la description de la PR pour les chiffres de la machine de développement.

# 0014 : Composants d'interface, jetons de thème et limites de Blitz

- **Statut** : Accepté
- **Date** : 2026-12-29

## Contexte et problème

L'interface desktop de KAAP se construit à partir de maquettes Figma ([docs/design/mockups](../design/mockups/)) avec Dioxus Native ([ADR-0002](0002-dioxus-native-ui.md)). Dioxus Native s'appuie sur Blitz, dont le support CSS et DOM est partiel. Bâtir des écrans sur une propriété absente donnerait une interface fausse sans erreur de compilation.

Il faut donc fixer trois choses avant les écrans : d'où viennent les couleurs, comment les composants sont écrits, et quelles limites de Blitz s'appliquent à la version verrouillée (`dioxus-native 0.7.10`, `blitz-dom 0.2.4`, `blitz-paint 0.2.1`, `stylo 0.8.0`, `taffy 0.9.2`).

## Décision retenue

### Jetons de thème typés, une seule source

- La palette vit dans `crates/kaap-ui/src/theme.rs` (`Token`, `ThemeMode`, `ThemeChoice`). Les propriétés CSS `--kaap-*` et les fichiers `assets/brand/colors/kaap-tokens.css` et `kaap-tokens.json` en sont générés (`cargo run -p kaap-ui --example export_tokens`). Un test échoue si les fichiers divergent.
- Trois choix de thème : sombre, clair, système. Le choix système repose sur `@media (prefers-color-scheme)`, que Blitz évalue à partir du thème de la fenêtre.
- La feuille `components.css` n'utilise que des jetons : un test refuse toute couleur écrite en dur et toute propriété inconnue.
- Chaque couple texte et fond utilisé est déclaré dans `CONTRAST_PAIRS`. Un test vérifie qu'il atteint 7:1 dans les deux thèmes. Un contrôle désactivé garde lui aussi 7:1 (`text-muted` sur `bg-hover`).
- Jetons ajoutés à la palette de marque : fonds et bordures des bannières d'erreur et d'avertissement (valeurs des maquettes), `bg-on-accent-tint` pour la capsule de raccourci (calculé par composition) et `focus-gap` pour l'espace de l'anneau de focus.

### Composants

- `kaap-ui` expose des composants de présentation : ils reçoivent des valeurs et émettent des rappels. Aucun accès au stockage, au trousseau ni au réseau.
- Chaque état interactif existe aussi comme classe (`is-hover`, `is-pressed`, `is-focus`), ce qui permet à la galerie de montrer tous les états sans pointeur.
- La galerie est un exemple cargo (`gallery`, fenêtré, et `gallery_snapshot`, rendu en PNG sans fenêtre), avec des libellés neutres. Elle n'ouvre ni profil ni trousseau.
- Icônes Phosphor (MIT), seuls les SVG utilisés sont embarqués.

### Limites de Blitz et contournements

Chaque ligne a été vérifiée dans le code source de la version verrouillée, puis par rendu ou par test.

| Sujet | Constat | Contournement |
|---|---|---|
| Grille CSS | Prise en charge (`taffy` avec `grid`). Une colonne `1fr` ne rétrécit pas sous son contenu. Une ligne laissée implicite prend la hauteur de son contenu, même si la grille a une hauteur fixe : les colonnes s'arrêtent alors avant le bas de la fenêtre. | `minmax(0, 1fr)` pour les colonnes, et `grid-template-rows: minmax(0, 1fr)` pour une grille qui doit remplir sa hauteur. Un test mesure les trois colonnes de la boîte de réception avec 0, 1 et 50 messages. |
| Ellipse | `text-overflow` n'existe pas : une ligne trop longue est seulement coupée. | `overflow: hidden` et raccourcissement en Rust sur un budget de caractères (`ellipsize`). |
| Pseudo-classes | `:hover`, `:active`, `:focus` et `:checked` fonctionnent. `:focus-visible`, `:focus-within`, `:disabled` et `:placeholder-shown` ne correspondent jamais. | Anneau de focus sur `:focus`, états par classes. |
| Événements de focus | Blitz n'émet ni `focus` ni `blur` vers Dioxus. | Le champ `input` porte lui-même la bordure et l'anneau, les icônes sont posées autour. |
| Focalisabilité | Elle est calculée à la création de l'élément, avant que Dioxus ne pose les attributs. `tabindex` et `disabled` sont donc sans effet : seuls `button`, `input` et les liens sont focalisables, et ils le restent. | Un contrôle désactivé est rendu avec une autre balise (`span`), il sort ainsi de l'ordre de tabulation. |
| Tabulation | `Tab` passe au contrôle suivant dans l'ordre du document. Il faut qu'un contrôle ait déjà le focus. `Maj+Tab` n'existe pas. | La fonctionnalité `autofocus` de `dioxus-native` donnera le focus initial avec les écrans. `Maj+Tab` reste une dette. |
| Activation au clavier | `Entrée` et `Espace` ne déclenchent pas de clic sur un bouton. | Chaque composant de type bouton traite ces deux touches. |
| Texte d'invite | L'attribut `placeholder` n'est pas dessiné, et `pointer-events` n'existe pas. | Le composant dessine son texte d'invite sous un `input` transparent, pour que le clic atteigne le champ. |
| Champ secret | `type="password"` n'est pas masqué : le texte est dessiné en clair. Le curseur est dessiné en noir, et la sélection suit la largeur réelle des caractères. `Ctrl+C` et `Ctrl+X` copient depuis n'importe quel champ, mot de passe compris. | Le vrai texte n'est jamais donné au dessin : le champ a une taille de police et un interligne nuls et une couleur transparente, ce qui supprime aussi le curseur et la sélection de Blitz. Le composant dessine un point de largeur fixe par caractère et son propre curseur après le dernier point. Copier et couper sont annulés, coller reste possible. Le secret n'est dans aucun nœud de texte. Un test compare les pixels de deux secrets de même longueur, au repos, avec le focus, avec tout sélectionné et pendant la saisie. |
| Curseur des champs | Le curseur de saisie est toujours noir, quelle que soit la couleur du texte. | Un champ en cours de saisie prend un fond clair dans les deux thèmes (jetons `field-active-bg`, `field-active-text` et `field-active-muted`), appliqué au champ de recherche : le curseur noir s'y voit. Le texte d'invite, la loupe et la capsule du raccourci prennent `field-active-muted`, à 7:1 sur ce fond. Blitz n'ayant pas `:focus-within`, ces éléments suivent le champ dans le document et un sélecteur de frère (`:focus ~`) les recolore. Un test de rendu le vérifie en thème sombre. Les autres champs ordinaires suivront avec leurs écrans. Le champ secret dessine son propre curseur. |
| Police des champs | Un `input` ne reçoit que la taille, l'interligne et la couleur. La famille et la graisse sont ignorées. | Aucun : le texte saisi utilise la police sans empattement du système. |
| Polices embarquées | `@font-face` n'est chargé que depuis une feuille liée, pas depuis un `<style>`. La famille déclarée est ignorée, la police garde son nom interne. Le format doit être écrit `format("ttf")`. | Feuille de polices en `<link>` avec une URL `data:`, et une pile de polices par graisse (`--kaap-font-sans-semibold`, etc.). |
| SVG | Le SVG en ligne est rendu par `usvg`, sans lien avec le CSS : `currentColor` n'est pas résolu. | Chaque icône est émise deux fois, une par thème, avec sa couleur. La feuille montre la bonne. |
| Anneau de focus | `outline` est dessiné sur le bord de l'élément, `outline-offset` est ignoré. Une ombre sans flou n'est pas dessinée du tout. Une ombre interne avec étalement remplit tout l'élément. Un `input` et un élément en `overflow: hidden` coupent leurs propres ombres. | Anneau en deux ombres externes avec un flou de 0,3 px : 2 px de `focus-gap`, puis 2 px d'accent. Les champs et les lignes de message, jamais remplis d'accent, gardent un `outline` de 2 px. L'état pressé du bouton principal utilise une bordure. Des tests de rendu vérifient l'espace, l'épaisseur et le contraste de 3:1. |
| Peinture | `blitz-paint` tient ses compteurs de calques dans des variables globales : deux peintures simultanées dans le même processus se corrompent. | Les tests peignent sous un verrou. L'application n'a qu'un fil de rendu. |
| Transitions | Les transitions de couleur fonctionnent. `prefers-reduced-motion` ne correspond jamais, ni dans un sens ni dans l'autre. | Transitions de 120 ms sur les couleurs seulement, retirées sous `prefers-reduced-motion: reduce` pour les moteurs qui le gèrent. |
| Accessibilité | L'arbre AccessKit est construit à partir du nom des balises et du texte. `role` et `aria-*` ne sont pas lus. | Balises natives (`button`, `input`, `h1`, `section`), et texte masqué (`k-sr-only`) dans les contrôles sans libellé visible. Les attributs ARIA restent écrits pour l'avenir. |
| Propagation des événements | Blitz remet l'événement à chaque ancêtre tour à tour, et Dioxus le fait remonter à chaque fois : un gestionnaire posé sur un ancêtre s'exécute une fois par ancêtre intermédiaire. | Le gestionnaire de raccourcis de l'écran arrête la propagation dès son premier appel. Les actions par défaut (saisie, Tab) ne sont pas touchées. |
| Donner le focus | Aucun appel ne donne le focus à un élément (`onmounted` n'est pas implémenté). Quand l'élément qui porte le focus disparaît, le clavier ne répond plus. `autofocus` agit à chaque création de l'élément : un élément retiré puis remis reprend le focus. | Fonction `autofocus` de `dioxus-native` : l'élément visé est remonté avec `autofocus` quand le modèle de vue le demande. Chaque demande n'est servie qu'une fois, par des clés de montage tenues par l'écran ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). Un contrôle n'est jamais désactivé pendant qu'il peut porter le focus. |
| Clic et focus | Un clic hors d'un champ de saisie retire le focus, y compris sur un bouton. Une touche pressée sans focus est remise à l'élément racine du document, au-dessus de l'application : aucun gestionnaire Dioxus ne la voit. `Tab` ne fait rien non plus sans focus. | La racine de l'écran demande le focus à chaque clic (`RestoreFocus`). |
| Colonne flexible qui défile | Un enfant avec `overflow: hidden` rétrécit à la place restante au lieu de déborder : la zone ne défile pas. La position de défilement d'un conteneur réutilisé est gardée. | `flex-shrink: 0` sur les enfants, et conteneur remonté quand son contenu change de nature. |
| Tableaux | Pas de boîtes anonymes : une partie de tableau mal placée perd son texte, ou le fait écrire sur la sortie standard. `align="center"` sur `table` centre le contenu, pas le tableau. | Réparation du fragment dans `kaap-render` ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |
| Position de défilement | Les zones `overflow: auto` défilent, mais la position n'est pas remontée à Dioxus. | Liste paginée plutôt que virtualisée ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |
| `text-transform` | Sans effet. | Les intitulés en capitales sont écrits en capitales. |
| Réseau et liens | `launch_cfg` impose un fournisseur réseau qui télécharge tout et un fournisseur de navigation qui ouvre les liens sans les montrer. | Lancement de la fenêtre assemblé dans `kaap-desktop`, avec un verrou réseau et un intercepteur de liens ([ADR-0015](0015-inbox-screen-wiring-and-mail-isolation.md)). |

### Écarts sur les couleurs

- **Capsule de raccourci en thème clair** : le cahier des charges demandait 20 % de `text-on-accent` sur le bouton principal. Le texte blanc n'y atteint que 5,3:1. La teinte est fixée à 8 %, la plus forte qui garde 7:1 (7,2:1), valeur validée. Le thème sombre garde les 16 % demandés.
- **`bg-hover` en thème clair** : `E2E5EA` au lieu de `EEF0F3`, qui était identique à `bg-sidebar` et rendait invisibles le survol et la sélection d'un dossier.

## Alternatives envisagées

### Bibliothèque de composants existante (Rust/UI, composants Dioxus pour le web)
- **Avantages** : composants prêts, cohérence avec d'autres projets.
- **Inconvénients** : ces bibliothèques reposent sur Tailwind, sur des API du navigateur ou sur JavaScript, absents de Blitz. Les limites ci-dessus (focus, texte d'invite, SVG) imposent de toute façon des composants écrits pour Blitz.

### Fichier CSS comme source des jetons
- **Avantages** : lisible par un outil de design, pas de génération.
- **Inconvénients** : pas de test de contraste possible sans relire le CSS, et les couleurs des icônes doivent être connues en Rust. La palette typée sert les deux besoins.

### Cases à cocher et interrupteurs natifs de Blitz
- **Avantages** : rôle d'accessibilité exact pour `input type="checkbox"`.
- **Inconvénients** : leur dessin est fixé par Blitz et ne suit ni les jetons ni les maquettes.

### Icônes en police d'icônes
- **Avantages** : la couleur suivrait le CSS, une seule copie par icône.
- **Inconvénients** : une police de plus à embarquer en entier, alors que seules quelques dizaines d'icônes servent.

## Conséquences

- Les écrans peuvent s'appuyer sur des composants dont chaque état est visible dans la galerie, dans les deux thèmes.
- Dettes acceptées : pas de `Maj+Tab`, police du système dans les champs de saisie, ellipse approximative, curseur noir dans les champs ordinaires, rôles ARIA non transmis aux lecteurs d'écran, mouvement réduit non détecté. Le focus initial sera traité avec la fonctionnalité `autofocus` de `dioxus-native`.
- Dans un champ secret, le curseur dessiné reste après le dernier point : les flèches déplacent le vrai curseur sans que cela se voie. La valeur du secret reste dans l'attribut `value` de l'élément en mémoire, comme pour tout champ contrôlé, mais elle n'est ni dessinée ni exposée à l'arbre d'accessibilité, qui ne lit que les nœuds de texte.
- Chaque icône produit deux nœuds SVG. Une liste longue devra être virtualisée ou paginée.
- À chaque montée de version de Dioxus ou de Blitz, relire ce tableau : plusieurs contournements pourront être retirés. Les tests de `crates/kaap-ui/tests/gallery_dom.rs` signalent les changements de comportement sur le focus, le clavier et le survol.
- Aucune nouvelle crate n'entre dans le verrou : les outils de rendu hors fenêtre (`dioxus-native-dom`, `blitz-paint`, `anyrender`, `anyrender_vello_cpu`, `png`, `keyboard-types`) y étaient déjà, tirés par `dioxus-native`. Ils ne sont utilisés que par les exemples et les tests de `kaap-ui`.

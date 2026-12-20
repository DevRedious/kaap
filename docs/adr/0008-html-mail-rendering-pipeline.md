# 0008 : Pipeline de rendu des emails HTML (`kaap-render`)

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

Les emails HTML reçus sont des documents non fiables, souvent générés avec des gabarits legacy (tableaux imbriqués, `DOCTYPE XHTML` non conformes, attributs `mso-*`, pixels de suivi, polices web distantes). Le spike Blitz ([rapport du spike](../spikes/2026-12-blitz-mail-rendering.md)) a mis en évidence plusieurs pièges concrets (sniffing XML par `from_markup`, espaceurs écrasés, boutons `table-cell`, séparateurs, substitution des polices Windows vers Linux) qui nécessitent un pipeline strict et isolé dans le crate `kaap-render`.

## Décision retenue

Tout email passe par le pipeline séquentiel suivant dans `kaap-render`, sans dépendance directe au shell applicatif :

1. **Extraction MIME (`mail-parser`)** : récupération de la partie `text/html`, ou conversion sûre de `text/plain` en HTML minimal.
2. **Résolution `cid:`** : remplacement des références `cid:` des pièces inline par des `data:` URI.
3. **Assainissement HTML et CSS** : suppression de tout contenu actif et de toute référence réseau dangereuse.
4. **Normalisation Blitz** : réécriture ciblée des motifs CSS/HTML qui cassent sous Blitz.
5. **Construction DOM** : appel exclusif à `HtmlDocument::from_html` (jamais `HtmlDocument::from_markup`, qui classe à tort les `DOCTYPE XHTML 1.0` en XML via `xml5ever`).

### Assainissement (`ammonia` + filtrage CSS dédié)

- Aucun JavaScript (`<script>`, gestionnaires `on*`, URL `javascript:`/`data:text/html`) et aucun formulaire actif (`<form>`, `<input>` soumis à l'extérieur, `<iframe>`, `<object>`, `<embed>`).
- **Choix technique pour `<style>` et `style="..."`** : la crate `ammonia` (`4.2.6`, `MIT OR Apache-2.0`) sait conserver l'attribut `style` et filtrer ses propriétés CSS par liste blanche via `filter_style_properties`. En revanche, `ammonia` place par défaut `"style"` dans `clean_content_tags` et ne fournit aucun assainisseur pour le contenu CSS d'une balise `<style>` (retirer `"style"` de `clean_content_tags` exposerait à `@import url(...)` ou des fuites par sélecteurs).
- **Solution retenue** : utiliser `ammonia` pour le nettoyage structurel DOM et les attributs `style="..."` (avec `filter_style_properties`), couplé à une extraction et un filtrage dédié du contenu des balises `<style>` via un parseur CSS (`cssparser` ou `lightningcss`) qui supprime `@import`, neutralise toute `url(...)` hors `data:image/` quand le réseau est bloqué et ne conserve que les règles sûres (`@media`, sélecteurs de classe/type, propriétés autorisées).

### Contrôle réseau, images bloquées et liens

- **Réseau bloqué par défaut** : un `NetProvider` local (`LocalOnlyNetProvider`) n'autorise que le schéma `data:` et rejette immédiatement toute requête `http://`, `https://` ou `file://` (images distantes, feuilles de style externes, polices web, pixels de suivi). L'utilisateur peut autoriser le chargement distant ponctuellement par message ou de façon mémorisée par expéditeur.
- **Images bloquées** : chaque `<img>` bloquée conserve ses dimensions déclarées (`width`/`height` ou ratio réservé) et affiche un cadre neutre contenant son texte `alt`. Un bandeau au-dessus du message indique le nombre d'éléments distants bloqués avec une action explicite « Afficher ».
- **Liens** : aucun lien n'est préchargé ni suivi dans l'application ; le clic affiche l'URL cible réelle (avec détection des liens trompeurs ou homographes) avant ouverture dans le navigateur système.

### Alias de polices dans `kaap-render`

`fontique` (`0.14.0`) interrompt sa résolution de police `fontconfig` dès que le nom substitué diffère du nom demandé, ce qui remplace `Arial`/`Helvetica` par `Noto Sans` au lieu de `Liberation Sans` et décale les retours à la ligne face à Firefox. Les polices web étant bloquées par défaut, `kaap-render` injecte une table d'alias via une feuille de style utilisateur (`UserAgentStylesheet`) ou réécriture CSS :

- `Arial`, `Helvetica` -> `Liberation Sans`, `Arimo`, `sans-serif`
- `Times`, `Times New Roman`, `Georgia` -> `Liberation Serif`, `Tinos`, `serif`
- `Courier`, `Courier New` -> `Liberation Mono`, `Cousine`, `monospace`

En cas d'embarquement de polices de repli dans l'installeur (plateformes dépourvues de polices métriques équivalentes), la famille Crosextra (`Arimo`, `Tinos`, `Cousine`, licence `Apache-2.0`) est préférée à `Liberation` (`SIL Open Font License 1.1`), conformément à la préférence de licence du projet.

### Règles du normaliseur (par priorité) et cas de non-régression

Chaque règle est couverte par un test unitaire de non-régression sur un fragment HTML minimal anonymisé :

1. **Espaceurs (`td` avec `height` + `max-height`, gabarit transactionnel type Stripe)** : priorité maximale (impact direct sur factures et reçus). Lorsque un `<td>` possède un attribut ou une propriété `height` > `1px` et `max-height: 1px` (ou inférieur à `height`), le normaliseur supprime `max-height` pour éviter l'écrasement à `1px` sous CSS Grid.
   - *Test minimal* : `<table width="600"><tr><td height="32" style="height:32px;max-height:1px;font-size:1px;line-height:1px;">&nbsp;</td></tr></table>`.
2. **Boutons (`display: table-cell` avec `height` fixe, gabarit CTA)** : sur tout élément `display: table-cell` contenant du texte ou des enfants visibles et ayant un `height` inférieur à la hauteur de ligne ou au contenu, le normaliseur convertit `height` en `min-height`.
   - *Test minimal* : `<a style="display:table-cell;height:5px;padding:16px 40px;line-height:22px;">Action</a>`.
3. **Séparateurs et filets** : diagnostic isolé de 5 cas minimaux face à Blitz :
   - *Bordure `rgba(...)` sur `<td>`* : rendue correctement par Blitz ; aucune réécriture requise.
   - *Bordure sur `<tr>` (`border-bottom`/`border-top` avec `border-collapse: collapse`)* : ignorée par Blitz ; **corrigée dans le normaliseur** (propagation des bordures de `<tr>` aux `<td>` enfants) **et à remonter comme bug Blitz**.
   - *`border-collapse: collapse` avec bordures mixtes sur `<td>`* : **bug Blitz confirmé** ([blitz#386](https://github.com/DioxusLabs/blitz/issues/386), [taffy#467](https://github.com/DioxusLabs/taffy/issues/467)), qui applique les bordures de la première cellule à toute la table ; contournement partiel dans le normaliseur (`border-collapse: separate; border-spacing: 0` lorsque les bordures diffèrent) et suivi amont.
   - *`table width="100%"` dans une cellule et séparateur 3 colonnes (`32px | auto | 32px`)* : si aucune ligne du même tableau ne fixe la colonne centrale à `100%`, CSS Grid comprime le filet au centre ; **corrigé dans le normaliseur** (ajout de `width: 100%` sur la cellule centrale d'une ligne séparatrice) **et lié à `taffy#467`**.
   - *`<td>` `border-top` sans `border-collapse`* : rendu correctement par Blitz ; aucune réécriture requise.
   - *Tests minimaux* : un fragment HTML dédié par cas ci-dessus vérifiant l'attribut/CSS normalisé (propagation `<tr> -> <td>`, `width: 100%` sur séparateur 3 colonnes, `separate` sur bordures hétérogènes).
4. **`mix-blend-mode`** : suppression de `mix-blend-mode` et neutralisation des règles `@supports (mix-blend-mode: ...)` pour préserver la visibilité des logos de repli.
   - *Test minimal* : `<style>@supports (mix-blend-mode: difference){.a{display:block}.b{display:none}}</style><img class="a" style="mix-blend-mode:difference;display:none"><img class="b">`.

## Alternatives envisagées

### Passer le HTML brut directement à `HtmlDocument::from_html`
- **Avantages** : aucune maintenance d'un normaliseur ni d'un filtre CSS.
- **Inconvénients** : expose aux régressions visuelles identifiées (factures aux cartes collées, CTA écrasé, logos disparus) et laisse passer des balises `<style>` ou attributs non assainis.

## Conséquences

- Les règles d'assainissement et de normalisation vivent exclusivement dans `kaap-render`, testables unitairement sans interface graphique.
- Toute montée de version de Blitz s'accompagne d'une vérification visuelle sur le corpus de test pour retirer les règles du normaliseur devenues inutiles dès que Taffy/Blitz corrigent les bugs amont.

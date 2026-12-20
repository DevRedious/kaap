# Spike technique : rendu des emails HTML avec Blitz

- **Date** : 2026-12-20
- **Environnement** : Nobara Linux 43, KDE Plasma sous Wayland (`WAYLAND_DISPLAY=wayland-1`), `rustc 1.100.1`.
- **Moteur évalué** : `DioxusLabs/blitz` (`0.3.0-beta.8`) avec `mail-parser 1.0.6` (`MIT OR Apache-2.0`).
- **Référence** : Mozilla Firefox `161.0` en mode headless (`--headless --no-remote` avec profil jetable, `MOZ_CRASHREPORTER_DISABLE=1`) à `800px` de large.

## 1. Méthode et outillage

Un binaire autonome `mail-view` (Rust édition `2024`, sans moteur JavaScript) a été développé hors du dépôt KAAP pour tester la chaîne complète de rendu sur des fichiers `.eml` :

1. Extraction de la partie `text/html` (ou repli vers `text/plain` échappé en HTML) via `mail-parser`.
2. Résolution des références `cid:` des pièces MIME inline vers des `data:` URI.
3. Blocage par défaut de toutes les requêtes réseau (`http://`, `https://`, CSS externes, polices web, pixels de suivi) via un `NetProvider` n'autorisant que `data:`, avec une option `--allow-remote` pour mesurer le rendu complet.
4. Rendu hors écran à `800px` de large via `blitz-paint` et `anyrender_vello_cpu` (`--screenshot`), accompagné de la mesure du pic mémoire (`VmHWM` dans `/proc/self/status`), du temps de rendu et d'un contrôle de l'arbre AccessKit (`--check-a11y`).

Sur la même machine KDE Wayland, `cargo run -rp browser` (le navigateur Dioxus Native du dépôt Blitz) compile et démarre sans erreur.

## 2. Corpus anonymisé et grille d'évaluation

Le corpus est constitué de 12 fichiers `.eml` couvrant les familles d'emails rencontrées en production, sans données personnelles ni captures conservées dans le dépôt. Barème de notation visuelle face à Firefox headless (`800px`) :

- `0` : illisible ;
- `1` : lisible mais cassé (élément majeur inutilisable ou structure fortement dégradée) ;
- `2` : petits écarts visuels n'empêchant pas la lecture ;
- `3` : fidèle à la référence Firefox.

Les cas `01` à `09` proviennent d'une reconstruction sans pièces `cid:` : l'absence d'images en mode local sans `--allow-remote` correspond au comportement attendu et n'est pas comptabilisée comme défaut du moteur.

| Identifiant | Type d'email | Note | Temps (local / distant) | RAM VmHWM (local / distant) | Constat visuel et défauts observés |
|---|---|---:|---:|---:|---|
| `01` | Newsletter grand public multi-blocs | **3/3** | 61 ms / 224 ms | 37,7 / 52,6 MiB | Tableaux imbriqués, boutons arrondis et blocs colorés fidèles. 14 requêtes distantes bloquées en local. |
| `02` | Email promotionnel (bouton CTA en `table-cell`) | **1/3** | 35 ms / 446 ms | 35,2 / 93,0 MiB | Le bouton CTA principal est écrasé en une fine barre horizontale de `5px` (`display: table-cell; height: 5px` appliqué comme hauteur fixe). |
| `03` | Email promotionnel thème sombre | **3/3** | 45 ms / 308 ms | 39,1 / 75,8 MiB | Dégradés radiaux, ombres portées, grille de fond, puces numérotées et polices web chargées fidèlement en mode distant. |
| `04` | Newsletter éditoriale multi-colonnes | **3/3** | 41 ms / 151 ms | 40,9 / 68,2 MiB | Grille 3 colonnes, images arrondies, boutons et pied de page fidèles (`2265 px` contre `2256 px` sous Firefox). |
| `05` | Newsletter événementielle (grille 4 colonnes) | **3/3** | 74 ms / 252 ms | 48,1 / 154,3 MiB | Fidèle avec `from_html` : grille 4 colonnes alignée, preheader masqué, webfont chargée. Écart mineur : un emoji affiché en monochrome. |
| `06` | Changelog produit SaaS | **2/3** | 52 ms / 399 ms | 45,5 / 145,7 MiB | Corps, cartes et listes à puces fidèles, mais le logo d'en-tête disparaît sous l'effet de `@supports (mix-blend-mode: difference)` et du support partiel de `mix-blend-mode`. |
| `07` | Notification forge logicielle | **3/3** | 48 ms / 281 ms | 34,2 / 38,0 MiB | Mise en page, texte et liens identiques à Firefox. |
| `08` | Annonce technique produit | **3/3** | 43 ms / 197 ms | 35,3 / 128,4 MiB | Bloc code et images de graphiques fidèles (`1939 px` identique), écart mineur sur un emoji rendu en monochrome. |
| `09` | Newsletter éditoriale longue (121 tables) | **2/3** | 39 ms / 345 ms | 51,7 / 97,1 MiB | Structure et contenu fidèles, mais les icônes sociales du pied de page (`table` en `display:inline;float:left`) sont alignées à gauche au lieu d'être centrées. |
| `10` | Fixture synthétique `multipart/related` (`cid:`) | **3/3** | 26 ms / 26 ms | 32,0 / 34,2 MiB | Logo bleu foncé en haut, bannière bleu clair et petit logo répété en signature rendus à l'identique en local comme en distant (`0` requête réseau). |
| `11` | Email Outlook brut (conditionnels MSO, media queries, pixel) | **3/3** | 33 ms / 243 ms | 34,5 / 68,7 MiB | Fidèle (`1507 px` identique à Firefox), commentaires conditionnels Outlook ignorés proprement. En mode local, les 8 requêtes distantes (CSS, images et pixel de suivi) sont toutes bloquées. |
| `12` | Note de crédit transactionnelle brute avec PDF joint | **1/3** | 59 ms / 794 ms | 36,6 / 43,3 MiB | Pièce jointe PDF bien détectée hors du corps, mais rendu cassé : espaceurs `<td height="58" style="max-height:1px">` écrasés à 1 px supprimant toute marge verticale des cartes, titre ne revenant pas à la ligne et chevauchant l'icône, séparateurs rendus en segments centrés au lieu de pleine largeur. |

Bilan : **8 mails à 3/3**, **2 mails à 2/3**, **2 mails à 1/3**, **0 mail à 0/3**.

## 3. Performances et empreinte binaire

- **Temps de rendu hors écran** (layout, `paint_scene` et rasterisation CPU) :
  - mode local (réseau bloqué) : **26 ms à 74 ms** (médiane à **43,5 ms**) ;
  - mode distant (`--allow-remote`, incluant le chargement HTTP des images/CSS) : **26 ms à 794 ms**.
- **Consommation mémoire (`VmHWM` pic RSS)** :
  - mode local : **32,0 MiB à 51,7 MiB** ;
  - mode distant : **34,2 MiB à 164,1 MiB** (pic lors du décodage d'images haute résolution sur le cas `05`).
- **Taille du binaire `mail-view` en release** :
  - profil release par défaut (non strippé) : **47 Mio** ;
  - profil release optimisé (`strip = true`, `lto = "thin"`) : **36 942 144 octets** (**36 Mo** affichés par `ls -lh`, environ **35,2 MiB**).

## 4. Pièges techniques identifiés

### `HtmlDocument::from_markup` contre `HtmlDocument::from_html`

La méthode `HtmlDocument::from_markup` (utilisée dans les exemples de Blitz) inspecte le début du document et bascule sur le parseur XML strict `xml5ever` dès qu'elle repère la sous-chaîne `XHTML` dans un `DOCTYPE`. De nombreux emails `text/html` déclarent encore `<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN"...>` sans être du XML valide. Avec `from_markup`, les cas `05`, `06` et `12` ont affiché les balises `<style>` et `<title>` comme du texte visible et cassé leurs listes et tableaux. L'appel direct à `HtmlDocument::from_html` corrige entièrement ce comportement.

### Émulation des tableaux par CSS Grid

Blitz s'appuie sur Taffy qui émule `display: table` via CSS Grid ([taffy#467](https://github.com/DioxusLabs/taffy/issues/467), [blitz#256](https://github.com/DioxusLabs/blitz/issues/256)). Plusieurs écarts typiques des gabarits d'emails en découlent :

- `max-height: 1px` sur un `<td>` possédant `height="58"` est ignoré par Firefox (car `max-height` ne s'applique pas aux cellules de tableau) mais appliqué par CSS Grid, écrasant les marges verticales (`12`) ;
- `height` sur `display: table-cell` agit comme hauteur fixe et non minimale (`02`) ;
- `border-collapse: collapse` suppose des bordures uniformes copiées depuis la première cellule ([blitz#386](https://github.com/DioxusLabs/blitz/issues/386)) ;
- les bordures posées directement sur `<tr>` sont ignorées ;
- dans une ligne séparatrice à 3 colonnes (`32px | auto | 32px`) sans cellule `width: 100%` dans le même tableau, CSS Grid comprime la colonne centrale au lieu de l'étirer (`12`).

### Polices de substitution (`fontique`)

Sous Linux, `fontconfig` associe `Arial` à `Liberation Sans` (`fc-match Arial`), ce qui donne à Firefox des métriques identiques à Windows. Toutefois, l'inspection de `fontique` (`0.14.0`, `backend/fontconfig.rs`) montre que sa recherche par nom de famille s'interrompt dès que la police renvoyée par `fontconfig` porte un nom différent de celui demandé (`if family_name != name.name() { break; }`). Blitz retombe donc sur la police générique `sans-serif` (`Noto Sans`), ce qui modifie les largeurs de ligne par rapport à Firefox.

### Emojis couleur et accessibilité

- **Emojis couleur** : `vello`, `vello_cpu` et `glifo` prennent en charge les polices `COLR`/`CPAL` (comme `Noto-COLRv1.ttf` présent sur Nobara) et les bitmaps `CBDT`/`sbix`. Plusieurs emojis (`🎨`, `✅`) s'affichent bien en couleur, mais d'autres (`❤️`, `💰`, `✨`) apparaissent en glyphes monochromes lorsque `parley`/`fontique` trouve un glyphe texte correspondant dans une police de symboles placée plus haut dans la chaîne de repli. Ce comportement est suivi dans [blitz#308](https://github.com/DioxusLabs/blitz/issues/308) et [parley#492](https://github.com/linebender/parley/issues/492).
- **Accessibilité (AccessKit)** : l'inspection de `blitz-dom/src/accessibility.rs` et les exécutions `--check-a11y` confirment que les textes (`Role::TextRun` avec `set_value`), liens, titres, listes et tableaux sont exposés à AT-SPI2 via `accesskit_xplat`. En revanche, les boîtes englobantes (`set_bounds`) ne sont pas renseignées, l'attribut `alt` non vide des images n'est pas repris dans `set_label`, et les tableaux imbriqués génèrent de nombreux `TextRun` blancs (`631` `TextRun` dont `26` non vides sur `12`). Ce chantier est suivi dans [blitz#262](https://github.com/DioxusLabs/blitz/issues/262).

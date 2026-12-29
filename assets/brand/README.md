# KAAP, kit de marque v1.0

KAAP = **Keep All Accounts Private**.

## Contenu

| Dossier | Contenu |
|---|---|
| `icon/` | Icône d'app. `kaap-icon-rich-*` : version riche 240 px (app, site). `*-64` : riche. `*-32` et `*-16` : version épurée sans K, pour les petites tailles. SVG et PNG, sombre et clair. |
| `wordmark/` | Wordmark KAAP seul, assemblage horizontal (enveloppe sans K + KAAP), assemblage vertical. SVG et PNG, sombre et clair. |
| `banners/` | `kaap-social-preview` : image de partage GitHub (1280 x 640). `kaap-readme-header-*` : en-tête du README (1600 x 400, PNG en x2). |
| `master/` | `kaap-k-master.svg` : le K de référence (version C, coins extérieurs arrondis, creux pointus). |
| `colors/` | Jetons de couleur en CSS (`kaap-tokens.css`) et JSON (`kaap-tokens.json`). Fichiers générés depuis `crates/kaap-ui/src/theme.rs` (`cargo run -p kaap-ui --example export_tokens`), à ne pas modifier à la main. Chaque couple texte et fond utilisé par l'interface atteint un contraste de 7:1. |
| `fonts/` | Atkinson Hyperlegible Next (400, 500, 600) et Mono (400, 500), sous licence OFL. Sous-ensemble latin. |

## Règles d'usage

- **Icône seule** (avec le K) : app, barre des tâches, favicon. En dessous de 48 px, utiliser la version épurée.
- **Assemblage** : toujours l'enveloppe **sans** K à côté du wordmark, pour éviter le double K.
- **Signature** « Keep All Accounts Private » : discrète, sous le logo, dans le README ou en pied de page. Ailleurs, KAAP vit seul.
- **Couleurs** : sombre d'abord (anthracite #121417, jamais de noir pur), un seul accent menthe (#3DDC97 en sombre, #1A9E68 en clair).
- **README** : utiliser les PNG, pas les SVG (GitHub n'a pas les polices).

## Sources

Fichier Figma : KAAP Brand (planches Brand Board, Logo v1.0, Wordmark, Visuels).

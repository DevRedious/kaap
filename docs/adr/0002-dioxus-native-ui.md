# 0002 : Dioxus Native (moteur Blitz et rendu Vello) comme interface utilisateur

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

KAAP doit offrir une interface native, sobre en mémoire et portable sur desktop (Linux, Windows, macOS) puis sur mobile (Android, iOS), tout en affichant fidèlement des emails HTML complexes sans embarquer de navigateur WebView lourd ni de moteur JavaScript. Le spike de décembre 2026 ([rapport du spike](../spikes/2026-12-blitz-mail-rendering.md)) a évalué Blitz sur 12 emails réels face à Firefox headless : 10 emails sur 12 obtiennent une note de 2/3 ou 3/3 en rendu brut, avec un temps de rendu local de 26 à 74 ms et une consommation mémoire de 32 à 52 MiB.

## Décision retenue

Adopter **Dioxus Native** (reposant sur le moteur HTML/CSS **Blitz** et le moteur de rendu 2D **Vello** / `anyrender`, sans WebView) à la fois pour l'interface globale de KAAP (`kaap-ui`) et pour l'affichage des emails HTML (`kaap-render`).

## Alternatives envisagées

### Slint (rejetée)
- **Avantages** : langage déclaratif dédié, empreinte mémoire faible, prise en charge multiplateforme desktop et mobile.
- **Inconvénients** : aucun moteur de rendu HTML/CSS intégré. Retenir Slint imposerait d'intégrer et de maintenir un second moteur de rendu dédié uniquement au corps des emails (couplage de deux arbres de rendu, gestion du défilement imbriqué, de la sélection texte et du focus), en plus des contraintes liées à sa triple licence (GPLv3 / Royalty-Free avec attribution / commerciale).

### GPUI (rejetée)
- **Avantages** : écrit en Rust pur avec rendu GPU rapide, utilisé par l'éditeur Zed.
- **Inconvénients** : aucun moteur HTML/CSS natif, API encore instable hors de Zed et pas de support mature pour Android et iOS.

### Dioxus ou Tauri avec WebView système (rejetée)
- **Avantages** : compatibilité HTML/CSS quasi totale via le moteur système (WebKitGTK, WebView2, WKWebView).
- **Inconvénients** : contraire à l'objectif d'un client 100 % Rust natif sans WebView, dépendance aux bugs et disparités des WebViews système (notamment WebKitGTK sous Linux Wayland), empreinte mémoire supérieure et exposition par défaut d'un moteur JavaScript complet pour afficher des messages non fiables.

## Conséquences, risques et suivi

- **Maturité bêta de Blitz** (`0.3.0-beta.8`) : la version de Blitz et de ses dépendances est figée dans `Cargo.lock`. Toute montée de version doit passer la suite de tests de non-régression sur le corpus HTML anonymisé défini dans l'[ADR-0008](0008-html-mail-rendering-pipeline.md).
- **Accessibilité incomplète** : Blitz expose les rôles et textes via AccessKit (`Role::TextRun`, `Link`, `Table`), mais ne renseigne pas encore `set_bounds` ni l'attribut `img[alt]` non vide dans `set_label`. Suivi sur [DioxusLabs/blitz#262](https://github.com/DioxusLabs/blitz/issues/262).
- **Rendu des emojis couleur** : `vello` / `vello_cpu` / `glifo` prennent en charge `COLR`/`CPAL` (`Noto Color Emoji` sous Linux) et `CBDT`, mais certains emojis (`❤️`, `💰`) peuvent basculer vers des glyphes monochromes selon la résolution de repli dans `parley`/`fontique`. Suivi sur [DioxusLabs/blitz#308](https://github.com/DioxusLabs/blitz/issues/308) et [linebender/parley#492](https://github.com/linebender/parley/issues/492).
- **Plan de repli utilisateur** : chaque message propose une bascule immédiate en affichage texte brut et une action explicite d'ouverture dans le navigateur système (après confirmation) pour les messages présentant un défaut de mise en page résiduel.

# 0002 : Slint comme interface utilisateur

- **Statut** : Proposé
- **Date** : 2026-12-20

## Contexte et problème

KAAP a besoin d'une interface graphique réactive, native en mémoire et portable à terme sur Linux, Windows, macOS, Android et iOS, tout en s'intégrant proprement à un cœur écrit en Rust. Le choix de l'UI conditionne fortement le rendu des emails HTML, l'accessibilité et la future licence du projet.

## Décision retenue

Évaluer **Slint** comme framework d'interface principal via un prototype ciblé avant validation définitive.

## Alternatives envisagées

### Tauri (Rust + WebView OS)
- **Avantages** : rendu HTML des emails immédiat via la WebView système, écosystème web (HTML/CSS/Accessibilité DOM) extrêmement mature, licence MIT/Apache-2.0, support desktop et mobile (Tauri v2).
- **Inconvénients** : dépendance aux WebViews système hétérogènes (WebKitGTK sur Linux/Wayland avec ses bugs de rendu ou GPU, WebView2 sur Windows), séparation Rust/JS à maintenir, surface d'attaque XSS si le contenu mail n'est pas isolé avec une rigueur absolue, consommation mémoire supérieure à une UI purement compilée.

### Dioxus
- **Avantages** : écriture 100 % Rust avec syntaxe RSX inspirée de React, licence MIT/Apache-2.0, support desktop et mobile en progression, possibilité de combiner WebView ou moteurs de rendu alternatifs (Blitz en développement).
- **Inconvénients** : écosystème mobile et accessibilité desktop encore en maturation rapide avec des changements fréquents entre versions majeures ; la cible desktop par défaut repose aussi sur une WebView (WRY) sauf à miser sur des renderers encore jeunes.

### egui
- **Avantages** : 100 % Rust, licence MIT/Apache-2.0, très rapide à prototyper, compilation simple, excellente intégration avec les threads Rust.
- **Inconvénients** : mode immédiat (immediate mode) peu adapté aux listes denses avec défilement fluide complexe et mise en page typographique riche d'un client mail, intégration native OS limitée (thèmes, champs texte IME avancés), accessibilité via AccessKit encore incomplète selon les plateformes, ergonomie mobile non native.

### Slint (option proposée)
- **Avantages** : langage déclaratif dédié (`.slint`) compilé avec liaisons Rust typées, empreinte mémoire faible, rendu GPU/logiciel cohérent sur Linux (Wayland/X11), Windows, macOS, Android et iOS.
- **Inconvénients** : pas de moteur HTML/CSS complet intégré pour afficher des newsletters complexes ; modèle de triple licence (GPLv3, Royalty-Free avec attribution obligatoire, ou commerciale payante) qui impose un choix clair de licence pour KAAP.

## Conséquences

Tant que les critères ci-dessous ne sont pas validés par un prototype réel sur Linux Wayland et un test d'évaluation mobile, la couche `kaap-app` ne doit contenir aucune dépendance à Slint afin de garder un changement d'UI peu coûteux.

## Critères de validation

1. **Accessibilité** : fonctionnement réel d'AccessKit / AT-SPI sous Linux KDE Wayland, UI Automation sous Windows, NSAccessibility sous macOS et lecteurs d'écran mobile (navigation clavier complète, lecteur d'écran sur liste de mails et compositeur).
2. **Rendu texte et HTML des mails** : définir une stratégie viable pour les messages HTML (conversion vers texte riche structuré Slint vs intégration d'un moteur HTML léger / WebView isolée sans JS pour les messages riches).
3. **Support Android et iOS** : vérifier la chaîne de compilation croisée, la gestion du clavier virtuel, des gestes tactiles et du cycle de vie mobile avec un cœur Rust + Tokio.
4. **Compatibilité de licence** : confirmer la compatibilité entre la future licence choisie pour KAAP et les conditions de Slint (GPLv3 si open source GPLv3, ou clause d'attribution Royalty-Free si licence permissive/propriétaire).

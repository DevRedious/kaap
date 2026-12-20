# 0001 : Rust comme langage cœur

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

KAAP doit fonctionner nativement sur desktop (Linux, Windows, macOS) puis sur mobile (Android, iOS), gérer du parsing MIME non fiable, maintenir une base locale rapide et limiter l'empreinte mémoire tout en partageant la logique métier entre plateformes.

## Décision retenue

Écrire l'intégralité du cœur applicatif, des adaptateurs de stockage/fournisseurs et des points d'entrée en **Rust**.

## Alternatives envisagées

### Go
- **Avantages** : compilation rapide, courbe d'apprentissage douce, solide bibliothèque standard réseau et concurrence simple via goroutines.
- **Inconvénients** : présence d'un ramasse-miettes, intégration iOS/Android et FFI GUI moins naturelle, écosystème UI desktop natif très limité par rapport à Rust.

### C++
- **Avantages** : performances maximales, compatibilité directe avec de nombreux SDK système et frameworks graphiques matures (Qt).
- **Inconvénients** : sécurité mémoire manuelle risquée pour le parsing de mails et pièces jointes non fiables, gestion des dépendances et builds multiplateformes plus lourds.

### TypeScript / Electron (cœur Node/Web)
- **Avantages** : itération UI rapide, rendu HTML natif via Chromium, vaste écosystème npm.
- **Inconvénients** : forte consommation mémoire au repos, taille des binaires importante, impossible de partager directement le runtime avec Android/iOS sans réécriture ou couche hybride lourde.

### Cœurs natifs séparés (Swift + Kotlin + Rust/C#)
- **Avantages** : intégration parfaite à chaque OS.
- **Inconvénients** : duplication massive de la logique de synchronisation, du stockage et des parseurs pour un projet maintenu avec des ressources limitées.

## Conséquences

- Sécurité mémoire garantie à la compilation sur les parseurs MIME/HTML et la gestion de concurrence.
- Partage direct des crates `kaap-domain`, `kaap-app`, `kaap-storage-sqlite` et des adaptateurs entre desktop et mobile.
- En contrepartie, les temps de compilation sont plus longs, la courbe d'apprentissage (async, durées de vie, FFI mobile) est plus exigeante et l'écosystème UI Rust reste plus jeune que celui du web ou de Qt.

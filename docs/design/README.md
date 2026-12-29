# Design de l'interface

## Maquettes

Le dossier [mockups](mockups/) contient les maquettes exportées de Figma en double densité (2880 x 1800 pour une fenêtre de référence de 1440 x 900). Elles font foi pour la mise en page. Toutes les données qu'elles montrent sont fictives.

| Fichiers | Écran |
|---|---|
| `onboarding-01-language-*` | Choix de la langue |
| `onboarding-02-welcome-*` | Accueil |
| `onboarding-03-appearance-*` | Choix du thème |
| `onboarding-04-account-*` | Choix du type de compte |
| `onboarding-04b-imap-*` | Compte IMAP |
| `onboarding-04c-oauth-waiting-*` | Attente OAuth (non retenu tant que Google et Microsoft ne sont pas gérés) |
| `onboarding-05-recovery-code-*` | Code de récupération |
| `onboarding-06-first-sync-*` | Première synchronisation |
| `app-01-inbox-*` | Boîte de réception |
| `app-02-inbox-collapsed-*` | Boîte de réception, barre latérale repliée |
| `app-03-compose-*` | Rédaction (en attente de l'envoi SMTP) |
| `app-04-sync-error-*` | Erreur de synchronisation |
| `app-05-settings-accounts-*` | Réglages, comptes connectés |

Chaque écran existe en sombre (`-dark`) et en clair (`-light`).

Les couleurs de l'application ne sont pas relevées sur les maquettes : elles viennent des jetons de `crates/kaap-ui/src/theme.rs`, dont chaque couple texte et fond atteint un contraste de 7:1.

## Captures

Le dossier [captures](captures/) garde les rendus de l'application à comparer aux maquettes. Ils sont produits sans fenêtre, sans profil ni trousseau :

```bash
cargo run -p kaap-ui --example gallery_snapshot -- <dossier-de-sortie>
```

La galerie de composants se lance aussi dans une fenêtre :

```bash
cargo run -p kaap-ui --example gallery -- dark
cargo run -p kaap-ui --example gallery -- light
cargo run -p kaap-ui --example gallery -- system
```

Les limites de Blitz qui expliquent certains écarts sont décrites dans l'[ADR-0014](../adr/0014-ui-components-theme-and-blitz-limits.md).

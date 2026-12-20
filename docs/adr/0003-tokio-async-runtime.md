# 0003 : Tokio comme runtime asynchrone

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

Un client mail gère simultanément des connexions réseau persistantes (IMAP IDLE), des appels HTTP/REST (Gmail API, Microsoft Graph, OAuth), des délais d'expiration, du backoff sur erreur et des canaux de communication avec l'interface graphique.

## Décision retenue

Adopter **Tokio** comme runtime asynchrone unique pour les tâches I/O et l'orchestration concurrente dans les binaires et adaptateurs asynchrones, tout en gardant `kaap-domain` synchrone et indépendant du runtime.

## Alternatives envisagées

### smol / async-std
- **Avantages** : empreinte plus légère pour `smol`, API simple et modulaire.
- **Inconvénients** : `async-std` est pratiquement à l'arrêt et délaissé par l'écosystème ; avec `smol`, la majorité des crates TLS/HTTP/IMAP/MCP modernes (`reqwest`, `hyper`, `async-imap`, SDK MCP) ciblent Tokio par défaut, ce qui obligerait à multiplier les ponts de compatibilité.

### Threads OS purs et I/O bloquante
- **Avantages** : modèle mental simple, pas de coloration `async`/`sync`, traces d'exécution directes.
- **Inconvénients** : consommation de threads plus élevée avec plusieurs comptes en IMAP IDLE, annulation coopérative et gestion fine des timeouts/selects plus pénibles, incompatibilité avec de nombreuses bibliothèques réseau Rust modernes uniquement asynchrones.

## Conséquences

- Accès direct à l'écosystème standard Rust pour HTTP, TLS, IMAP et MCP, ainsi qu'à des primitives éprouvées (`mpsc`, `watch`, `select!`, `CancellationToken`).
- Les appels bloquants (SQLite, trousseau OS, parseurs lourds) doivent impérativement être déportés via `spawn_blocking` ou un worker dédié pour ne pas bloquer l'exécuteur.
- `kaap-domain` reste synchrone et pur pour faciliter les tests unitaires sans runtime.

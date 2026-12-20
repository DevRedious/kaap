# 0005 : Architecture hexagonale et adaptateurs fournisseurs séparés

- **Statut** : Accepté
- **Date** : 2026-12-20

## Contexte et problème

KAAP doit supporter successivement IMAP/SMTP (v0.1), Gmail API (v0.2) et Microsoft Graph (v0.3) tout en partageant le même cœur entre desktop et mobile et en permettant l'ajout ultérieur d'un serveur MCP. Un couplage direct du cœur aux structures IMAP ou REST rendrait chaque nouveau fournisseur fragile et coûteux.

## Décision retenue

Structurer KAAP en **architecture hexagonale** (Ports et Adaptateurs) : un domaine pur (`kaap-domain`), une couche applicative définissant des traits (`kaap-app`) et un crate adaptateur indépendant par fournisseur et par technologie d'infrastructure.

## Alternatives envisagées

### Architecture en couches classiques centrée sur IMAP
- **Avantages** : démarrage plus rapide pour la v0.1, moins d'indirections et de conversions de types au départ.
- **Inconvénients** : les concepts spécifiques d'IMAP (`UID`, dossiers hiérarchiques rigides, flags MIME) contaminent la base locale et l'UI, obligeant à refactorer massivement lors de l'arrivée de Gmail (libellés, `historyId`) et de Microsoft Graph (`deltaLink`).

### Monolithe modulaire sans frontière de crates stricte
- **Avantages** : moins de `Cargo.toml` et de boilerplate de traits.
- **Inconvénients** : frontières architecturales faciles à contourner au fil des correctifs, tests du domaine couplés aux dépendances réseau ou SQLite, temps de compilation incrémentale moins bien isolés.

## Conséquences

- Les tests unitaires du domaine et des cas d'usage s'exécutent vite, sans réseau ni base SQLite réelle.
- Chaque adaptateur fournisseur porte sa propre logique de traduction vers le modèle normalisé KAAP et ses dépendances HTTP/protocole.
- En contrepartie, l'équipe accepte une phase initiale de modélisation plus exigeante et un coût de mapping entre types du domaine et types externes.

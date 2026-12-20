# 0007 : Relais de notifications optionnel sans stockage des corps de mails

- **Statut** : Proposé
- **Date** : 2026-12-20

## Contexte et problème

Sur desktop, le client peut maintenir une connexion IMAP IDLE ou des vérifications périodiques sans impact majeur sur l'autonomie. Sur mobile (v0.4), maintenir des connexions persistantes en arrière-plan est restreint par Android et iOS (Doze, limitation des tâches de fond) et consomme de la batterie. En parallèle, KAAP refuse de devenir un service cloud hébergeant les boîtes mail des utilisateurs.

## Décision retenue

Prévoir un **relais de notifications optionnel** (`backend/`) qui déclenche uniquement des notifications push de réveil (ou métadonnées minimales autorisées) vers l'appareil, sans **jamais stocker les corps de messages, pièces jointes ni index de boîte mail**. Lorsqu'une notification arrive, l'application mobile se réveille et interroge directement le fournisseur de messagerie.

## Alternatives envisagées

### Réveil périodique local uniquement (sans aucun backend)
- **Avantages** : architecture 100 % autonome sans serveur à opérer ni à auto-héberger, surface de confidentialité minimale.
- **Inconvénients** : notifications retardées de plusieurs minutes voire dizaines de minutes sur iOS et Android sous restrictions d'économie d'énergie.

### Relais complet avec miroir chiffré des messages côté backend
- **Avantages** : notifications instantanées riches avec aperçu complet et recherche cloud possible.
- **Inconvénients** : contredit frontalement les principes local-first et vie privée de KAAP ; impose la garde de jetons OAuth à long terme sur un serveur central, augmentant fortement le risque de sécurité, la responsabilité légale et les coûts d'hébergement.

## Conséquences

- Le client desktop (v0.1 à v0.3) fonctionne intégralement sans aucun relais.
- Pour le mobile (v0.4), l'utilisateur choisira explicitement entre synchronisation périodique autonome et activation du relais optionnel (qui devra être documenté et auto-hébergeable).
- Même avec le relais activé, aucun corps de mail ne transite ni ne persiste sur le serveur relais dans le cas d'un simple signal de réveil, ou bien seuls des identifiants techniques de push sont manipulés.

## Critères de validation

1. **Modèle d'abonnement push fournisseur** : vérifier comment recevoir des signaux sans stocker de secrets complets (ex. webhooks Gmail Pub/Sub ou Microsoft Graph vers un relais auto-hébergeable, vs IMAP où le réveil reste purement périodique ou via fournisseur tiers).
2. **Contraintes iOS / Android** : valider le réveil silencieux (`content-available` / FCM data messages) pour récupérer l'en-tête localement avant d'afficher la notification.
3. **Mode dégradé** : garantir que la désactivation totale du relais n'affecte jamais la réception ni la synchronisation des messages à l'ouverture de l'app.

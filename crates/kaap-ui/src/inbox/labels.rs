//! Texts of the inbox screen, grouped so another language can be added.

/// Every text the inbox screen writes by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxLabels {
    /// Accessible name of the sidebar.
    pub sidebar: &'static str,
    /// Button that reduces the sidebar.
    pub collapse_sidebar: &'static str,
    /// Button that expands the sidebar.
    pub expand_sidebar: &'static str,
    /// Heading above the account.
    pub account_heading: &'static str,
    /// Heading above the folders.
    pub folders_heading: &'static str,
    /// Suffix of the unread counter.
    pub unread_suffix: &'static str,
    /// Button that synchronizes now.
    pub sync_now: &'static str,
    /// Search field name and placeholder.
    pub search: &'static str,
    /// Filter: every message.
    pub filter_all: &'static str,
    /// Filter: unread messages.
    pub filter_unread: &'static str,
    /// Filter: messages with attachments.
    pub filter_attachments: &'static str,
    /// Accessible name of the filters.
    pub filters: &'static str,
    /// Accessible name of the message list.
    pub messages: &'static str,
    /// Unread marker of a row.
    pub unread: &'static str,
    /// Attachment marker of a row.
    pub attachment: &'static str,
    /// Star marker of a row.
    pub flagged: &'static str,
    /// Shown instead of an empty subject.
    pub no_subject: &'static str,
    /// List is loading.
    pub list_loading: &'static str,
    /// Folder without message: title.
    pub empty_title: &'static str,
    /// Folder without message: text.
    pub empty_text: &'static str,
    /// Filter without match: title.
    pub no_match_title: &'static str,
    /// Filter without match: text.
    pub no_match_text: &'static str,
    /// Search without hit: title.
    pub no_hit_title: &'static str,
    /// Search without hit: text.
    pub no_hit_text: &'static str,
    /// Local store could not be read.
    pub list_error_title: &'static str,
    /// Previous page button.
    pub previous_page: &'static str,
    /// Next page button.
    pub next_page: &'static str,
    /// Word between the page range and the total.
    pub page_of: &'static str,
    /// Hint next to the browsing shortcuts.
    pub browse_hint: &'static str,
    /// Sync status: never ran.
    pub sync_idle: &'static str,
    /// Sync status: running.
    pub sync_running: &'static str,
    /// Sync status: succeeded, followed by the time.
    pub sync_done: &'static str,
    /// Sync status: failed.
    pub sync_failed: &'static str,
    /// Text of the failed synchronization banner.
    pub sync_failed_text: &'static str,
    /// Retry button of the banner.
    pub retry_now: &'static str,
    /// Button showing the technical detail.
    pub show_detail: &'static str,
    /// Button hiding the technical detail.
    pub hide_detail: &'static str,
    /// Badge of the reading pane.
    pub stored_encrypted: &'static str,
    /// Reading pane without message: title.
    pub nothing_title: &'static str,
    /// Reading pane without message: text.
    pub nothing_text: &'static str,
    /// Body is loading.
    pub message_loading: &'static str,
    /// Body could not be loaded.
    pub message_error_title: &'static str,
    /// Retry button of the reading pane.
    pub retry: &'static str,
    /// Remote content is blocked.
    pub remote_blocked: &'static str,
    /// Button loading remote content.
    pub show_images: &'static str,
    /// Remote content is shown.
    pub remote_shown: &'static str,
    /// The HTML part is too large to be displayed formatted.
    pub html_too_large: &'static str,
    /// The HTML part is too heavy to be displayed formatted.
    pub html_too_complex: &'static str,
    /// Only the beginning of the plain text is displayed.
    pub text_truncated: &'static str,
    /// Button switching to plain text.
    pub plain_text: &'static str,
    /// Button switching back to the formatted display.
    pub formatted: &'static str,
    /// Accessible name of the message body.
    pub body: &'static str,
    /// Accessible name of the attachments.
    pub attachments: &'static str,
    /// Prefix of the recipients line.
    pub to: &'static str,
    /// Link dialog title.
    pub link_title: &'static str,
    /// Link dialog text.
    pub link_text: &'static str,
    /// Link dialog confirm button.
    pub link_open: &'static str,
    /// Link dialog cancel button.
    pub link_cancel: &'static str,
    /// Heading of the real domain in the link confirmation.
    pub link_host: &'static str,
    /// Heading of the full address in the link confirmation.
    pub link_address: &'static str,
    /// Title of a warning in the link confirmation.
    pub link_warning: &'static str,
    /// Warning: the link text shows another domain (the domain follows).
    pub link_warn_text: &'static str,
    /// Warning: the address carries an identifier before `@`.
    pub link_warn_credentials: &'static str,
    /// Warning: the domain is written in punycode.
    pub link_warn_punycode: &'static str,
}

impl InboxLabels {
    /// French texts.
    pub const FR: Self = Self {
        sidebar: "Navigation",
        collapse_sidebar: "Réduire la barre latérale",
        expand_sidebar: "Agrandir la barre latérale",
        account_heading: "COMPTE",
        folders_heading: "DOSSIERS",
        unread_suffix: "non lus",
        sync_now: "Synchroniser maintenant",
        search: "Rechercher dans tes mails",
        filter_all: "Tous",
        filter_unread: "Non lus",
        filter_attachments: "Pièces jointes",
        filters: "Filtres",
        messages: "Messages",
        unread: "Non lu",
        attachment: "Pièce jointe",
        flagged: "Favori",
        no_subject: "(sans objet)",
        list_loading: "Lecture des messages locaux",
        empty_title: "Aucun message",
        empty_text: "Ce dossier est vide. Les nouveaux messages arrivent à la prochaine synchronisation.",
        no_match_title: "Rien dans ce filtre",
        no_match_text: "Aucun message de ce dossier ne correspond au filtre choisi.",
        no_hit_title: "Aucun résultat",
        no_hit_text: "La recherche porte sur l'expéditeur et l'objet des messages stockés sur cet appareil.",
        list_error_title: "Lecture locale impossible",
        previous_page: "Messages précédents",
        next_page: "Messages suivants",
        page_of: "sur",
        browse_hint: "parcourir",
        sync_idle: "Pas encore synchronisé",
        sync_running: "Synchronisation en cours",
        sync_done: "Synchronisé à",
        sync_failed: "Synchro interrompue",
        sync_failed_text: "Tes mails restent consultables hors ligne.",
        retry_now: "Réessayer maintenant",
        show_detail: "Voir le détail",
        hide_detail: "Masquer le détail",
        stored_encrypted: "Stocké chiffré en local",
        nothing_title: "Aucun message ouvert",
        nothing_text: "Choisis un message dans la liste pour le lire ici.",
        message_loading: "Chargement du message",
        message_error_title: "Message indisponible",
        retry: "Réessayer",
        remote_blocked: "Images distantes bloquées pour protéger ta vie privée.",
        show_images: "Afficher les images",
        remote_shown: "Images distantes affichées pour ce message.",
        html_too_large: "La version mise en forme de ce message est trop volumineuse pour être affichée. Voici son texte brut.",
        html_too_complex: "La version mise en forme de ce message est trop lourde pour être affichée sans bloquer KAAP. Voici son texte brut.",
        text_truncated: "Ce message est très long : seul le début de son texte est affiché.",
        plain_text: "Texte brut",
        formatted: "Affichage mis en forme",
        body: "Contenu du message",
        attachments: "Pièces jointes",
        to: "À",
        link_title: "Ouvrir ce lien ?",
        link_text: "Vérifie l'adresse : c'est elle qui s'ouvrira dans ton navigateur.",
        link_open: "Ouvrir dans le navigateur",
        link_cancel: "Annuler",
        link_host: "Ce lien mène vers",
        link_address: "Adresse complète",
        link_warning: "À vérifier avant d'ouvrir",
        link_warn_text: "Le texte du lien affiche une autre adresse :",
        link_warn_credentials: "L'adresse contient un identifiant avant « @ ». Le vrai domaine est celui affiché ci-dessus, pas ce qui précède « @ ».",
        link_warn_punycode: "Ce domaine est écrit en punycode (« xn-- »). Il peut imiter un autre nom avec des lettres qui se ressemblent.",
    };
}

impl Default for InboxLabels {
    fn default() -> Self {
        Self::FR
    }
}

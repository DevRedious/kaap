//! Sample inbox view models shared by the snapshot example and the DOM tests.
//!
//! Every message here is written for the tests, with `example.org` addresses.
//! The bodies still go through `kaap-render`, like real mail.

#![allow(
    dead_code,
    reason = "the snapshot example and the tests each use a part of these samples"
)]

use kaap_render::prepare_eml_embedded;
use kaap_ui::icons::IconName;
use kaap_ui::inbox::{
    AccountView, AttachmentView, EmptyReason, FocusRequest, FocusTarget, FolderView, InboxView,
    LinkPromptView, LinkWarning, ListFilter, ListState, ListView, MailBody, MessageHeaderView,
    MessageRowView, MessageView, PageView, ReadingView, RemoteContent, SyncView,
};

/// Address of the remote image referenced by [`HTML_MAIL`].
pub const REMOTE_IMAGE: &str = "https://tracker.example.org/logo.png";

/// Address of the link written in [`HTML_MAIL`].
pub const MAIL_LINK: &str = "https://example.org/mockups/v2?ref=mail";

/// Confirmation of [`MAIL_LINK`], whose text in [`HTML_MAIL`] shows another domain.
#[must_use]
pub fn link_prompt() -> LinkPromptView {
    LinkPromptView {
        warnings: vec![LinkWarning::TextShowsOtherDomain {
            shown: "bank.example.net".to_string(),
        }],
        ..LinkPromptView::new("example.org", MAIL_LINK)
    }
}

/// Test message with a formatted body, a remote image, a remote CSS image and a link.
pub const HTML_MAIL: &str = concat!(
    "From: Camille Roux <camille@example.org>\r\n",
    "To: Morgan <morgan@example.org>\r\n",
    "Subject: Dashboard mockups v2\r\n",
    "MIME-Version: 1.0\r\n",
    "Content-Type: multipart/alternative; boundary=\"alt\"\r\n\r\n",
    "--alt\r\n",
    "Content-Type: text/plain; charset=utf-8\r\n\r\n",
    "Hello Morgan,\r\n\r\nHere is the new version of the mockups.\r\n",
    "The link shown is not the link opened: https://example.org/mockups/v2?ref=mail\r\n\r\n",
    "Camille\r\n",
    "--alt\r\n",
    "Content-Type: text/html; charset=utf-8\r\n\r\n",
    "<html><head><style>.k-callout{display:none}</style></head><body>",
    "<img src=\"https://tracker.example.org/logo.png\" alt=\"Logo\" width=\"120\" height=\"32\">",
    "<p>Hello Morgan,</p>",
    "<p style=\"background:url('https://tracker.example.org/open.gif')\">",
    "Here is the <b>new version</b> of the mockups.</p>",
    "<p>The link shown is not the link opened: ",
    "<a href=\"https://example.org/mockups/v2?ref=mail\">https://bank.example.net/login</a></p>",
    "<p>Camille</p>",
    "</body></html>\r\n",
    "--alt--\r\n"
);

/// Test message with a plain-text body only.
pub const TEXT_MAIL: &str = concat!(
    "From: Forge CI <ci@example.org>\r\n",
    "To: Morgan <morgan@example.org>\r\n",
    "Subject: Build 482 passed\r\n",
    "MIME-Version: 1.0\r\n",
    "Content-Type: text/plain; charset=utf-8\r\n\r\n",
    "All checks passed in 4 min 12 s.\r\n\r\n<b>not markup</b>\r\n"
);

const SENDERS: [(&str, &str); 6] = [
    ("Camille Roux", "Dashboard mockups v2"),
    ("Forge CI", "Build 482 passed"),
    ("Atelier Nord", "Quote for the site redesign"),
    ("Lea Martin", "Re: January planning"),
    ("Hugo Bernard", "Feedback on the sync API"),
    ("Nora Petit", "Seminar photos"),
];

/// Rows of a full page, the first one selected.
#[must_use]
pub fn sample_rows(count: usize) -> Vec<MessageRowView> {
    (0..count)
        .map(|index| {
            let (sender, subject) = SENDERS[index % SENDERS.len()];
            MessageRowView {
                key: format!("message-{index}"),
                sender: sender.to_string(),
                subject: subject.to_string(),
                preview: String::new(),
                time: format!("10:{:02}", 59 - index % 60),
                unread: index < 3,
                flagged: index % 7 == 0,
                has_attachment: index % 3 == 0,
                selected: index == 0,
            }
        })
        .collect()
}

fn header(sender: &str, address: &str, subject: &str) -> MessageHeaderView {
    MessageHeaderView {
        key: subject.to_string(),
        subject: subject.to_string(),
        sender_name: sender.to_string(),
        sender_address: address.to_string(),
        initials: sender
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect(),
        recipients: "Morgan".to_string(),
        date_primary: "Aujourd'hui, 10:59".to_string(),
        date_secondary: "mar. 29 déc. 2026".to_string(),
    }
}

/// Reading pane for [`HTML_MAIL`], prepared by `kaap-render`.
///
/// # Panics
/// Panics if the test message cannot be parsed, which would be a bug in it.
#[must_use]
pub fn html_reading(allow_remote: bool, prefer_text: bool) -> ReadingView {
    let mail = prepare_eml_embedded(HTML_MAIL.as_bytes(), allow_remote)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    let remote = if mail.remote_resources == 0 {
        RemoteContent::None
    } else if allow_remote {
        RemoteContent::Shown
    } else {
        RemoteContent::Blocked
    };
    ReadingView::Ready(Box::new(MessageView {
        header: header(
            "Camille Roux",
            "camille@example.org",
            "Dashboard mockups v2",
        ),
        body: MailBody::from_embedded(&mail, prefer_text),
        remote,
        attachments: vec![AttachmentView {
            name: "mockups-v2.pdf".to_string(),
            size: "4,2 Mo".to_string(),
        }],
    }))
}

/// Reading pane for [`TEXT_MAIL`].
///
/// # Panics
/// Panics if the test message cannot be parsed, which would be a bug in it.
#[must_use]
pub fn text_reading() -> ReadingView {
    let mail = prepare_eml_embedded(TEXT_MAIL.as_bytes(), false)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    ReadingView::Ready(Box::new(MessageView {
        header: header("Forge CI", "ci@example.org", "Build 482 passed"),
        body: MailBody::from_embedded(&mail, false),
        remote: RemoteContent::None,
        attachments: Vec::new(),
    }))
}

/// Title of [`CARD_MAIL`], written in its `<title>`: it must never be displayed.
pub const CARD_MAIL_TITLE: &str = "Order 4821 confirmed (page title)";

/// Preview text of [`CARD_MAIL`], hidden without `display: none`.
pub const CARD_MAIL_PREVIEW: &str = "Your order is on its way, preview text.";

/// A transactional mail as mail services write them: a bordered card, a
/// title set with the `font` shorthand, a label and value table as wide as
/// the padded cell it sits in, a colored callout with rounded corners and a
/// footer.
pub const CARD_MAIL: &str = concat!(
    "From: Atelier Nord <orders@example.org>\r\n",
    "To: Morgan <morgan@example.org>\r\n",
    "Subject: Your order 4821 is confirmed\r\n",
    "MIME-Version: 1.0\r\n",
    "Content-Type: text/html; charset=utf-8\r\n\r\n",
    "<!DOCTYPE html><html><head><title>Order 4821 confirmed (page title)</title>",
    "<meta name=\"viewport\" content=\"width=device-width\"></head>",
    "<body style=\"margin:0;background:#f4f5f7\">",
    "<div style=\"max-height:0;overflow:hidden;opacity:0;visibility:hidden;font-size:1px;line-height:1px\">",
    "Your order is on its way, preview text.</div>",
    "<!--[if mso]><table><tr><td>Only for Outlook</td></tr></table><![endif]-->",
    "<div style=\"max-width:560px;margin:0 auto;border:1px solid #d9dde3;border-radius:12px;background:#ffffff\">",
    "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" role=\"presentation\"><tr>",
    "<td style=\"padding:32px\">",
    "<h1 style=\"margin:0 0 16px 0;color:#14171c;",
    "font:600 22px/1.3 'Marque',-apple-system,'Segoe UI',Roboto,Arial,sans-serif\">",
    "Your order is confirmed</h1>",
    "<p style=\"margin:0 0 20px 0;color:#3a404a;font:400 15px/1.5 'Marque',Arial,sans-serif\">",
    "Hello Morgan, thank you for your order. Here is what we are preparing for you.</p>",
    "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"border-top:1px solid #e6e8ec\">",
    "<tr><td width=\"40%\" style=\"padding:10px 0;color:#6b7280;border-bottom:1px solid #e6e8ec\">Order number</td>",
    "<td style=\"padding:10px 0;color:#14171c;border-bottom:1px solid #e6e8ec\" align=\"right\">4821</td></tr>",
    "<tr><td style=\"padding:10px 0;color:#6b7280;border-bottom:1px solid #e6e8ec\">Delivery</td>",
    "<td style=\"padding:10px 0;color:#14171c;border-bottom:1px solid #e6e8ec\" align=\"right\">Thursday, by courier</td></tr>",
    "<tr><td style=\"padding:10px 0;color:#6b7280;border-bottom:1px solid #e6e8ec\">Total</td>",
    "<td style=\"padding:10px 0;color:#14171c;border-bottom:1px solid #e6e8ec;font-weight:700\" align=\"right\">86.40 EUR</td></tr>",
    "</table>",
    "<table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin-top:24px\"><tr>",
    "<td style=\"padding:14px 18px;background:#e7f5ee;border-left:4px solid #1f9d63;border-radius:0 8px 8px 0;color:#14532d\">",
    "Callout: you can change the delivery address until Wednesday noon.</td></tr></table>",
    "<p style=\"margin:24px 0 0 0;color:#6b7280;font:400 12px/18px Arial,sans-serif\">",
    "Atelier Nord, 12 Example Street. This message was written for the tests of KAAP.</p>",
    "</td></tr></table></div></body></html>\r\n",
);

/// Reading pane for [`CARD_MAIL`].
#[must_use]
pub fn card_reading() -> ReadingView {
    let mail = prepare_eml_embedded(CARD_MAIL.as_bytes(), false)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    ReadingView::Ready(Box::new(MessageView {
        header: header(
            "Atelier Nord",
            "orders@example.org",
            "Your order 4821 is confirmed",
        ),
        body: MailBody::from_embedded(&mail, false),
        remote: RemoteContent::None,
        attachments: Vec::new(),
    }))
}

/// Reading pane for any raw message, prepared like real mail.
///
/// # Panics
/// Panics if the message cannot be parsed.
#[must_use]
pub fn raw_reading(raw: &[u8]) -> ReadingView {
    let mail = prepare_eml_embedded(raw, false)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    ReadingView::Ready(Box::new(MessageView {
        header: header("Unknown Sender", "unknown@example.org", "Hostile mail"),
        body: MailBody::from_embedded(&mail, false),
        remote: RemoteContent::None,
        attachments: Vec::new(),
    }))
}

/// Reading pane for a mail nested deeper than `kaap-render` accepts: the
/// formatted version is withheld and the plain text is displayed.
#[must_use]
pub fn too_heavy_reading() -> ReadingView {
    let levels = 5_000;
    let raw = format!(
        "From: Unknown Sender <unknown@example.org>\r\nSubject: Hostile mail\r\n\
         MIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
         {}<p>This mail nests five thousand blocks in one another.</p>\
         <p>Its text is still readable.</p>{}\r\n",
        "<div>".repeat(levels),
        "</div>".repeat(levels)
    );
    raw_reading(raw.as_bytes())
}

/// Reading pane for a plain text longer than `kaap-render` displays.
#[must_use]
pub fn cut_text_reading() -> ReadingView {
    let raw = format!(
        "From: Unknown Sender <unknown@example.org>\r\nSubject: Hostile mail\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{}",
        "A line of a very long plain text.\r\n".repeat(40_000)
    );
    raw_reading(raw.as_bytes())
}

/// Number of paragraphs of [`long_html_reading`] and of lines of [`long_text_reading`].
pub const LONG_MAIL_PARTS: usize = 60;

/// Last words of the long test messages.
pub const LONG_MAIL_END: &str = "Last line of the long mail.";

fn long_attachments() -> Vec<AttachmentView> {
    vec![AttachmentView {
        name: "minutes-annex.pdf".to_string(),
        size: "812,4 Ko".to_string(),
    }]
}

/// Reading pane for a formatted message several windows high: a centered
/// 600 pixel table, as newsletters are built.
///
/// # Panics
/// Panics if the test message cannot be parsed, which would be a bug in it.
#[must_use]
pub fn long_html_reading() -> ReadingView {
    let paragraphs: Vec<String> = (1..=LONG_MAIL_PARTS)
        .map(|index| {
            format!(
                "<tr><td style=\"padding:6px 0\">Paragraph {index} of the minutes, \
                 with enough words to fill a line of the reading pane.</td></tr>"
            )
        })
        .collect();
    let raw = format!(
        "From: Atelier Nord <contact@example.org>\r\nTo: Morgan <morgan@example.org>\r\n\
         Subject: Minutes of the December review\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body><table width=\"100%\"><tr><td align=\"center\">\
         <table width=\"600\"><tr><td><h2>Minutes of the December review</h2></td></tr>\
         {}<tr><td><p>{LONG_MAIL_END}</p></td></tr></table>\
         </td></tr></table></body></html>\r\n",
        paragraphs.concat()
    );
    let mail = prepare_eml_embedded(raw.as_bytes(), false)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    ReadingView::Ready(Box::new(MessageView {
        header: header(
            "Atelier Nord",
            "contact@example.org",
            "Minutes of the December review",
        ),
        body: MailBody::from_embedded(&mail, false),
        remote: RemoteContent::None,
        attachments: long_attachments(),
    }))
}

/// Reading pane for a plain-text message several windows high.
///
/// # Panics
/// Panics if the test message cannot be parsed, which would be a bug in it.
#[must_use]
pub fn long_text_reading() -> ReadingView {
    let lines: Vec<String> = (1..=LONG_MAIL_PARTS)
        .map(|index| format!("Line {index} of the build log.\r\n"))
        .collect();
    let raw = format!(
        "From: Forge CI <ci@example.org>\r\nTo: Morgan <morgan@example.org>\r\n\
         Subject: Full log of build 482\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{}{LONG_MAIL_END}\r\n",
        lines.concat()
    );
    let mail = prepare_eml_embedded(raw.as_bytes(), false)
        .unwrap_or_else(|err| panic!("test message must parse: {err}"));
    ReadingView::Ready(Box::new(MessageView {
        header: header("Forge CI", "ci@example.org", "Full log of build 482"),
        body: MailBody::from_embedded(&mail, false),
        remote: RemoteContent::None,
        attachments: long_attachments(),
    }))
}

/// Inbox with a full page of rows and the formatted test message open.
#[must_use]
pub fn sample_inbox() -> InboxView {
    InboxView {
        account: AccountView {
            initials: "MO".to_string(),
            name: "Morgan".to_string(),
            address: "morgan@example.org".to_string(),
        },
        folders: vec![FolderView {
            key: "inbox".to_string(),
            label: "Boîte de réception".to_string(),
            icon: IconName::Tray,
            unread: 3,
            selected: true,
        }],
        sidebar_collapsed: false,
        list: ListView {
            title: "Boîte de réception".to_string(),
            unread: 3,
            query: String::new(),
            filter: ListFilter::All,
            state: ListState::Ready(sample_rows(50)),
            page: PageView {
                first: 1,
                last: 50,
                total: 5000,
            },
        },
        reading: html_reading(false, false),
        sync: SyncView::Synced {
            at: "10:59".to_string(),
        },
        link_prompt: None,
        focus: FocusRequest {
            target: FocusTarget::Row("message-0".to_string()),
            token: 0,
        },
    }
}

/// Inbox after a failed synchronization.
#[must_use]
pub fn failed_sync_inbox() -> InboxView {
    let mut view = sample_inbox();
    view.sync = SyncView::Failed {
        title: "Connexion impossible à imap.example.org".to_string(),
        detail: "transport error: connection refused".to_string(),
        show_detail: true,
    };
    view
}

/// Inbox of an account without any message.
#[must_use]
pub fn empty_inbox() -> InboxView {
    let mut view = sample_inbox();
    view.folders[0].unread = 0;
    view.list.unread = 0;
    view.list.state = ListState::Empty(EmptyReason::NoMessages);
    view.list.page = PageView::default();
    view.reading = ReadingView::Nothing;
    view.sync = SyncView::Idle;
    view.focus = FocusRequest::default();
    view
}

//! Pure IMAP protocol-to-domain mapping helpers (`SPECIAL-USE`, `ENVELOPE`, `BODYSTRUCTURE`,
//! `FLAGS`, `INTERNALDATE`).

use std::borrow::Cow;

use base64::Engine as _;
use chrono::DateTime;
use imap_proto::{Address, AttributeValue, BodyStructure, Envelope, NameAttribute, Response};
use kaap_domain::{
    AccountId, FolderId, FolderRole, MailAddress, MessageFlags, MessageId, MessageSummary,
    Timestamp,
};
use kaap_provider::{ImapMessageId, ProviderError, RemoteMessageId, SyncedMessage};

const IMAP_INTERNALDATE_FORMAT: &str = "%d-%b-%Y %H:%M:%S %z";

/// Maps IMAP `LIST` `SPECIAL-USE` attributes and mailbox name to [`FolderRole`].
#[must_use]
pub fn map_special_use_role(attributes: &[NameAttribute<'_>], mailbox_name: &str) -> FolderRole {
    for attr in attributes {
        match attr {
            NameAttribute::Sent => return FolderRole::Sent,
            NameAttribute::Drafts => return FolderRole::Drafts,
            NameAttribute::Archive => return FolderRole::Archive,
            NameAttribute::Trash => return FolderRole::Trash,
            NameAttribute::Junk => return FolderRole::Spam,
            NameAttribute::Extension(ext) if ext.eq_ignore_ascii_case("\\Inbox") => {
                return FolderRole::Inbox;
            }
            NameAttribute::All
            | NameAttribute::Flagged
            | NameAttribute::NoInferiors
            | NameAttribute::NoSelect
            | NameAttribute::Marked
            | NameAttribute::Unmarked
            | NameAttribute::Extension(_)
            | _ => {}
        }
    }

    if mailbox_name.eq_ignore_ascii_case("INBOX") {
        FolderRole::Inbox
    } else {
        FolderRole::Custom
    }
}

/// Structured `FETCH` fields extracted from an `IMAP` `FETCH` item or protocol response.
pub struct FetchedMessageParts<'a> {
    /// KAAP account identifier owning the mailbox.
    pub account_id: AccountId,
    /// Local KAAP folder identifier for the mailbox.
    pub folder_id: FolderId,
    /// Remote IMAP mailbox name (e.g. `"INBOX"`).
    pub mailbox_name: &'a str,
    /// Current `UIDVALIDITY` reported by `SELECT`.
    pub uid_validity: u32,
    /// IMAP `UID` of the message.
    pub uid: u32,
    /// Normalized message flags.
    pub flags: MessageFlags,
    /// `INTERNALDATE` in milliseconds since the Unix epoch, if present.
    pub internal_date_unix_millis: Option<i64>,
    /// Parsed `ENVELOPE` header block.
    pub envelope: &'a Envelope<'a>,
    /// Parsed `BODYSTRUCTURE`, if present.
    pub body_structure: Option<&'a BodyStructure<'a>>,
}

/// Converts structured IMAP `FETCH` fields into a normalized [`SyncedMessage`].
///
/// # Errors
/// Returns [`ProviderError::Protocol`] if the timestamp cannot be represented cleanly.
pub fn map_fetch_parts_to_summary(
    parts: &FetchedMessageParts<'_>,
) -> Result<SyncedMessage, ProviderError> {
    let env = parts.envelope;
    let from = env
        .from
        .as_deref()
        .and_then(|list| list.first())
        .and_then(map_imap_address)
        .or_else(|| {
            env.sender
                .as_deref()
                .and_then(|list| list.first())
                .and_then(map_imap_address)
        })
        .unwrap_or_else(fallback_unknown_address);

    let to = map_address_list(env.to.as_deref());
    let cc = map_address_list(env.cc.as_deref());
    let subject = env.subject.as_deref().map_or_default(decode_header_bytes);
    let received_at = parse_received_timestamp_from_millis_or_header(
        parts.internal_date_unix_millis,
        env.date.as_deref(),
    )?;
    let has_attachments = parts.body_structure.is_some_and(has_non_inline_attachments);

    let summary = MessageSummary {
        id: MessageId::new(),
        account_id: parts.account_id,
        folder_id: parts.folder_id,
        thread_id: None,
        from,
        to,
        cc,
        subject,
        preview: String::new(),
        received_at,
        flags: parts.flags,
        has_attachments,
    };

    Ok(SyncedMessage {
        remote_id: RemoteMessageId::Imap(ImapMessageId {
            mailbox: parts.mailbox_name.to_string(),
            uid_validity: parts.uid_validity,
            uid: parts.uid,
        }),
        summary,
    })
}

/// Converts raw IMAP `FETCH` attribute values (`UID`, `FLAGS`, `INTERNALDATE`,
/// `ENVELOPE`, `BODYSTRUCTURE`) into a normalized [`SyncedMessage`].
///
/// # Errors
/// Returns [`ProviderError::Protocol`] if the `UID` or `ENVELOPE` attribute is missing.
pub fn map_fetch_attrs_to_summary(
    account_id: AccountId,
    folder_id: FolderId,
    mailbox_name: &str,
    uid_validity: u32,
    attrs: &[AttributeValue<'_>],
) -> Result<SyncedMessage, ProviderError> {
    let mut uid: Option<u32> = None;
    let mut flags = MessageFlags::default();
    let mut internal_date_raw: Option<&str> = None;
    let mut envelope: Option<&Envelope<'_>> = None;
    let mut body_structure: Option<&BodyStructure<'_>> = None;

    for attr in attrs {
        match attr {
            AttributeValue::Uid(val) => uid = Some(*val),
            AttributeValue::Flags(raw_flags) => flags = map_raw_flags(raw_flags),
            AttributeValue::InternalDate(raw_date) => internal_date_raw = Some(raw_date.as_ref()),
            AttributeValue::Envelope(env) => envelope = Some(env),
            AttributeValue::BodyStructure(bs) => body_structure = Some(bs),
            _ => {}
        }
    }

    let uid =
        uid.ok_or_else(|| ProviderError::Protocol("FETCH response missing UID".to_string()))?;
    let env = envelope
        .ok_or_else(|| ProviderError::Protocol("FETCH response missing ENVELOPE".to_string()))?;
    let internal_date_millis = internal_date_raw.and_then(|raw| {
        DateTime::parse_from_str(raw, IMAP_INTERNALDATE_FORMAT)
            .ok()
            .map(|dt| dt.timestamp_millis().max(0))
    });

    map_fetch_parts_to_summary(&FetchedMessageParts {
        account_id,
        folder_id,
        mailbox_name,
        uid_validity,
        uid,
        flags,
        internal_date_unix_millis: internal_date_millis,
        envelope: env,
        body_structure,
    })
}

/// Maps a parsed `imap_proto::Response::Fetch` into a [`SyncedMessage`].
///
/// # Errors
/// Returns [`ProviderError::Protocol`] if `response` is not a `FETCH` payload or lacks required fields.
pub fn map_fetch_response_to_summary(
    account_id: AccountId,
    folder_id: FolderId,
    mailbox_name: &str,
    uid_validity: u32,
    response: &Response<'_>,
) -> Result<SyncedMessage, ProviderError> {
    let Response::Fetch(_, attrs) = response else {
        return Err(ProviderError::Protocol(
            "expected IMAP FETCH response".to_string(),
        ));
    };
    map_fetch_attrs_to_summary(account_id, folder_id, mailbox_name, uid_validity, attrs)
}

fn map_raw_flags(raw_flags: &[std::borrow::Cow<'_, str>]) -> MessageFlags {
    let mut flags = MessageFlags::default();
    for flag in raw_flags {
        let lower = flag.as_ref().to_ascii_lowercase();
        match lower.as_str() {
            "\\seen" => flags.seen = true,
            "\\flagged" => flags.flagged = true,
            "\\answered" => flags.answered = true,
            "\\draft" => flags.draft = true,
            _ => {}
        }
    }
    flags
}

fn map_address_list(list: Option<&[Address<'_>]>) -> Vec<MailAddress> {
    list.unwrap_or_default()
        .iter()
        .filter_map(map_imap_address)
        .collect()
}

fn map_imap_address(addr: &Address<'_>) -> Option<MailAddress> {
    let local = addr.mailbox.as_deref().map(|b| {
        String::from_utf8_lossy(&unescape_imap_string(b))
            .trim()
            .to_string()
    })?;
    let host = addr.host.as_deref().map(|b| {
        String::from_utf8_lossy(&unescape_imap_string(b))
            .trim()
            .to_string()
    })?;
    let combined = format!("{local}@{host}");
    let display_name = addr
        .name
        .as_deref()
        .map(decode_header_bytes)
        .filter(|name| !name.is_empty());
    MailAddress::parse(&combined, display_name).ok()
}

fn fallback_unknown_address() -> MailAddress {
    match MailAddress::parse("unknown@invalid.local", None) {
        Ok(addr) => addr,
        Err(_) => unreachable!("static fallback email address is always valid"),
    }
}

fn parse_received_timestamp_from_millis_or_header(
    internal_date_unix_millis: Option<i64>,
    envelope_date: Option<&[u8]>,
) -> Result<Timestamp, ProviderError> {
    if let Some(millis) = internal_date_unix_millis {
        return Timestamp::from_unix_millis(millis.max(0))
            .map_err(|err| ProviderError::Protocol(err.to_string()));
    }

    if let Some(raw_bytes) = envelope_date {
        let text = String::from_utf8_lossy(raw_bytes);
        if let Ok(dt) = DateTime::parse_from_rfc2822(text.trim()) {
            return Timestamp::from_unix_millis(dt.timestamp_millis().max(0))
                .map_err(|err| ProviderError::Protocol(err.to_string()));
        }
    }

    Timestamp::from_unix_millis(0).map_err(|err| ProviderError::Protocol(err.to_string()))
}

fn has_non_inline_attachments(bs: &BodyStructure<'_>) -> bool {
    match bs {
        BodyStructure::Multipart { bodies, .. } => bodies.iter().any(has_non_inline_attachments),
        BodyStructure::Basic { common, .. }
        | BodyStructure::Text { common, .. }
        | BodyStructure::Message { common, .. } => common
            .disposition
            .as_ref()
            .is_some_and(|disp| disp.ty.eq_ignore_ascii_case("attachment")),
    }
}

/// Removes the escapes of an IMAP quoted string (`\"` and `\\`).
///
/// `imap-proto` hands back the bytes found between the quotes without
/// decoding them, and gives a literal the same type: nothing tells the two
/// apart afterwards. A literal is sent as is and must keep its backslashes.
/// The content itself settles most cases: in a quoted string, every backslash
/// is followed by `"` or `\`, every `"` is escaped, and there is no line
/// break. Bytes that break one of these rules can only come from a literal and
/// are returned untouched.
///
/// One case stays ambiguous: a literal whose own text happens to contain only
/// well-formed `\"` or `\\` pairs. It is read as a quoted string, since
/// servers send far more escaped quotes than such literals.
fn unescape_imap_string(bytes: &[u8]) -> Cow<'_, [u8]> {
    if !bytes.contains(&b'\\') {
        return Cow::Borrowed(bytes);
    }
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut rest = bytes.iter().copied();
    while let Some(byte) = rest.next() {
        match byte {
            b'\\' => match rest.next() {
                Some(escaped @ (b'"' | b'\\')) => decoded.push(escaped),
                // A backslash before anything else: not a quoted string.
                _ => return Cow::Borrowed(bytes),
            },
            // A bare quote or a line break cannot appear in a quoted string.
            b'"' | b'\r' | b'\n' => return Cow::Borrowed(bytes),
            other => decoded.push(other),
        }
    }
    Cow::Owned(decoded)
}

fn decode_header_bytes(bytes: &[u8]) -> String {
    let bytes = unescape_imap_string(bytes);
    let raw = String::from_utf8_lossy(&bytes);
    let decoded = decode_rfc2047(raw.as_ref());
    unfold_rfc5322(&decoded).trim().to_string()
}

fn unfold_rfc5322(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\r' && chars.peek() == Some(&'\n') {
            let mut lookahead = chars.clone();
            let _ = lookahead.next();
            if matches!(lookahead.peek(), Some(' ' | '\t')) {
                let _ = chars.next();
                continue;
            }
        } else if ch == '\n' && matches!(chars.peek(), Some(' ' | '\t')) {
            continue;
        }
        out.push(ch);
    }

    out
}

/// Decodes basic RFC 2047 `=?charset?B|Q?payload?=` encoded words in UTF-8.
#[must_use]
pub fn decode_rfc2047(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut prev_was_encoded = false;

    while let Some(start) = rest.find("=?") {
        let prefix = &rest[..start];
        if !(prev_was_encoded && prefix.chars().all(char::is_whitespace)) {
            out.push_str(prefix);
        }

        let after_start = &rest[start + 2..];
        let Some((charset_end, encoding_sep)) = find_encoded_word_parts(after_start) else {
            out.push_str(&rest[..start + 2]);
            rest = &rest[start + 2..];
            prev_was_encoded = false;
            continue;
        };

        let encoding_char = &after_start[charset_end + 1..encoding_sep];
        let payload_and_tail = &after_start[encoding_sep + 1..];
        let Some(end_idx) = payload_and_tail.find("?=") else {
            out.push_str(&rest[..start + 2]);
            rest = &rest[start + 2..];
            prev_was_encoded = false;
            continue;
        };

        let payload = &payload_and_tail[..end_idx];
        let decoded = decode_rfc2047_payload(encoding_char, payload);
        if let Some(text) = decoded {
            out.push_str(&text);
            prev_was_encoded = true;
            rest = &payload_and_tail[end_idx + 2..];
        } else {
            out.push_str(&rest[..start + 2 + encoding_sep + 1 + end_idx + 2]);
            prev_was_encoded = false;
            rest = &payload_and_tail[end_idx + 2..];
        }
    }

    out.push_str(rest);
    out
}

fn find_encoded_word_parts(after_start: &str) -> Option<(usize, usize)> {
    let first_q = after_start.find('?')?;
    let second_q_rel = after_start[first_q + 1..].find('?')?;
    let second_q = first_q + 1 + second_q_rel;
    Some((first_q, second_q))
}

fn decode_rfc2047_payload(encoding: &str, payload: &str) -> Option<String> {
    match encoding.to_ascii_uppercase().as_str() {
        "B" => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(payload.as_bytes())
                .ok()?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        "Q" => {
            let mut bytes = Vec::with_capacity(payload.len());
            let raw = payload.as_bytes();
            let mut i = 0;
            while i < raw.len() {
                match raw[i] {
                    b'_' => {
                        bytes.push(b' ');
                        i += 1;
                    }
                    b'=' if i + 2 < raw.len() => {
                        let hex = std::str::from_utf8(&raw[i + 1..i + 3]).ok()?;
                        let byte = u8::from_str_radix(hex, 16).ok()?;
                        bytes.push(byte);
                        i += 3;
                    }
                    other => {
                        bytes.push(other);
                        i += 1;
                    }
                }
            }
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_special_use_attributes_and_inbox_name() {
        assert_eq!(map_special_use_role(&[], "inbox"), FolderRole::Inbox);
        assert_eq!(
            map_special_use_role(&[NameAttribute::Sent], "[Gmail]/Sent Mail"),
            FolderRole::Sent
        );
        assert_eq!(
            map_special_use_role(&[NameAttribute::Drafts], "Drafts"),
            FolderRole::Drafts
        );
        assert_eq!(
            map_special_use_role(&[NameAttribute::Trash], "Trash"),
            FolderRole::Trash
        );
        assert_eq!(
            map_special_use_role(&[NameAttribute::Junk], "Spam"),
            FolderRole::Spam
        );
        assert_eq!(
            map_special_use_role(&[NameAttribute::Archive], "Archive"),
            FolderRole::Archive
        );
        assert_eq!(map_special_use_role(&[], "Projects"), FolderRole::Custom);
    }

    #[test]
    fn maps_fetch_envelope_flags_internaldate_and_bodystructure()
    -> Result<(), Box<dyn std::error::Error>> {
        let raw = concat!(
            "* 15 FETCH (",
            "UID 9042 ",
            "FLAGS (\\Seen \\Flagged) ",
            "INTERNALDATE \"21-Dec-2026 10:15:30 +0100\" ",
            "ENVELOPE (\"Mon, 21 Dec 2026 10:15:00 +0100\" ",
            "\"=?UTF-8?B?UmVwb3J0IMOpdMOp?=\" ",
            "((\"Alice Example\" NIL \"alice\" \"example.org\")) ",
            "NIL NIL ",
            "((\"Bob\" NIL \"bob\" \"example.net\")) ",
            "((\"Charlie\" NIL \"charlie\" \"example.org\")) ",
            "NIL NIL \"<msg-1@example.org>\") ",
            "BODYSTRUCTURE ((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"7BIT\" 120 5 NIL NIL NIL NIL)",
            "(\"APPLICATION\" \"PDF\" (\"NAME\" \"doc.pdf\") NIL NIL \"BASE64\" 2048 NIL (\"ATTACHMENT\" (\"FILENAME\" \"doc.pdf\")) NIL NIL) \"MIXED\" NIL NIL NIL NIL)",
            ")\r\n"
        );

        let parsed = Response::parse(raw.as_bytes());
        let Ok((_, ref resp)) = parsed else {
            return Err("failed to parse synthetic RFC 3501 FETCH response".into());
        };

        let account_id = AccountId::new();
        let folder_id = FolderId::new();
        let synced = map_fetch_response_to_summary(account_id, folder_id, "INBOX", 555, resp)?;

        assert_eq!(
            synced.remote_id,
            RemoteMessageId::Imap(ImapMessageId {
                mailbox: "INBOX".to_string(),
                uid_validity: 555,
                uid: 9042,
            })
        );
        assert_eq!(synced.summary.subject, "Report été");
        assert_eq!(synced.summary.from.as_str(), "alice@example.org");
        assert_eq!(synced.summary.from.display_name(), Some("Alice Example"));
        assert_eq!(synced.summary.to.len(), 1);
        assert_eq!(synced.summary.to[0].as_str(), "bob@example.net");
        assert_eq!(synced.summary.cc.len(), 1);
        assert_eq!(synced.summary.cc[0].as_str(), "charlie@example.org");
        assert!(synced.summary.flags.seen);
        assert!(synced.summary.flags.flagged);
        assert!(!synced.summary.flags.answered);
        assert!(!synced.summary.flags.draft);
        assert!(synced.summary.has_attachments);
        assert!(synced.summary.received_at.as_millis() > 0);
        Ok(())
    }

    #[test]
    fn decodes_rfc2047_q_and_b_words() {
        assert_eq!(
            decode_rfc2047("=?UTF-8?Q?Bonjour_=C3=A0_tous?="),
            "Bonjour à tous"
        );
        assert_eq!(
            decode_rfc2047("=?UTF-8?B?UmVwb3J0?= =?UTF-8?B?IMOpdMOp?="),
            "Report été"
        );
    }

    #[test]
    fn unfolds_and_trims_envelope_subject_and_sender_name_after_rfc2047()
    -> Result<(), Box<dyn std::error::Error>> {
        let subject_lit = "\r\n =?UTF-8?Q?Re=3A_Suivi_?=\r\n =?UTF-8?Q?dossier?=\r\n urgent  ";
        let name_lit = "\r\n =?UTF-8?B?QWxpxI1l?=\r\n Example  ";
        let raw = format!(
            concat!(
                "* 22 FETCH (",
                "UID 42 ",
                "FLAGS () ",
                "INTERNALDATE \"21-Dec-2026 12:00:00 +0100\" ",
                "ENVELOPE (\"Mon, 21 Dec 2026 12:00:00 +0100\" ",
                "{{{subject_len}}}\r\n{subject_lit} ",
                "(({{{name_len}}}\r\n{name_lit} NIL \"alice\" \"example.org\")) ",
                "NIL NIL NIL NIL NIL NIL \"<msg-22@example.org>\")",
                ")\r\n"
            ),
            subject_len = subject_lit.len(),
            subject_lit = subject_lit,
            name_len = name_lit.len(),
            name_lit = name_lit,
        );

        let parsed = Response::parse(raw.as_bytes());
        let Ok((_, ref resp)) = parsed else {
            return Err("failed to parse folded RFC 3501 FETCH response".into());
        };

        let synced =
            map_fetch_response_to_summary(AccountId::new(), FolderId::new(), "INBOX", 77, resp)?;

        assert_eq!(synced.summary.subject, "Re: Suivi dossier urgent");
        assert_eq!(synced.summary.from.display_name(), Some("Aliče Example"));
        Ok(())
    }

    #[test]
    fn unfolds_folded_subject_starting_with_leading_crlf() {
        let folded_raw = b"\r\n Subject starting\r\n after newline  ";
        assert_eq!(
            decode_header_bytes(folded_raw),
            "Subject starting after newline"
        );

        let folded_encoded = b"\r\n =?UTF-8?Q?Bonjour?=\r\n suite\r\n ";
        assert_eq!(decode_header_bytes(folded_encoded), "Bonjour suite");

        let encoded_with_outer_spaces = b"\r\n =?UTF-8?Q?_Trimmed_?=\r\n ";
        assert_eq!(decode_header_bytes(encoded_with_outer_spaces), "Trimmed");
    }

    #[test]
    fn quoted_string_escapes_are_removed_and_literals_are_kept() {
        let unescape = |text: &str| {
            String::from_utf8_lossy(&unescape_imap_string(text.as_bytes())).into_owned()
        };
        // Quoted strings, as the server escapes them.
        assert_eq!(unescape(r#"Re: \"Budget\" 2027"#), r#"Re: "Budget" 2027"#);
        assert_eq!(unescape(r"C:\\Users\\morgan"), r"C:\Users\morgan");
        assert_eq!(unescape(r#"\\\""#), r#"\""#);
        assert_eq!(unescape("no escape"), "no escape");
        // Only a literal can hold these: nothing is removed.
        assert_eq!(unescape(r"C:\Users\morgan"), r"C:\Users\morgan");
        assert_eq!(unescape(r#"say "hi" \o/"#), r#"say "hi" \o/"#);
        assert_eq!(unescape(r#"a \" then a bare ""#), r#"a \" then a bare ""#);
        assert_eq!(unescape("ends with \\"), "ends with \\");
        assert_eq!(unescape("two\r\n lines \\\""), "two\r\n lines \\\"");
    }

    #[test]
    fn envelope_subject_and_sender_name_lose_their_imap_escapes()
    -> Result<(), Box<dyn std::error::Error>> {
        // The subject is a quoted string, the second one a literal with real
        // backslashes; the sender name is quoted, with an encoded word after
        // the escaped quotes.
        let literal_subject = r#"Path C:\tmp and a "quote""#;
        let fetch = |uid: u32, subject: &str| {
            format!(
                concat!(
                    "* {uid} FETCH (UID {uid} FLAGS () ",
                    "INTERNALDATE \"21-Dec-2026 10:15:30 +0100\" ",
                    "ENVELOPE (\"Mon, 21 Dec 2026 10:15:00 +0100\" {subject} ",
                    "((\"Camille \\\"Cam\\\" =?UTF-8?Q?Rou=C3=A9?=\" NIL \"camille\" \"example.org\")) ",
                    "NIL NIL ((NIL NIL \"reader\" \"example.org\")) NIL NIL NIL \"<m{uid}@example.org>\"))\r\n"
                ),
                uid = uid,
                subject = subject,
            )
        };
        let quoted = fetch(1, r#""Re: \"Budget\" \\ plan""#);
        let literal = fetch(
            2,
            &format!("{{{}}}\r\n{literal_subject}", literal_subject.len()),
        );

        let summary = |raw: &str| -> Result<MessageSummary, Box<dyn std::error::Error>> {
            let (_, response) =
                Response::parse(raw.as_bytes()).map_err(|err| format!("parse: {err:?}"))?;
            let synced = map_fetch_response_to_summary(
                AccountId::new(),
                FolderId::new(),
                "INBOX",
                1,
                &response,
            )?;
            Ok(synced.summary)
        };

        let from_quoted = summary(&quoted)?;
        assert_eq!(from_quoted.subject, r#"Re: "Budget" \ plan"#);
        assert_eq!(
            from_quoted.from.display_name(),
            Some(r#"Camille "Cam" Roué"#)
        );
        assert_eq!(from_quoted.from.as_str(), "camille@example.org");

        let from_literal = summary(&literal)?;
        assert_eq!(from_literal.subject, literal_subject);
        Ok(())
    }
}

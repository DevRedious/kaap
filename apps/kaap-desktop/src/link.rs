//! What the reader is told about a link before it opens.
//!
//! The document engine reports a clicked link by its address only. The text
//! the mail showed for it comes from `kaap-render`, which lists every link of
//! the prepared body. Several links may share one address: all their texts are
//! examined, and one misleading text is enough to warn.

use blitz_traits::net::Url;
use kaap_ui::inbox::{LinkPromptView, LinkWarning};

/// File extensions that look like a top-level domain in a link text
/// (`report.pdf`), and must not be read as a site name.
const FILE_EXTENSIONS: &[&str] = &[
    "pdf", "html", "htm", "php", "asp", "aspx", "jsp", "txt", "csv", "md", "doc", "docx", "xls",
    "xlsx", "ppt", "pptx", "odt", "ods", "zip", "gz", "tar", "rar", "png", "jpg", "jpeg", "gif",
    "svg", "webp", "mp3", "mp4", "ics", "eml", "json", "xml", "js", "css", "rs", "py", "exe",
];

/// Builds the confirmation shown for `url`, given the texts the mail showed
/// for the links leading to it.
#[must_use]
pub fn inspect(url: &str, texts: &[&str]) -> LinkPromptView {
    let parsed = Url::parse(url).ok();
    let host = parsed.as_ref().and_then(real_host).unwrap_or_default();

    let mut warnings = Vec::new();
    if let Some(shown) = texts
        .iter()
        .flat_map(|text| shown_hosts(text))
        .find(|shown| !host.is_empty() && !same_site(shown, &host))
    {
        warnings.push(LinkWarning::TextShowsOtherDomain { shown });
    }
    if let Some(parsed) = &parsed
        && (!parsed.username().is_empty() || parsed.password().is_some())
    {
        warnings.push(LinkWarning::Credentials);
    }
    if host.split('.').any(|label| label.starts_with("xn--")) {
        warnings.push(LinkWarning::Punycode);
    }

    LinkPromptView {
        host,
        url: url.to_string(),
        warnings,
    }
}

/// Domain the address really leads to. For `mailto:`, the domain of the first
/// recipient.
fn real_host(url: &Url) -> Option<String> {
    if url.scheme() == "mailto" {
        let recipient = url.path().split([',', '?']).next()?;
        let (_, domain) = recipient.rsplit_once('@')?;
        return Some(domain.to_ascii_lowercase());
    }
    url.host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
}

/// Domains a link text shows, when it reads like one or several addresses.
fn shown_hosts(text: &str) -> Vec<String> {
    text.split_whitespace().filter_map(shown_host).collect()
}

fn shown_host(word: &str) -> Option<String> {
    let word = word
        .trim_matches(|c: char| !(c.is_alphanumeric() || c == '/'))
        .to_lowercase();
    if word.contains("://") {
        return Url::parse(&word).ok().as_ref().and_then(real_host);
    }
    // A mail address: its domain is what the reader sees.
    let word = word
        .rsplit_once('@')
        .map_or(word.as_str(), |(_, domain)| domain);
    let name = word.split(['/', '?', '#', ':']).next()?;
    let name = name.trim_end_matches('.');
    let labels: Vec<&str> = name.split('.').collect();
    let last = labels.last()?;
    let looks_like_domain = labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
        && last.chars().count() >= 2
        && last.chars().all(char::is_alphabetic)
        && !FILE_EXTENSIONS.contains(last);
    looks_like_domain.then(|| name.to_string())
}

/// Whether two domains are the same or one is a subdomain of the other.
///
/// Without the public suffix list, two sites under one shared suffix of two
/// labels (`a.co.uk` shown, `co.uk` real) cannot be told apart; the comparison
/// errs on the side of warning in every other case.
fn same_site(shown: &str, real: &str) -> bool {
    let shown = shown.trim_start_matches("www.");
    let real = real.trim_start_matches("www.");
    shown == real || shown.ends_with(&format!(".{real}")) || real.ends_with(&format!(".{shown}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warnings(url: &str, texts: &[&str]) -> Vec<LinkWarning> {
        inspect(url, texts).warnings
    }

    #[test]
    fn the_real_domain_is_isolated_from_the_address() {
        let view = inspect(
            "https://Login.Example.NET:8443/a/b?next=https://example.org",
            &[],
        );
        assert_eq!(view.host, "login.example.net");
        assert_eq!(
            view.url,
            "https://Login.Example.NET:8443/a/b?next=https://example.org"
        );
        assert_eq!(view.warnings, Vec::new());

        assert_eq!(
            inspect("mailto:someone@example.org?subject=Hi", &[]).host,
            "example.org"
        );
    }

    #[test]
    fn a_text_showing_another_domain_is_reported() {
        let other = |shown: &str| {
            vec![LinkWarning::TextShowsOtherDomain {
                shown: shown.to_string(),
            }]
        };
        let real = "https://example.org/real-target";
        assert_eq!(
            warnings(real, &["https://bank.example.net/login"]),
            other("bank.example.net")
        );
        assert_eq!(
            warnings(real, &["www.example.net"]),
            other("www.example.net")
        );
        assert_eq!(
            warnings(real, &["Sign in at example.net."]),
            other("example.net")
        );
        // The look-alike trick: the real site as a prefix of another one.
        assert_eq!(
            warnings("https://example.org.example.net/", &["example.org"]),
            other("example.org")
        );
        // One honest text does not excuse a misleading one for the same address.
        assert_eq!(
            warnings(real, &["Click here", "EXAMPLE.NET/account"]),
            other("example.net")
        );
        assert_eq!(
            warnings("mailto:someone@example.org", &["help@example.net"]),
            other("example.net")
        );
    }

    #[test]
    fn honest_or_plain_texts_raise_nothing() {
        let real = "https://www.example.org/page";
        for text in [
            "Click here",
            "example.org",
            "https://example.org/page",
            "news.example.org",
            "Download report.pdf",
            "See section 1.2, e.g. the intro.",
            "",
        ] {
            assert_eq!(warnings(real, &[text]), Vec::new(), "text: {text}");
        }
        assert_eq!(
            warnings("https://click.news.example.org/t/abc", &["example.org"]),
            Vec::new()
        );
        assert_eq!(
            warnings("mailto:someone@example.org", &["someone@example.org"]),
            Vec::new()
        );
    }

    #[test]
    fn an_identifier_before_the_at_sign_is_reported() {
        let view = inspect("https://example.org@example.net/login", &[]);
        assert_eq!(view.host, "example.net");
        assert_eq!(view.warnings, vec![LinkWarning::Credentials]);
        assert_eq!(
            warnings("https://user:secret@example.net/", &[]),
            vec![LinkWarning::Credentials]
        );
    }

    #[test]
    fn a_punycode_domain_is_reported() {
        // What the engine reports for a name written with non-ASCII letters.
        let view = inspect("https://xn--exmple-cua.org/", &["example.org"]);
        assert_eq!(view.host, "xn--exmple-cua.org");
        assert_eq!(
            view.warnings,
            vec![
                LinkWarning::TextShowsOtherDomain {
                    shown: "example.org".to_string()
                },
                LinkWarning::Punycode,
            ]
        );
        assert_eq!(
            warnings("https://shop.xn--bcher-kva.example/", &[]),
            vec![LinkWarning::Punycode]
        );
        assert_eq!(warnings("https://example.org/xn--path", &[]), Vec::new());
    }
}

//! Application stylesheet: embedded fonts, theme tokens, and component rules.

use std::fmt::Write as _;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::theme::theme_css;

/// Atkinson Hyperlegible fonts (SIL OFL 1.1) embedded in the binary.
struct EmbeddedFont {
    family: &'static str,
    weight: u16,
    bytes: &'static [u8],
}

const FONTS: [EmbeddedFont; 5] = [
    EmbeddedFont {
        family: "Atkinson Hyperlegible Next",
        weight: 400,
        bytes: include_bytes!(
            "../../../assets/brand/fonts/atkinson-hyperlegible-next-latin-400-normal.ttf"
        ),
    },
    EmbeddedFont {
        family: "Atkinson Hyperlegible Next",
        weight: 500,
        bytes: include_bytes!(
            "../../../assets/brand/fonts/atkinson-hyperlegible-next-latin-500-normal.ttf"
        ),
    },
    EmbeddedFont {
        family: "Atkinson Hyperlegible Next",
        weight: 600,
        bytes: include_bytes!(
            "../../../assets/brand/fonts/atkinson-hyperlegible-next-latin-600-normal.ttf"
        ),
    },
    EmbeddedFont {
        family: "Atkinson Hyperlegible Mono",
        weight: 400,
        bytes: include_bytes!(
            "../../../assets/brand/fonts/atkinson-hyperlegible-mono-latin-400-normal.ttf"
        ),
    },
    EmbeddedFont {
        family: "Atkinson Hyperlegible Mono",
        weight: 500,
        bytes: include_bytes!(
            "../../../assets/brand/fonts/atkinson-hyperlegible-mono-latin-500-normal.ttf"
        ),
    },
];

const COMPONENTS_CSS: &str = include_str!("../assets/styles/components.css");

/// Returns the raw bytes of every embedded font, for hosts that register fonts
/// directly with the text engine instead of going through `@font-face`.
#[must_use]
pub fn embedded_font_files() -> Vec<&'static [u8]> {
    FONTS.iter().map(|font| font.bytes).collect()
}

fn font_face_css() -> String {
    let mut out = String::new();
    for font in &FONTS {
        let _ = writeln!(
            out,
            "@font-face {{ font-family: \"{}\"; font-style: normal; font-weight: {}; \
             src: url(\"data:font/ttf;base64,{}\") format(\"ttf\"); }}",
            font.family,
            font.weight,
            STANDARD.encode(font.bytes)
        );
    }
    out
}

static STYLESHEET: LazyLock<String> = LazyLock::new(|| {
    let mut out = theme_css();
    out.push_str(COMPONENTS_CSS);
    out
});

static FONT_STYLESHEET_HREF: LazyLock<String> =
    LazyLock::new(|| format!("data:text/css;base64,{}", STANDARD.encode(font_face_css())));

/// Theme tokens and component rules, for an inline `<style>` element. Built once.
#[must_use]
pub fn stylesheet() -> &'static str {
    STYLESHEET.as_str()
}

/// `data:` URL of the stylesheet that declares the embedded fonts.
///
/// Blitz only loads `@font-face` sources from linked stylesheets, not from inline
/// `<style>` elements, so the fonts travel in a `<link rel="stylesheet">`.
#[must_use]
pub fn font_stylesheet_href() -> &'static str {
    FONT_STYLESHEET_HREF.as_str()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::theme::Token;

    #[test]
    fn components_only_use_declared_color_tokens() {
        let known: BTreeSet<String> = Token::BASE
            .iter()
            .chain(Token::DERIVED.iter())
            .map(|token| format!("--kaap-{}", token.name()))
            .chain(
                crate::theme::FONT_STACKS
                    .iter()
                    .map(|(name, _)| format!("--kaap-{name}")),
            )
            .collect();
        for (index, _) in COMPONENTS_CSS.match_indices("var(") {
            let rest = &COMPONENTS_CSS[index + 4..];
            let name = rest.split(')').next().unwrap_or_default().trim();
            assert!(known.contains(name), "unknown custom property {name}");
        }
    }

    #[test]
    fn components_never_hard_code_a_color() {
        for line in COMPONENTS_CSS.lines() {
            let declaration = line.trim();
            if declaration.starts_with("/*") || declaration.starts_with('*') {
                continue;
            }
            assert!(
                !declaration.contains('#') && !declaration.contains("rgb("),
                "hard-coded color in: {declaration}"
            );
        }
    }

    #[test]
    fn stylesheet_embeds_fonts_tokens_and_components() {
        let css = stylesheet();
        assert_eq!(font_face_css().matches("@font-face").count(), FONTS.len());
        assert!(font_stylesheet_href().starts_with("data:text/css;base64,"));
        assert!(!css.contains("@font-face"));
        assert!(css.contains("--kaap-bg-app: #121417;"));
        assert!(css.contains(".k-btn--primary"));
        assert_eq!(embedded_font_files().len(), FONTS.len());
    }
}

//! Typed design tokens: the single source of truth for KAAP colors.
//!
//! The CSS custom properties used by every component, and the brand token files
//! under `assets/brand/colors/`, are generated from the palettes defined here.

use std::fmt::Write as _;

/// Opaque sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Color {
    /// Builds a color from a `0xRRGGBB` value.
    #[must_use]
    pub const fn from_rgb(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as u8,
            g: ((rgb >> 8) & 0xff) as u8,
            b: (rgb & 0xff) as u8,
        }
    }

    /// Returns the `#RRGGBB` form.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Composites `self` at `percent` opacity (0 to 100) over `base`.
    #[must_use]
    pub const fn over(self, base: Self, percent: u32) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a weighted mean of two bytes fits in a byte"
        )]
        const fn channel(top: u8, bottom: u8, percent: u32) -> u8 {
            let mixed = (top as u32 * percent + bottom as u32 * (100 - percent) + 50) / 100;
            mixed as u8
        }
        let percent = if percent > 100 { 100 } else { percent };
        Self {
            r: channel(self.r, base.r, percent),
            g: channel(self.g, base.g, percent),
            b: channel(self.b, base.b, percent),
        }
    }

    /// WCAG 2 relative luminance.
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        fn linear(channel: u8) -> f64 {
            let value = f64::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG 2 contrast ratio between two colors, from 1 to 21.
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
    }
}

/// Name of a color token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Token {
    /// Window background.
    BgApp,
    /// Sidebar background.
    BgSidebar,
    /// Cards, fields, and panels.
    BgSurface,
    /// Raised surfaces and neutral tags.
    BgElevated,
    /// Hovered or selected rows.
    BgHover,
    /// Hairline borders.
    BorderDefault,
    /// Control borders.
    BorderStrong,
    /// Main text.
    TextPrimary,
    /// Supporting text.
    TextSecondary,
    /// Hints, placeholders, and metadata.
    TextMuted,
    /// Accent fill and accent text.
    AccentDefault,
    /// Hovered accent fill.
    AccentHover,
    /// Tinted accent background.
    AccentSubtle,
    /// Text placed on an accent fill.
    TextOnAccent,
    /// Error text and marks.
    StatusDanger,
    /// Warning text and marks.
    StatusWarning,
    /// Shortcut capsule placed on an accent fill (computed).
    BgOnAccentTint,
    /// Error banner background.
    StatusDangerSubtle,
    /// Error banner border.
    StatusDangerBorder,
    /// Warning banner background.
    StatusWarningSubtle,
    /// Warning banner border.
    StatusWarningBorder,
    /// Gap drawn between a focused control and its focus ring.
    FocusGap,
    /// Background of a text field while it is being edited. Always light,
    /// because Blitz paints the caret black.
    FieldActiveBg,
    /// Text of a field while it is being edited.
    FieldActiveText,
    /// Placeholder, icon and key capsule of a field while it is being edited.
    FieldActiveMuted,
}

impl Token {
    /// Tokens defined by the brand palette, in file order.
    pub const BASE: [Self; 16] = [
        Self::BgApp,
        Self::BgSidebar,
        Self::BgSurface,
        Self::BgElevated,
        Self::BgHover,
        Self::BorderDefault,
        Self::BorderStrong,
        Self::TextPrimary,
        Self::TextSecondary,
        Self::TextMuted,
        Self::AccentDefault,
        Self::AccentHover,
        Self::AccentSubtle,
        Self::TextOnAccent,
        Self::StatusDanger,
        Self::StatusWarning,
    ];

    /// Tokens added by the interface to the brand palette, in file order.
    pub const DERIVED: [Self; 9] = [
        Self::BgOnAccentTint,
        Self::StatusDangerSubtle,
        Self::StatusDangerBorder,
        Self::StatusWarningSubtle,
        Self::StatusWarningBorder,
        Self::FocusGap,
        Self::FieldActiveBg,
        Self::FieldActiveText,
        Self::FieldActiveMuted,
    ];

    /// Kebab-case token name, without the `--kaap-` prefix.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BgApp => "bg-app",
            Self::BgSidebar => "bg-sidebar",
            Self::BgSurface => "bg-surface",
            Self::BgElevated => "bg-elevated",
            Self::BgHover => "bg-hover",
            Self::BorderDefault => "border-default",
            Self::BorderStrong => "border-strong",
            Self::TextPrimary => "text-primary",
            Self::TextSecondary => "text-secondary",
            Self::TextMuted => "text-muted",
            Self::AccentDefault => "accent-default",
            Self::AccentHover => "accent-hover",
            Self::AccentSubtle => "accent-subtle",
            Self::TextOnAccent => "text-on-accent",
            Self::StatusDanger => "status-danger",
            Self::StatusWarning => "status-warning",
            Self::BgOnAccentTint => "bg-on-accent-tint",
            Self::StatusDangerSubtle => "status-danger-subtle",
            Self::StatusDangerBorder => "status-danger-border",
            Self::StatusWarningSubtle => "status-warning-subtle",
            Self::StatusWarningBorder => "status-warning-border",
            Self::FocusGap => "focus-gap",
            Self::FieldActiveBg => "field-active-bg",
            Self::FieldActiveText => "field-active-text",
            Self::FieldActiveMuted => "field-active-muted",
        }
    }

    /// CSS reference to the token, such as `var(--kaap-bg-app)`.
    #[must_use]
    pub fn var(self) -> String {
        format!("var(--kaap-{})", self.name())
    }
}

/// Resolved theme: the two palettes KAAP ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    /// Dark palette (default).
    Dark,
    /// Light palette.
    Light,
}

impl ThemeMode {
    /// Both modes, dark first.
    pub const ALL: [Self; 2] = [Self::Dark, Self::Light];

    /// Lowercase identifier used in CSS and file names.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    /// Returns the color of `token` in this mode.
    #[must_use]
    pub const fn color(self, token: Token) -> Color {
        let palette = match self {
            Self::Dark => &DARK,
            Self::Light => &LIGHT,
        };
        palette.color(token)
    }
}

/// Theme chosen by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeChoice {
    /// Always dark.
    #[default]
    Dark,
    /// Always light.
    Light,
    /// Follow the operating system setting.
    System,
}

impl ThemeChoice {
    /// The three choices, in display order.
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];

    /// Value of the `data-theme` attribute carried by the root element.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    /// The fixed mode of this choice, or `None` when it follows the system.
    #[must_use]
    pub const fn fixed_mode(self) -> Option<ThemeMode> {
        match self {
            Self::Dark => Some(ThemeMode::Dark),
            Self::Light => Some(ThemeMode::Light),
            Self::System => None,
        }
    }
}

/// Base palette of one mode. Derived tokens are computed from it.
struct Palette {
    bg_app: Color,
    bg_sidebar: Color,
    bg_surface: Color,
    bg_elevated: Color,
    bg_hover: Color,
    border_default: Color,
    border_strong: Color,
    text_primary: Color,
    text_secondary: Color,
    text_muted: Color,
    accent_default: Color,
    accent_hover: Color,
    accent_subtle: Color,
    text_on_accent: Color,
    status_danger: Color,
    status_warning: Color,
    status_danger_subtle: Color,
    status_danger_border: Color,
    status_warning_subtle: Color,
    status_warning_border: Color,
    focus_gap: Color,
    field_active_bg: Color,
    field_active_text: Color,
    field_active_muted: Color,
    /// Opacity of `text-on-accent` over `accent-default` for the shortcut capsule.
    on_accent_tint_percent: u32,
}

impl Palette {
    const fn color(&self, token: Token) -> Color {
        match token {
            Token::BgApp => self.bg_app,
            Token::BgSidebar => self.bg_sidebar,
            Token::BgSurface => self.bg_surface,
            Token::BgElevated => self.bg_elevated,
            Token::BgHover => self.bg_hover,
            Token::BorderDefault => self.border_default,
            Token::BorderStrong => self.border_strong,
            Token::TextPrimary => self.text_primary,
            Token::TextSecondary => self.text_secondary,
            Token::TextMuted => self.text_muted,
            Token::AccentDefault => self.accent_default,
            Token::AccentHover => self.accent_hover,
            Token::AccentSubtle => self.accent_subtle,
            Token::TextOnAccent => self.text_on_accent,
            Token::StatusDanger => self.status_danger,
            Token::StatusWarning => self.status_warning,
            Token::BgOnAccentTint => self
                .text_on_accent
                .over(self.accent_default, self.on_accent_tint_percent),
            Token::StatusDangerSubtle => self.status_danger_subtle,
            Token::StatusDangerBorder => self.status_danger_border,
            Token::StatusWarningSubtle => self.status_warning_subtle,
            Token::StatusWarningBorder => self.status_warning_border,
            Token::FocusGap => self.focus_gap,
            Token::FieldActiveBg => self.field_active_bg,
            Token::FieldActiveText => self.field_active_text,
            Token::FieldActiveMuted => self.field_active_muted,
        }
    }
}

const DARK: Palette = Palette {
    bg_app: Color::from_rgb(0x12_14_17),
    bg_sidebar: Color::from_rgb(0x0B_0C_0E),
    bg_surface: Color::from_rgb(0x18_1B_1F),
    bg_elevated: Color::from_rgb(0x1F_23_28),
    bg_hover: Color::from_rgb(0x2A_2F_36),
    border_default: Color::from_rgb(0x2A_2F_36),
    border_strong: Color::from_rgb(0x3A_41_4A),
    text_primary: Color::from_rgb(0xE6_E8_EC),
    text_secondary: Color::from_rgb(0xC9_CE_D6),
    text_muted: Color::from_rgb(0xB7_BD_C5),
    accent_default: Color::from_rgb(0x3D_DC_97),
    accent_hover: Color::from_rgb(0x7B_E8_B7),
    accent_subtle: Color::from_rgb(0x0E_3B_2A),
    text_on_accent: Color::from_rgb(0x0B_0C_0E),
    status_danger: Color::from_rgb(0xF8_A7_AA),
    status_warning: Color::from_rgb(0xF2_B8_4B),
    status_danger_subtle: Color::from_rgb(0x2A_17_19),
    status_danger_border: Color::from_rgb(0x5A_2A_2D),
    status_warning_subtle: Color::from_rgb(0x2E_26_14),
    status_warning_border: Color::from_rgb(0x5C_4A_1E),
    focus_gap: Color::from_rgb(0x0B_0C_0E),
    field_active_bg: Color::from_rgb(0xE6_E8_EC),
    field_active_text: Color::from_rgb(0x12_14_17),
    field_active_muted: Color::from_rgb(0x43_4A_54),
    on_accent_tint_percent: 16,
};

const LIGHT: Palette = Palette {
    bg_app: Color::from_rgb(0xF7_F8_FA),
    bg_sidebar: Color::from_rgb(0xEE_F0_F3),
    bg_surface: Color::from_rgb(0xFF_FF_FF),
    bg_elevated: Color::from_rgb(0xFF_FF_FF),
    bg_hover: Color::from_rgb(0xE2_E5_EA),
    border_default: Color::from_rgb(0xE2_E5_EA),
    border_strong: Color::from_rgb(0xAE_B5_BF),
    text_primary: Color::from_rgb(0x12_14_17),
    text_secondary: Color::from_rgb(0x3A_41_4A),
    text_muted: Color::from_rgb(0x43_49_53),
    accent_default: Color::from_rgb(0x0E_54_37),
    accent_hover: Color::from_rgb(0x0A_42_2C),
    accent_subtle: Color::from_rgb(0xDD_F7_EB),
    text_on_accent: Color::from_rgb(0xFF_FF_FF),
    status_danger: Color::from_rgb(0x87_25_29),
    status_warning: Color::from_rgb(0x61_44_0E),
    status_danger_subtle: Color::from_rgb(0xFD_EC_EC),
    status_danger_border: Color::from_rgb(0xF2_B8_BA),
    status_warning_subtle: Color::from_rgb(0xFD_F3_DC),
    status_warning_border: Color::from_rgb(0xEB_C9_7A),
    focus_gap: Color::from_rgb(0xFF_FF_FF),
    field_active_bg: Color::from_rgb(0xFF_FF_FF),
    field_active_text: Color::from_rgb(0x12_14_17),
    field_active_muted: Color::from_rgb(0x43_4A_54),
    // 20 % would leave white text at 5.3:1. 8 % is the strongest tint that keeps
    // the capsule text at 7:1 (see ADR 0014).
    on_accent_tint_percent: 8,
};

/// Font stack for interface text.
pub const FONT_SANS: &str = "\"Atkinson Hyperlegible Next\", system-ui, sans-serif";
/// Font stack for times and technical data.
pub const FONT_MONO: &str = "\"Atkinson Hyperlegible Mono\", ui-monospace, monospace";

/// Font custom properties, as `(name, stack)` pairs.
///
/// The embedded files are static instances that name their weight in the family
/// (`Atkinson Hyperlegible Next SemiBold`). Blitz registers a font under its own
/// name and ignores the family declared by `@font-face`, so each weight has its
/// own stack, starting with the instance name (see ADR 0014).
pub const FONT_STACKS: [(&str, &str); 5] = [
    ("font-sans", FONT_SANS),
    (
        "font-sans-medium",
        "\"Atkinson Hyperlegible Next Medium\", \"Atkinson Hyperlegible Next\", system-ui, sans-serif",
    ),
    (
        "font-sans-semibold",
        "\"Atkinson Hyperlegible Next SemiBold\", \"Atkinson Hyperlegible Next\", system-ui, sans-serif",
    ),
    ("font-mono", FONT_MONO),
    (
        "font-mono-medium",
        "\"Atkinson Hyperlegible Mono Medium\", \"Atkinson Hyperlegible Mono\", ui-monospace, monospace",
    ),
];

fn write_declarations(out: &mut String, mode: ThemeMode, indent: &str) {
    for token in Token::BASE.iter().chain(Token::DERIVED.iter()) {
        let _ = writeln!(
            out,
            "{indent}--kaap-{}: {};",
            token.name(),
            mode.color(*token).hex()
        );
    }
}

/// CSS custom properties for the application.
///
/// Dark is the default. `data-theme="light"` forces light, `data-theme="system"`
/// follows `prefers-color-scheme`.
#[must_use]
pub fn theme_css() -> String {
    let mut out = String::new();
    out.push_str(":root, [data-theme=\"dark\"] {\n");
    write_declarations(&mut out, ThemeMode::Dark, "  ");
    for (name, stack) in FONT_STACKS {
        let _ = writeln!(out, "  --kaap-{name}: {stack};");
    }
    out.push_str("}\n[data-theme=\"light\"] {\n");
    write_declarations(&mut out, ThemeMode::Light, "  ");
    out.push_str("}\n@media (prefers-color-scheme: light) {\n  [data-theme=\"system\"] {\n");
    write_declarations(&mut out, ThemeMode::Light, "    ");
    out.push_str("  }\n}\n");
    out
}

/// Content of `assets/brand/colors/kaap-tokens.css`.
#[must_use]
pub fn brand_tokens_css() -> String {
    let mut out = String::from(
        "/* KAAP color tokens. Generated from crates/kaap-ui/src/theme.rs, do not edit by hand. */\n\
         /* Dark is the default theme. Every text and background pair used by the interface reaches 7:1. */\n",
    );
    out.push_str(&theme_css());
    out
}

/// Content of `assets/brand/colors/kaap-tokens.json`.
#[must_use]
pub fn brand_tokens_json() -> String {
    let mut out = String::from("{\n");
    for (index, mode) in ThemeMode::ALL.iter().enumerate() {
        let _ = writeln!(out, "  \"{}\": {{", mode.id());
        let tokens: Vec<Token> = Token::BASE
            .iter()
            .chain(Token::DERIVED.iter())
            .copied()
            .collect();
        for (position, token) in tokens.iter().enumerate() {
            let comma = if position + 1 == tokens.len() {
                ""
            } else {
                ","
            };
            let _ = writeln!(
                out,
                "    \"{}\": \"{}\"{comma}",
                token.name(),
                mode.color(*token).hex()
            );
        }
        let comma = if index + 1 == ThemeMode::ALL.len() {
            ""
        } else {
            ","
        };
        let _ = writeln!(out, "  }}{comma}");
    }
    out.push_str("}\n");
    out
}

/// A text token drawn on a background token somewhere in the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContrastPair {
    /// Text or icon color.
    pub foreground: Token,
    /// Background it is drawn on.
    pub background: Token,
    /// Where the pair is used.
    pub usage: &'static str,
}

const fn pair(foreground: Token, background: Token, usage: &'static str) -> ContrastPair {
    ContrastPair {
        foreground,
        background,
        usage,
    }
}

/// Every text and background pair used by the components. Each must reach
/// [`MIN_CONTRAST`] in both modes. A component may only combine tokens listed here.
pub const CONTRAST_PAIRS: &[ContrastPair] = &[
    pair(
        Token::FieldActiveText,
        Token::FieldActiveBg,
        "text of a field being edited",
    ),
    pair(
        Token::FieldActiveMuted,
        Token::FieldActiveBg,
        "placeholder, magnifier and key capsule of a field being edited",
    ),
    pair(
        Token::TextPrimary,
        Token::BgApp,
        "titles and body on the window",
    ),
    pair(
        Token::TextPrimary,
        Token::BgSidebar,
        "selected folder label",
    ),
    pair(
        Token::TextPrimary,
        Token::BgSurface,
        "cards, fields, secondary button",
    ),
    pair(
        Token::TextPrimary,
        Token::BgElevated,
        "tags and raised surfaces",
    ),
    pair(
        Token::TextPrimary,
        Token::BgHover,
        "hovered and selected rows",
    ),
    pair(
        Token::TextSecondary,
        Token::BgApp,
        "descriptions on the window",
    ),
    pair(
        Token::TextSecondary,
        Token::BgSidebar,
        "folder labels and neutral tags",
    ),
    pair(
        Token::TextSecondary,
        Token::BgSurface,
        "descriptions in cards",
    ),
    pair(
        Token::TextSecondary,
        Token::BgElevated,
        "neutral avatar and setting icon",
    ),
    pair(Token::TextSecondary, Token::BgHover, "hovered folder label"),
    pair(Token::TextMuted, Token::BgApp, "previews, times, hints"),
    pair(
        Token::TextMuted,
        Token::BgSidebar,
        "section titles and counts",
    ),
    pair(
        Token::TextMuted,
        Token::BgSurface,
        "placeholders and metadata",
    ),
    pair(Token::TextMuted, Token::BgElevated, "shortcut capsule"),
    pair(
        Token::TextMuted,
        Token::BgHover,
        "previews in hovered rows, disabled controls",
    ),
    pair(Token::AccentDefault, Token::BgApp, "links and unread count"),
    pair(
        Token::AccentDefault,
        Token::BgSidebar,
        "selected folder count",
    ),
    pair(
        Token::AccentDefault,
        Token::BgSurface,
        "link buttons in cards",
    ),
    pair(
        Token::AccentDefault,
        Token::BgHover,
        "selected folder icon and count",
    ),
    pair(
        Token::AccentDefault,
        Token::AccentSubtle,
        "accent badge and avatar",
    ),
    pair(Token::TextOnAccent, Token::AccentDefault, "primary button"),
    pair(
        Token::TextOnAccent,
        Token::AccentHover,
        "hovered primary button",
    ),
    pair(
        Token::TextOnAccent,
        Token::BgOnAccentTint,
        "shortcut capsule in a primary button",
    ),
    pair(
        Token::StatusDanger,
        Token::BgApp,
        "error status on the window",
    ),
    pair(Token::StatusDanger, Token::BgSidebar, "sync error status"),
    pair(Token::StatusDanger, Token::BgSurface, "danger button"),
    pair(
        Token::StatusDanger,
        Token::StatusDangerSubtle,
        "error banner text",
    ),
    pair(
        Token::TextPrimary,
        Token::StatusDangerSubtle,
        "error banner title",
    ),
    pair(
        Token::TextSecondary,
        Token::StatusDangerSubtle,
        "error banner secondary action",
    ),
    pair(
        Token::StatusWarning,
        Token::BgSurface,
        "warning mark in a card",
    ),
    pair(
        Token::StatusWarning,
        Token::StatusWarningSubtle,
        "warning banner text",
    ),
    pair(
        Token::TextPrimary,
        Token::StatusWarningSubtle,
        "warning banner title",
    ),
];

/// Minimum contrast ratio required for every pair (WCAG AAA for normal text).
pub const MIN_CONTRAST: f64 = 7.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_used_text_and_background_pair_reaches_aaa() {
        let mut failures = Vec::new();
        for mode in ThemeMode::ALL {
            for pair in CONTRAST_PAIRS {
                let ratio = mode
                    .color(pair.foreground)
                    .contrast_ratio(mode.color(pair.background));
                if ratio < MIN_CONTRAST {
                    failures.push(format!(
                        "{} on {} ({}, {}): {ratio:.2}",
                        pair.foreground.name(),
                        pair.background.name(),
                        mode.id(),
                        pair.usage
                    ));
                }
            }
        }
        assert_eq!(failures, Vec::<String>::new());
    }

    #[test]
    fn contrast_ratio_matches_known_values() {
        let black = Color::from_rgb(0x00_00_00);
        let white = Color::from_rgb(0xFF_FF_FF);
        assert!((black.contrast_ratio(white) - 21.0).abs() < 1e-9);
        assert!((white.contrast_ratio(white) - 1.0).abs() < 1e-9);
        assert!((white.contrast_ratio(black) - black.contrast_ratio(white)).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1 reference.
        let gray = Color::from_rgb(0x76_76_76);
        assert!((gray.contrast_ratio(white) - 4.54).abs() < 0.01);
    }

    #[test]
    fn compositing_is_exact_at_the_bounds() {
        let top = Color::from_rgb(0x3D_DC_97);
        let base = Color::from_rgb(0x0B_0C_0E);
        assert_eq!(top.over(base, 0), base);
        assert_eq!(top.over(base, 100), top);
        assert_eq!(top.over(base, 250), top);
        assert_eq!(
            Color::from_rgb(0xFF_FF_FF).over(Color::from_rgb(0x00_00_00), 20),
            Color::from_rgb(0x33_33_33)
        );
    }

    #[test]
    fn shortcut_capsule_tint_follows_the_specified_opacity() {
        let dark = ThemeMode::Dark;
        assert_eq!(
            dark.color(Token::BgOnAccentTint),
            dark.color(Token::TextOnAccent)
                .over(dark.color(Token::AccentDefault), 16)
        );
        let light = ThemeMode::Light;
        assert_eq!(
            light.color(Token::BgOnAccentTint),
            light
                .color(Token::TextOnAccent)
                .over(light.color(Token::AccentDefault), 8)
        );
    }

    #[test]
    fn token_names_are_unique_and_every_token_is_exported() {
        let mut names: Vec<&str> = Token::BASE
            .iter()
            .chain(Token::DERIVED.iter())
            .map(|token| token.name())
            .collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total);

        let css = theme_css();
        for name in names {
            assert_eq!(css.matches(&format!("--kaap-{name}:")).count(), 3, "{name}");
        }
    }

    /// A Windows checkout may convert the files to CRLF line endings.
    fn unix_newlines(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    #[test]
    fn brand_token_files_match_the_typed_palette() {
        assert_eq!(
            unix_newlines(include_str!("../../../assets/brand/colors/kaap-tokens.css")),
            brand_tokens_css(),
            "run `cargo run -p kaap-ui --example export_tokens` to regenerate"
        );
        assert_eq!(
            unix_newlines(include_str!(
                "../../../assets/brand/colors/kaap-tokens.json"
            )),
            brand_tokens_json(),
            "run `cargo run -p kaap-ui --example export_tokens` to regenerate"
        );
    }

    #[test]
    fn banner_colors_are_the_mockup_values() {
        let expected = [
            (ThemeMode::Dark, Token::StatusDangerSubtle, "#2A1719"),
            (ThemeMode::Dark, Token::StatusDangerBorder, "#5A2A2D"),
            (ThemeMode::Dark, Token::StatusWarningSubtle, "#2E2614"),
            (ThemeMode::Dark, Token::StatusWarningBorder, "#5C4A1E"),
            (ThemeMode::Light, Token::StatusDangerSubtle, "#FDECEC"),
            (ThemeMode::Light, Token::StatusDangerBorder, "#F2B8BA"),
            (ThemeMode::Light, Token::StatusWarningSubtle, "#FDF3DC"),
            (ThemeMode::Light, Token::StatusWarningBorder, "#EBC97A"),
        ];
        for (mode, token, hex) in expected {
            assert_eq!(
                mode.color(token).hex(),
                hex,
                "{} {}",
                mode.id(),
                token.name()
            );
        }
    }

    #[test]
    fn hover_and_focus_gap_stand_out_from_their_surroundings() {
        for mode in ThemeMode::ALL {
            // A hovered or selected folder must show on the sidebar and on the window.
            assert_ne!(mode.color(Token::BgHover), mode.color(Token::BgSidebar));
            assert_ne!(mode.color(Token::BgHover), mode.color(Token::BgApp));
            // The focus ring contrasts with every background it can sit on, and the
            // gap separates it from accent-filled controls (3:1 for graphics).
            let ring = mode.color(Token::AccentDefault);
            for background in [
                Token::BgApp,
                Token::BgSidebar,
                Token::BgSurface,
                Token::BgElevated,
                Token::BgHover,
            ] {
                assert!(
                    ring.contrast_ratio(mode.color(background)) >= 3.0,
                    "{} ring on {}",
                    mode.id(),
                    background.name()
                );
            }
            let gap = mode.color(Token::FocusGap);
            for fill in [Token::AccentDefault, Token::AccentHover] {
                assert!(
                    gap.contrast_ratio(mode.color(fill)) >= 3.0,
                    "{} gap next to {}",
                    mode.id(),
                    fill.name()
                );
            }
        }
    }

    #[test]
    fn brand_palette_values_are_the_specified_ones() {
        let expected_dark = [
            "#121417", "#0B0C0E", "#181B1F", "#1F2328", "#2A2F36", "#2A2F36", "#3A414A", "#E6E8EC",
            "#C9CED6", "#B7BDC5", "#3DDC97", "#7BE8B7", "#0E3B2A", "#0B0C0E", "#F8A7AA", "#F2B84B",
        ];
        let expected_light = [
            "#F7F8FA", "#EEF0F3", "#FFFFFF", "#FFFFFF", "#E2E5EA", "#E2E5EA", "#AEB5BF", "#121417",
            "#3A414A", "#434953", "#0E5437", "#0A422C", "#DDF7EB", "#FFFFFF", "#872529", "#61440E",
        ];
        for (token, hex) in Token::BASE.iter().zip(expected_dark) {
            assert_eq!(ThemeMode::Dark.color(*token).hex(), hex, "{}", token.name());
        }
        for (token, hex) in Token::BASE.iter().zip(expected_light) {
            assert_eq!(
                ThemeMode::Light.color(*token).hex(),
                hex,
                "{}",
                token.name()
            );
        }
    }
}

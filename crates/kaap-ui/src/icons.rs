//! Phosphor icons (MIT) embedded as inline SVG.
//!
//! Blitz rasterizes inline `<svg>` through `usvg`, which does not resolve
//! `currentColor` against CSS. Each icon is therefore emitted with an explicit
//! color taken from the typed palette, once per theme mode, and the stylesheet
//! shows the copy that matches the active theme (see ADR 0014).

use dioxus::prelude::*;

use crate::theme::{ThemeMode, Token};

/// Icons embedded in the binary. Only icons used by the interface are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconName {
    /// Phosphor `archive`.
    Archive,
    /// Phosphor `arrows-clockwise`.
    ArrowsClockwise,
    /// Phosphor `at`.
    At,
    /// Phosphor `caret-left`.
    CaretLeft,
    /// Phosphor `caret-right`.
    CaretRight,
    /// Phosphor `check`.
    Check,
    /// Phosphor `check-circle-fill`.
    CheckCircleFill,
    /// Phosphor `clock-counter-clockwise`.
    ClockCounterClockwise,
    /// Phosphor `file-text`.
    FileText,
    /// Phosphor `globe`.
    Globe,
    /// Phosphor `google-logo`.
    GoogleLogo,
    /// Phosphor `image`.
    Image,
    /// Phosphor `key`.
    Key,
    /// Phosphor `lock-simple-fill`.
    LockSimpleFill,
    /// Phosphor `magnifying-glass`.
    MagnifyingGlass,
    /// Phosphor `note-pencil`.
    NotePencil,
    /// Phosphor `palette`.
    Palette,
    /// Phosphor `paper-plane-tilt`.
    PaperPlaneTilt,
    /// Phosphor `paperclip`.
    Paperclip,
    /// Phosphor `plus`.
    Plus,
    /// Phosphor `shield-check`.
    ShieldCheck,
    /// Phosphor `shield-check-fill`.
    ShieldCheckFill,
    /// Phosphor `sidebar-simple`.
    SidebarSimple,
    /// Phosphor `star`.
    Star,
    /// Phosphor `star-fill`.
    StarFill,
    /// Phosphor `trash`.
    Trash,
    /// Phosphor `tray`.
    Tray,
    /// Phosphor `warning-circle-fill`.
    WarningCircleFill,
    /// Phosphor `warning-fill`.
    WarningFill,
    /// Phosphor `wifi-slash`.
    WifiSlash,
}

impl IconName {
    /// Every embedded icon, in alphabetical order.
    pub const ALL: [Self; 30] = [
        Self::Archive,
        Self::ArrowsClockwise,
        Self::At,
        Self::CaretLeft,
        Self::CaretRight,
        Self::Check,
        Self::CheckCircleFill,
        Self::ClockCounterClockwise,
        Self::FileText,
        Self::Globe,
        Self::GoogleLogo,
        Self::Image,
        Self::Key,
        Self::LockSimpleFill,
        Self::MagnifyingGlass,
        Self::NotePencil,
        Self::Palette,
        Self::PaperPlaneTilt,
        Self::Paperclip,
        Self::Plus,
        Self::ShieldCheck,
        Self::ShieldCheckFill,
        Self::SidebarSimple,
        Self::Star,
        Self::StarFill,
        Self::Trash,
        Self::Tray,
        Self::WarningCircleFill,
        Self::WarningFill,
        Self::WifiSlash,
    ];

    /// Phosphor file name without extension.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Archive => "archive",
            Self::ArrowsClockwise => "arrows-clockwise",
            Self::At => "at",
            Self::CaretLeft => "caret-left",
            Self::CaretRight => "caret-right",
            Self::Check => "check",
            Self::CheckCircleFill => "check-circle-fill",
            Self::ClockCounterClockwise => "clock-counter-clockwise",
            Self::FileText => "file-text",
            Self::Globe => "globe",
            Self::GoogleLogo => "google-logo",
            Self::Image => "image",
            Self::Key => "key",
            Self::LockSimpleFill => "lock-simple-fill",
            Self::MagnifyingGlass => "magnifying-glass",
            Self::NotePencil => "note-pencil",
            Self::Palette => "palette",
            Self::PaperPlaneTilt => "paper-plane-tilt",
            Self::Paperclip => "paperclip",
            Self::Plus => "plus",
            Self::ShieldCheck => "shield-check",
            Self::ShieldCheckFill => "shield-check-fill",
            Self::SidebarSimple => "sidebar-simple",
            Self::Star => "star",
            Self::StarFill => "star-fill",
            Self::Trash => "trash",
            Self::Tray => "tray",
            Self::WarningCircleFill => "warning-circle-fill",
            Self::WarningFill => "warning-fill",
            Self::WifiSlash => "wifi-slash",
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::Archive => include_str!("../assets/icons/archive.svg"),
            Self::ArrowsClockwise => include_str!("../assets/icons/arrows-clockwise.svg"),
            Self::At => include_str!("../assets/icons/at.svg"),
            Self::CaretLeft => include_str!("../assets/icons/caret-left.svg"),
            Self::CaretRight => include_str!("../assets/icons/caret-right.svg"),
            Self::Check => include_str!("../assets/icons/check.svg"),
            Self::CheckCircleFill => include_str!("../assets/icons/check-circle-fill.svg"),
            Self::ClockCounterClockwise => {
                include_str!("../assets/icons/clock-counter-clockwise.svg")
            }
            Self::FileText => include_str!("../assets/icons/file-text.svg"),
            Self::Globe => include_str!("../assets/icons/globe.svg"),
            Self::GoogleLogo => include_str!("../assets/icons/google-logo.svg"),
            Self::Image => include_str!("../assets/icons/image.svg"),
            Self::Key => include_str!("../assets/icons/key.svg"),
            Self::LockSimpleFill => include_str!("../assets/icons/lock-simple-fill.svg"),
            Self::MagnifyingGlass => include_str!("../assets/icons/magnifying-glass.svg"),
            Self::NotePencil => include_str!("../assets/icons/note-pencil.svg"),
            Self::Palette => include_str!("../assets/icons/palette.svg"),
            Self::PaperPlaneTilt => include_str!("../assets/icons/paper-plane-tilt.svg"),
            Self::Paperclip => include_str!("../assets/icons/paperclip.svg"),
            Self::Plus => include_str!("../assets/icons/plus.svg"),
            Self::ShieldCheck => include_str!("../assets/icons/shield-check.svg"),
            Self::ShieldCheckFill => include_str!("../assets/icons/shield-check-fill.svg"),
            Self::SidebarSimple => include_str!("../assets/icons/sidebar-simple.svg"),
            Self::Star => include_str!("../assets/icons/star.svg"),
            Self::StarFill => include_str!("../assets/icons/star-fill.svg"),
            Self::Trash => include_str!("../assets/icons/trash.svg"),
            Self::Tray => include_str!("../assets/icons/tray.svg"),
            Self::WarningCircleFill => include_str!("../assets/icons/warning-circle-fill.svg"),
            Self::WarningFill => include_str!("../assets/icons/warning-fill.svg"),
            Self::WifiSlash => include_str!("../assets/icons/wifi-slash.svg"),
        }
    }

    /// Returns the SVG markup sized to `size` pixels and painted with `color`.
    #[must_use]
    pub fn svg(self, size: u32, color: &str) -> String {
        self.source()
            .replacen(
                "<svg ",
                &format!("<svg width=\"{size}\" height=\"{size}\" "),
                1,
            )
            .replace("currentColor", color)
    }
}

const BRAND_MARK_DARK: &str = include_str!("../../../assets/brand/icon/kaap-icon-dark-32.svg");
const BRAND_MARK_LIGHT: &str = include_str!("../../../assets/brand/icon/kaap-icon-light-32.svg");

fn sized_mark(source: &str, size: u32) -> String {
    source.replacen(
        "width=\"32\" height=\"32\"",
        &format!("width=\"{size}\" height=\"{size}\""),
        1,
    )
}

/// KAAP mark from the brand kit, in the variant matching the active theme.
#[component]
pub fn BrandMark(
    /// Width and height in pixels.
    #[props(default = 28)]
    size: u32,
) -> Element {
    let dark = sized_mark(BRAND_MARK_DARK, size);
    let light = sized_mark(BRAND_MARK_LIGHT, size);
    rsx! {
        span {
            class: "k-icon",
            style: "width: {size}px; height: {size}px;",
            role: "img",
            aria_label: "KAAP",
            span { class: "k-icon__mode k-icon__mode--dark", dangerous_inner_html: "{dark}" }
            span { class: "k-icon__mode k-icon__mode--light", dangerous_inner_html: "{light}" }
        }
    }
}

/// Inline icon painted with a color token. Decorative unless `label` is set.
#[component]
pub fn Icon(
    /// Icon to draw.
    name: IconName,
    /// Color token used for the glyph.
    #[props(default = Token::TextSecondary)]
    color: Token,
    /// Width and height in pixels.
    #[props(default = 20)]
    size: u32,
    /// Accessible name. When absent the icon is hidden from assistive technology.
    #[props(default)]
    label: Option<String>,
) -> Element {
    let dark = name.svg(size, &ThemeMode::Dark.color(color).hex());
    let light = name.svg(size, &ThemeMode::Light.color(color).hex());
    let hidden = if label.is_some() { "false" } else { "true" };
    rsx! {
        span {
            class: "k-icon",
            style: "width: {size}px; height: {size}px;",
            role: "img",
            aria_hidden: "{hidden}",
            aria_label: label,
            span { class: "k-icon__mode k-icon__mode--dark", dangerous_inner_html: "{dark}" }
            span { class: "k-icon__mode k-icon__mode--light", dangerous_inner_html: "{light}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_single_colorable_svg() {
        for icon in IconName::ALL {
            let source = icon.source();
            assert!(source.starts_with("<svg "), "{}", icon.id());
            assert!(source.contains("currentColor"), "{}", icon.id());
            assert!(!source.contains("<script"), "{}", icon.id());

            let painted = icon.svg(20, "#123456");
            assert!(
                painted.contains("width=\"20\" height=\"20\""),
                "{}",
                icon.id()
            );
            assert!(painted.contains("#123456"), "{}", icon.id());
            assert!(!painted.contains("currentColor"), "{}", icon.id());
        }
    }

    #[test]
    fn icon_ids_are_unique() {
        let mut ids: Vec<&str> = IconName::ALL.iter().map(|icon| icon.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), IconName::ALL.len());
    }
}

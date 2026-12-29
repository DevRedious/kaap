//! Component gallery shared by the windowed and the headless examples.
//!
//! Every label is neutral placeholder text. Nothing here reads a profile, a
//! keyring, or the network.

use dioxus::prelude::*;
use kaap_ui::ThemeRoot;
use kaap_ui::components::{
    AccountRow, AccountStatus, AppearanceTile, Avatar, AvatarTone, Badge, BadgeTone, Banner,
    BannerTone, Button, ButtonVariant, Callout, CalloutTone, Checkbox, FilterChip, FolderItem,
    ForcedState, IconButton, Kbd, LinkButton, LinkTone, MessageRow, OnboardingCard, ProgressBar,
    SearchField, SelectTile, SettingRow, Stepper, Switch, TextField,
};
use kaap_ui::icons::{Icon, IconName};
use kaap_ui::theme::{ThemeChoice, Token};

const GALLERY_CSS: &str = r"
.g-page { display: flex; flex-direction: column; gap: 28px; padding: 32px 40px 48px; }
.g-header { display: flex; align-items: baseline; gap: 16px; }
.g-title { margin: 0; font-family: var(--kaap-font-sans-semibold); font-size: 24px; font-weight: 600; line-height: 30px; }
.g-subtitle { color: var(--kaap-text-secondary); }
.g-grid { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 24px; }
.g-section { display: flex; flex-direction: column; gap: 16px; padding: 20px; border: 1px solid var(--kaap-border-default); border-radius: 14px; min-width: 0; }
.g-section--wide { grid-column: span 2; }
.g-section--sidebar { background: var(--kaap-bg-sidebar); }
.g-heading { margin: 0; color: var(--kaap-text-muted); font-family: var(--kaap-font-mono-medium); font-size: 12px; font-weight: 500; }
.g-row { display: flex; flex-wrap: wrap; align-items: center; gap: 14px; }
.g-col { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.g-cell { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
.g-caption { color: var(--kaap-text-muted); font-family: var(--kaap-font-mono); font-size: 11px; }
.g-narrow { width: 216px; }
.g-list { width: 420px; display: flex; flex-direction: column; gap: 4px; }
.g-two { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; }
.g-three { display: flex; gap: 12px; }
.g-center { display: flex; justify-content: center; }
";

/// The five states shown for each interactive component.
const STATES: [(&str, ForcedState, bool); 5] = [
    ("normal", ForcedState::None, false),
    ("hover", ForcedState::Hover, false),
    ("pressed", ForcedState::Pressed, false),
    ("focus", ForcedState::Focus, false),
    ("disabled", ForcedState::None, true),
];

#[component]
fn Section(
    title: String,
    #[props(default)] wide: bool,
    #[props(default)] sidebar: bool,
    children: Element,
) -> Element {
    let class = match (wide, sidebar) {
        (true, _) => "g-section g-section--wide",
        (false, true) => "g-section g-section--sidebar",
        (false, false) => "g-section",
    };
    rsx! {
        section { class: "{class}",
            h2 { class: "g-heading", "{title}" }
            {children}
        }
    }
}

#[component]
fn Cell(caption: String, children: Element) -> Element {
    rsx! {
        div { class: "g-cell",
            {children}
            span { class: "g-caption", "{caption}" }
        }
    }
}

#[component]
fn Buttons() -> Element {
    rsx! {
        Section { title: "Button", wide: true,
            for (name, variant) in [
                ("Primary", ButtonVariant::Primary),
                ("Secondary", ButtonVariant::Secondary),
                ("Danger", ButtonVariant::Danger),
            ] {
                div { class: "g-row", key: "{name}",
                    for (caption, forced, disabled) in STATES {
                        Cell { caption: caption, key: "{caption}",
                            Button { label: name, variant: variant, forced: forced, disabled: disabled }
                        }
                    }
                    Cell { caption: "icon",
                        Button { label: name, variant: variant, icon: IconName::Plus }
                    }
                    Cell { caption: "shortcut",
                        Button { label: name, variant: variant, shortcut: "K" }
                    }
                }
            }
        }
    }
}

#[component]
fn SmallControls() -> Element {
    rsx! {
        Section { title: "Icon button",
            div { class: "g-row",
                for (caption, forced, disabled) in STATES {
                    Cell { caption: caption, key: "{caption}",
                        IconButton { icon: IconName::Archive, label: "Action", forced: forced, disabled: disabled }
                    }
                }
                Cell { caption: "selected",
                    IconButton { icon: IconName::Archive, label: "Action", selected: true }
                }
            }
            h2 { class: "g-heading", "Link button" }
            div { class: "g-row",
                Cell { caption: "accent", LinkButton { label: "Action" } }
                Cell { caption: "hover", LinkButton { label: "Action", forced: ForcedState::Hover } }
                Cell { caption: "focus", LinkButton { label: "Action", forced: ForcedState::Focus } }
                Cell { caption: "danger", LinkButton { label: "Action", tone: LinkTone::Danger } }
                Cell { caption: "quiet", LinkButton { label: "Action", tone: LinkTone::Quiet } }
            }
        }
        Section { title: "Keyboard key, avatar, badge",
            div { class: "g-row",
                Cell { caption: "key", Kbd { label: "/" } }
                Cell { caption: "key", Kbd { label: "R" } }
                Cell { caption: "key", Kbd { label: "Ctrl" } }
                Cell { caption: "avatar", Avatar { initials: "AB", name: "Name" } }
                Cell { caption: "neutral",
                    Avatar { initials: "AB", name: "Name", tone: AvatarTone::Neutral }
                }
                Cell { caption: "small",
                    Avatar { initials: "AB", name: "Name", tone: AvatarTone::Neutral, small: true }
                }
            }
            div { class: "g-row",
                Cell { caption: "neutral", Badge { label: "Label" } }
                Cell { caption: "accent", Badge { label: "Label", tone: BadgeTone::Accent } }
                Cell { caption: "danger", Badge { label: "Label", tone: BadgeTone::Danger } }
                Cell { caption: "large with icon",
                    Badge {
                        label: "Label",
                        tone: BadgeTone::Accent,
                        icon: IconName::LockSimpleFill,
                        large: true,
                    }
                }
            }
        }
    }
}

#[component]
fn Fields() -> Element {
    rsx! {
        Section { title: "Text field",
            div { class: "g-two",
                for (caption, forced, disabled) in STATES {
                    TextField {
                        key: "{caption}",
                        label: "Label ({caption})",
                        value: "Value",
                        forced: forced,
                        disabled: disabled,
                    }
                }
                TextField { label: "Label (placeholder)", value: "", placeholder: "Placeholder" }
                TextField { label: "Label (icon)", value: "Value", icon: IconName::At }
                TextField { label: "Label (secret)", value: "Value", secret: true }
                TextField { label: "Label (hint)", value: "Value", hint: "Help text." }
                TextField { label: "Label (error)", value: "Value", error: "Error text." }
            }
        }
        Section { title: "Search, filter, switch, checkbox",
            div { class: "g-two",
                SearchField { label: "Search", value: "", placeholder: "Placeholder", shortcut: "/" }
                SearchField { label: "Search", value: "Query", forced: ForcedState::Focus }
                SearchField { label: "Search", value: "", placeholder: "Hover", forced: ForcedState::Hover }
                SearchField { label: "Search", value: "", placeholder: "Disabled", disabled: true }
            }
            div { class: "g-row",
                Cell { caption: "selected", FilterChip { label: "Filter", selected: true } }
                for (caption, forced, disabled) in STATES {
                    Cell { caption: caption, key: "{caption}",
                        FilterChip { label: "Filter", forced: forced, disabled: disabled }
                    }
                }
            }
            div { class: "g-row",
                Cell { caption: "off", Switch { label: "Setting", checked: false } }
                Cell { caption: "on", Switch { label: "Setting", checked: true } }
                Cell { caption: "hover", Switch { label: "Setting", checked: false, forced: ForcedState::Hover } }
                Cell { caption: "focus", Switch { label: "Setting", checked: true, forced: ForcedState::Focus } }
                Cell { caption: "disabled", Switch { label: "Setting", checked: false, disabled: true } }
            }
            div { class: "g-row",
                Cell { caption: "off", Checkbox { label: "Label", checked: false } }
                Cell { caption: "on", Checkbox { label: "Label", checked: true } }
                Cell { caption: "hover", Checkbox { label: "Label", checked: false, forced: ForcedState::Hover } }
                Cell { caption: "focus", Checkbox { label: "Label", checked: true, forced: ForcedState::Focus } }
                Cell { caption: "disabled", Checkbox { label: "Label", checked: false, disabled: true } }
            }
        }
    }
}

#[component]
fn Lists() -> Element {
    rsx! {
        Section { title: "Folder", sidebar: true,
            div { class: "g-row",
                div { class: "g-col g-narrow",
                    FolderItem { icon: IconName::Tray, label: "Selected", count: 3, selected: true }
                    FolderItem { icon: IconName::Star, label: "Normal" }
                    FolderItem { icon: IconName::PaperPlaneTilt, label: "Hover", forced: ForcedState::Hover }
                    FolderItem { icon: IconName::NotePencil, label: "Pressed", count: 1, forced: ForcedState::Pressed }
                    FolderItem { icon: IconName::Archive, label: "Focus", forced: ForcedState::Focus }
                    FolderItem { icon: IconName::Trash, label: "Disabled", disabled: true }
                }
                div { class: "g-col",
                    FolderItem { icon: IconName::Tray, label: "Selected", count: 3, selected: true, collapsed: true }
                    FolderItem { icon: IconName::Star, label: "Normal", collapsed: true }
                    FolderItem { icon: IconName::PaperPlaneTilt, label: "Hover", collapsed: true, forced: ForcedState::Hover }
                    FolderItem { icon: IconName::Archive, label: "Focus", collapsed: true, forced: ForcedState::Focus }
                }
            }
        }
        Section { title: "Message row",
            div { class: "g-list",
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line of a selected unread message",
                    preview: "Preview text of the message body, long enough to be shortened at the end of the line.",
                    time: "00:00",
                    unread: true,
                    flagged: true,
                    has_attachment: true,
                    selected: true,
                }
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line of an unread message",
                    preview: "Preview text of the message body.",
                    time: "00:00",
                    unread: true,
                }
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line of a read message",
                    preview: "Preview text of the message body.",
                    time: "Label",
                    has_attachment: true,
                }
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line (hover)",
                    preview: "Preview text of the message body.",
                    time: "Label",
                    forced: ForcedState::Hover,
                }
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line (pressed)",
                    preview: "Preview text of the message body.",
                    time: "Label",
                    forced: ForcedState::Pressed,
                }
                MessageRow {
                    sender: "Sender name",
                    subject: "Subject line (focus)",
                    preview: "Preview text of the message body.",
                    time: "Label",
                    forced: ForcedState::Focus,
                }
            }
        }
    }
}

#[component]
fn Feedback() -> Element {
    rsx! {
        Section { title: "Banner",
            Banner {
                title: "Error title",
                text: "Error text explaining what happened and what happens next.",
                tone: BannerTone::Danger,
                icon: IconName::WifiSlash,
                LinkButton { label: "Main action", tone: LinkTone::Danger }
                LinkButton { label: "Other action", tone: LinkTone::Quiet }
            }
            Banner {
                title: "Warning title",
                text: "Warning text explaining what needs attention.",
                tone: BannerTone::Warning,
                icon: IconName::WarningFill,
            }
            Banner { title: "Neutral title", text: "Neutral text.", icon: IconName::ShieldCheck }
        }
        Section { title: "Callout, stepper, progress bar",
            Callout { text: "Neutral note with an action at the end.", icon: IconName::Image,
                LinkButton { label: "Action" }
            }
            Callout {
                text: "Neutral note with an accent icon.",
                icon: IconName::ShieldCheckFill,
                icon_color: Token::AccentDefault,
            }
            Callout {
                text: "Warning note that may run over two lines when the text is long enough to wrap.",
                icon: IconName::WarningFill,
                tone: CalloutTone::Warning,
            }
            div { class: "g-row",
                Stepper { total: 6, current: 1, label: "Step 1 of 6" }
                Stepper { total: 6, current: 4, label: "Step 4 of 6" }
                Stepper { total: 6, current: 6, label: "Step 6 of 6" }
            }
            ProgressBar { label: "Label", done: 128, total: 200 }
            ProgressBar { label: "Label", done: 0, total: 200 }
        }
    }
}

#[component]
fn Rows() -> Element {
    rsx! {
        Section { title: "Account row, setting row", wide: true,
            AccountRow {
                initials: "AB",
                name: "Account name",
                address: "address@example.org",
                meta: "PROTOCOL \u{b7} server.example.org",
                status: AccountStatus::Synced("Status text".to_string()),
                Button { label: "Action", variant: ButtonVariant::Danger }
            }
            AccountRow {
                initials: "AB",
                name: "Account name",
                address: "address@example.org",
                meta: "PROTOCOL \u{b7} server.example.org",
                status: AccountStatus::Failed("Error text".to_string()),
                Button { label: "Action", variant: ButtonVariant::Danger }
            }
            AccountRow {
                initials: "AB",
                name: "Account name",
                address: "address@example.org",
                meta: "PROTOCOL \u{b7} server.example.org",
                status: AccountStatus::Idle("Status text".to_string()),
                Button { label: "Action", variant: ButtonVariant::Danger, disabled: true }
            }
            div { class: "g-col",
                SettingRow { icon: IconName::Key, title: "Setting title", text: "Setting description.",
                    Button { label: "Action", variant: ButtonVariant::Secondary }
                }
                SettingRow { icon: IconName::Palette, title: "Setting title", text: "Setting description.",
                    Switch { label: "Setting title", checked: true }
                }
                SettingRow {
                    icon: IconName::ClockCounterClockwise,
                    title: "Setting title",
                    text: "Setting description.",
                    Switch { label: "Setting title", checked: false }
                }
            }
        }
    }
}

#[component]
fn Onboarding() -> Element {
    rsx! {
        Section { title: "Onboarding card and tiles", wide: true,
            div { class: "g-center",
                OnboardingCard {
                    title: "Card title",
                    text: "Card text explaining the step in one or two sentences.",
                    icon: IconName::Globe,
                    div { class: "g-two",
                        SelectTile { title: "Choice", text: "Selected", selected: true }
                        SelectTile { title: "Choice", text: "Normal" }
                        SelectTile { title: "Choice", text: "Hover", forced: ForcedState::Hover }
                        SelectTile { title: "Choice", text: "Focus", forced: ForcedState::Focus }
                    }
                    div { class: "g-col",
                        SelectTile { title: "Choice", text: "With an icon and a tag", icon: IconName::At,
                            Badge { label: "Tag" }
                            Icon { name: IconName::CaretRight, color: Token::TextMuted, size: 16 }
                        }
                        SelectTile {
                            title: "Choice",
                            text: "Disabled, with the reason in its tag",
                            icon: IconName::GoogleLogo,
                            disabled: true,
                            Badge { label: "Reason" }
                        }
                    }
                    div { class: "g-three",
                        AppearanceTile { choice: ThemeChoice::Dark, label: "Dark" }
                        AppearanceTile { choice: ThemeChoice::Light, label: "Light", selected: true }
                        AppearanceTile { choice: ThemeChoice::System, label: "System", forced: ForcedState::Focus }
                    }
                    Checkbox { label: "Label", checked: false }
                    div { class: "k-card__footer",
                        span { class: "k-card__note",
                            Icon { name: IconName::LockSimpleFill, color: Token::AccentDefault, size: 16 }
                            "Footer note"
                        }
                        div { class: "k-card__buttons",
                            Button { label: "Back", variant: ButtonVariant::Secondary }
                            Button { label: "Continue" }
                        }
                    }
                }
            }
            div { class: "g-center",
                Stepper { total: 6, current: 2, label: "Step 2 of 6" }
            }
        }
    }
}

/// Component gallery rendered with `theme`.
#[component]
pub fn Gallery(theme: ThemeChoice) -> Element {
    rsx! {
        ThemeRoot { theme: theme,
            style { {GALLERY_CSS} }
            div { class: "g-page",
                div { class: "g-header",
                    h1 { class: "g-title", "Component gallery" }
                    span { class: "g-subtitle", "Theme: {theme.id()}" }
                }
                div { class: "g-grid",
                    Buttons {}
                    SmallControls {}
                    Fields {}
                    Lists {}
                    Feedback {}
                    Rows {}
                    Onboarding {}
                }
            }
        }
    }
}

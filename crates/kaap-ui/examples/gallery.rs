//! Component gallery in a window.
//!
//! Usage: `cargo run -p kaap-ui --example gallery -- [dark|light|system]`.
//! It opens no profile and reads no keyring.

#[path = "gallery_view/mod.rs"]
mod gallery_view;

use dioxus::prelude::*;
use dioxus_native::{Config, WindowAttributes};
use kaap_ui::theme::ThemeChoice;

use crate::gallery_view::Gallery;

fn parse_theme(arg: Option<&str>) -> ThemeChoice {
    match arg {
        Some("light") => ThemeChoice::Light,
        Some("system") => ThemeChoice::System,
        _ => ThemeChoice::Dark,
    }
}

#[component]
fn App(theme: ThemeChoice) -> Element {
    rsx! {
        Gallery { theme: theme }
    }
}

fn main() {
    let arg = std::env::args().nth(1);
    let theme = parse_theme(arg.as_deref());
    let window = WindowAttributes::default().with_title("KAAP component gallery");
    let config = Config::new().with_window_attributes(window);
    dioxus_native::launch_cfg_with_props(App, AppProps { theme }, vec![], vec![Box::new(config)]);
}

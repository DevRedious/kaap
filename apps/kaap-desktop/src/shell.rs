//! Window launch.
//!
//! `dioxus_native::launch_cfg` installs a network provider that downloads
//! whatever the document references and a navigation provider that opens any
//! clicked link at once. A mail client can accept neither, and that function
//! offers no way to replace them. This module assembles the same window with
//! the gates of [`crate::net`] instead (see ADR 0015).

use std::sync::Arc;

use anyhow::Context as _;
use blitz_shell::{
    BlitzShellEvent, BlitzShellNetCallback, WindowConfig, create_default_event_loop,
};
use dioxus::prelude::VirtualDom;
use dioxus_native::{
    DioxusDocument, DioxusNativeApplication, DioxusNativeWindowRenderer, DocumentConfig,
    LogicalSize, WindowAttributes,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::app::{App, AppContext};
use crate::net::{GatedNetProvider, GuardedFetcher, LinkInterceptor};

/// Opens the KAAP window and runs it until it is closed.
///
/// Must be called from the main thread.
///
/// # Errors
/// Returns an error if the fetcher of remote images cannot be initialized or
/// if the event loop stops abnormally.
pub fn launch(context: AppContext, links: UnboundedSender<String>) -> anyhow::Result<()> {
    let event_loop = create_default_event_loop::<BlitzShellEvent>();

    let callback = BlitzShellNetCallback::shared(event_loop.create_proxy());
    let remote = GuardedFetcher::new(context.runtime.clone(), Arc::clone(&callback))
        .context("the fetcher of remote images could not be initialized")?;
    let net = GatedNetProvider::new(Arc::clone(&context.gate), callback, Arc::new(remote));

    let mut vdom = VirtualDom::new(App);
    vdom.insert_any_root_context(Box::new(context));

    let document = DioxusDocument::new(
        vdom,
        DocumentConfig {
            net_provider: Some(Arc::new(net)),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            navigation_provider: Some(Arc::new(LinkInterceptor::new(links))),
            ..DocumentConfig::default()
        },
    );

    let attributes = WindowAttributes::default()
        .with_title("KAAP")
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(1024.0, 640.0));
    let renderer = DioxusNativeWindowRenderer::new();
    let window = WindowConfig::with_attributes(Box::new(document), renderer, attributes);

    let mut application = DioxusNativeApplication::new(event_loop.create_proxy(), window);
    event_loop
        .run_app(&mut application)
        .context("the window event loop stopped with an error")
}

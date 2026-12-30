//! Measures the inbox with thousands of messages in a temporary profile.
//!
//! Usage: `cargo run --release -p kaap-desktop --example inbox_bench -- [count]`
//!
//! The profile lives in a temporary folder, secrets stay in memory and the
//! provider is scripted: no real profile, keyring or socket is involved. The
//! window is not opened either; the screen is laid out and painted headless,
//! on the CPU renderer, which is slower than the GPU renderer of the window.

#[path = "../tests/support/mod.rs"]
mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::Document as _;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use chrono::{DateTime, FixedOffset};
use dioxus::prelude::*;
use dioxus_native::{DioxusDocument, DocumentConfig};
use kaap_core::{MailStore, MessageFilter};
use kaap_desktop::backend::{Backend, Job, JobResult, ListRequest};
use kaap_desktop::net::RemoteGate;
use kaap_desktop::state::AppState;
use kaap_domain::{AccountId, FolderId};
use kaap_provider::{ImapEndpoint, ImapTlsMode, ProviderAdapter};
use kaap_render::LocalOnlyNetProvider;
use kaap_store::open_or_init_profile_store_at;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{AppScreen, AppView, InboxAction};
use kaap_ui::theme::ThemeChoice;
use keyboard_types::{Code, Key, Location, Modifiers};

use crate::support::{
    MemorySecrets, NEWEST_MILLIS, RecordingOpener, ScriptedProvider, TempProfile,
    generated_summary, html_mail, test_account,
};

const RUNS: usize = 30;

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let median = samples.get(samples.len() / 2).copied().unwrap_or_default();
    let worst = samples.last().copied().unwrap_or_default();
    println!(
        "{label:<60} median {:>8.2} ms   worst {:>8.2} ms",
        millis(median),
        millis(worst)
    );
}

async fn bench_list(backend: &Backend, label: &str, request: ListRequest) {
    let mut samples = Vec::with_capacity(RUNS);
    let mut shape = (0, 0);
    for _ in 0..RUNS {
        let started = Instant::now();
        let result = backend.run(Job::LoadList(request.clone())).await;
        samples.push(started.elapsed());
        if let JobResult::List {
            outcome: Ok(page), ..
        } = result
        {
            shape = (page.rows.len(), page.total);
        }
    }
    report(
        &format!("{label} ({} rows of {})", shape.0, shape.1),
        samples,
    );
}

#[derive(Clone)]
struct Pages(Arc<Vec<AppView>>);

impl PartialEq for Pages {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Shows one prepared page and moves to the next one on "j".
#[component]
fn Bench(pages: Pages) -> Element {
    let mut index = use_signal(|| 0_usize);
    let view = pages.0[index() % pages.0.len()].clone();
    rsx! {
        ThemeRoot { theme: ThemeChoice::Dark,
            AppScreen {
                view,
                onaction: move |action: InboxAction| {
                    if action == InboxAction::SelectNext {
                        index += 1;
                    }
                },
            }
        }
    }
}

fn build_document(pages: Pages) -> DioxusDocument {
    let config = DocumentConfig {
        viewport: Some(Viewport::new(1440, 900, 1.0, ColorScheme::Dark)),
        net_provider: Some(Arc::new(LocalOnlyNetProvider::default())),
        html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
        ..DocumentConfig::default()
    };
    let vdom = VirtualDom::new_with_props(Bench, BenchProps { pages });
    let mut doc = DioxusDocument::new(vdom, config);
    doc.initial_build();
    doc.inner.resolve(0.0);
    doc
}

fn next_key() -> UiEvent {
    UiEvent::KeyDown(BlitzKeyEvent {
        key: Key::Character("j".to_string()),
        code: Code::KeyJ,
        modifiers: Modifiers::empty(),
        location: Location::Standard,
        is_auto_repeating: false,
        is_composing: false,
        state: KeyState::Pressed,
        text: Some("j".into()),
    })
}

fn bench_screen(pages: Vec<AppView>) {
    let pages = Pages(Arc::new(pages));

    let mut builds = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        let doc = build_document(pages.clone());
        builds.push(started.elapsed());
        drop(doc);
    }
    report("screen: first build and layout (50 rows)", builds);

    let mut doc = build_document(pages);
    let mut turns = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        doc.handle_ui_event(next_key());
        while doc.poll(None) {}
        doc.inner.resolve(0.0);
        turns.push(started.elapsed());
    }
    report(
        "screen: page change, update and layout (50 new rows)",
        turns,
    );

    let mut paints = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        let pixels = anyrender::render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| blitz_paint::paint_scene(scene, &doc.inner, 1.0, 1440, 900),
            1440,
            900,
        );
        paints.push(started.elapsed());
        drop(pixels);
    }
    report("screen: paint 1440x900 on the CPU renderer", paints);
}

async fn drain(backend: &Backend, gate: &Arc<RemoteGate>, state: &mut AppState, jobs: Vec<Job>) {
    let mut queue = jobs;
    while let Some(job) = queue.pop() {
        let result = backend.run(job).await;
        queue.extend(state.finish(gate, result));
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "a linear script: one measurement after the other"
)]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count: u32 = std::env::args()
        .nth(1)
        .map(|arg| arg.parse())
        .transpose()?
        .unwrap_or(5000);
    println!("inbox benchmark: {count} generated messages, {RUNS} runs per line");

    let profile = TempProfile::new("bench")?;
    let secrets = MemorySecrets::default();
    let store = Arc::new(open_or_init_profile_store_at(&profile.db_path(), &secrets).await?);
    let account = AccountId::new();
    let inbox = FolderId::new();
    store.upsert_account(&test_account(account)?).await?;
    store
        .upsert_imap_endpoint(&ImapEndpoint {
            account_id: account,
            host: "imap.example.org".to_string(),
            port: 993,
            tls_mode: ImapTlsMode::ImplicitTls,
        })
        .await?;

    let provider = Arc::new(ScriptedProvider::new(account, inbox));
    let mut first_id = None;
    for index in 0..count {
        let summary = generated_summary(account, inbox, index)?;
        first_id.get_or_insert(summary.id);
        let raw = html_mail(&summary.subject);
        provider.deliver(summary, &raw);
    }
    let backend = Backend::new(
        store,
        Arc::clone(&provider) as Arc<dyn ProviderAdapter>,
        Arc::new(RecordingOpener::default()),
    );

    // Start: find the account, synchronize everything, list the first page.
    let gate = Arc::new(RemoteGate::default());
    let mut state = AppState::starting();
    let started = Instant::now();
    drain(&backend, &gate, &mut state, vec![Job::Start]).await;
    println!(
        "{:<60} {:>15.2} ms",
        format!("start: store and index {count} messages, list page 1"),
        millis(started.elapsed())
    );

    let request = |filter, query: &str, offset| ListRequest {
        generation: 0,
        account,
        folder: Some(inbox),
        filter,
        query: query.to_string(),
        offset,
    };
    let last = count.saturating_sub(1) / 50 * 50;
    let all = MessageFilter::All;
    bench_list(&backend, "list: first page", request(all, "", 0)).await;
    bench_list(
        &backend,
        "list: middle page",
        request(all, "", last / 100 * 50),
    )
    .await;
    bench_list(&backend, "list: last page", request(all, "", last)).await;
    bench_list(
        &backend,
        "list: unread filter",
        request(MessageFilter::Unread, "", 0),
    )
    .await;
    bench_list(
        &backend,
        "list: attachments filter",
        request(MessageFilter::WithAttachments, "", 0),
    )
    .await;
    bench_list(
        &backend,
        "search: one word, many hits",
        request(all, "invoice", 0),
    )
    .await;
    bench_list(
        &backend,
        "search: two prefixes",
        request(all, "cam plan", 0),
    )
    .await;
    bench_list(&backend, "search: no hit", request(all, "zzzz", 0)).await;

    if let Some(id) = first_id {
        let job = || Job::LoadMessage {
            generation: 0,
            account,
            id,
        };
        let started = Instant::now();
        let first = backend.run(job()).await;
        if !matches!(first, JobResult::Message { outcome: Ok(_), .. }) {
            return Err(format!("the message did not open: {first:?}").into());
        }
        println!(
            "{:<60} {:>15.2} ms",
            "message: first opening (scripted fetch, store, prepare)",
            millis(started.elapsed())
        );
        let mut samples = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let started = Instant::now();
            let _ = backend.run(job()).await;
            samples.push(started.elapsed());
        }
        report("message: opening from the device", samples);
    }

    let offset = FixedOffset::east_opt(3600).ok_or("offset")?;
    let now = DateTime::from_timestamp_millis(NEWEST_MILLIS + 3_600_000)
        .ok_or("date")?
        .with_timezone(&offset);
    let mut samples = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        let view = state.view(now);
        samples.push(started.elapsed());
        drop(view);
    }
    report("state: build the view model (50 rows)", samples);

    // Two different pages, to measure a real page change on screen.
    let first_page = state.view(now);
    let jobs = state.begin(InboxAction::NextPage);
    drain(&backend, &gate, &mut state, jobs).await;
    let second_page = state.view(now);
    tokio::task::spawn_blocking(move || bench_screen(vec![first_page, second_page])).await?;
    Ok(())
}

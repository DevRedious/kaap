//! Root component: holds the window state and moves work off the interface thread.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use chrono::Local;
use dioxus::prelude::*;
use kaap_ui::ThemeRoot;
use kaap_ui::inbox::{AppScreen, InboxAction, Notice};
use kaap_ui::theme::ThemeChoice;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::backend::{Backend, Job};
use crate::net::RemoteGate;
use crate::state::AppState;

/// Future that opens the local profile and assembles the backend.
pub type Opening = Pin<Box<dyn Future<Output = Result<Backend, Notice>> + Send>>;

/// Everything the root component needs from the process that launched it.
#[derive(Clone)]
pub struct AppContext {
    /// Runtime on which every job runs.
    pub runtime: Handle,
    /// Gate of the remote resources of the open mail.
    pub gate: Arc<RemoteGate>,
    /// Opens the profile; taken once when the window starts.
    pub opening: Arc<Mutex<Option<Opening>>>,
    /// Addresses of the links clicked in a mail; taken once.
    pub links: Arc<Mutex<Option<UnboundedReceiver<String>>>>,
}

fn take<T>(slot: &Mutex<Option<T>>) -> Option<T> {
    slot.lock().ok().and_then(|mut guard| guard.take())
}

/// Root component of the desktop application.
#[component]
pub fn App() -> Element {
    let context = use_context::<AppContext>();
    let mut state = use_signal(AppState::starting);
    let mut backend = use_signal(|| None::<Backend>);

    let runtime = context.runtime.clone();
    let gate = Arc::clone(&context.gate);
    let run = use_callback(move |jobs: Vec<Job>| {
        for job in jobs {
            let runtime = runtime.clone();
            let gate = Arc::clone(&gate);
            spawn(async move {
                let mut queue = vec![job];
                while let Some(job) = queue.pop() {
                    let Some(services) = backend.peek().clone() else {
                        break;
                    };
                    // The job runs on the async runtime; this task only waits for it.
                    let handle = runtime.spawn(async move { services.run(job).await });
                    match handle.await {
                        Ok(result) => queue.extend(state.write().finish(&gate, result)),
                        Err(err) => {
                            tracing::error!(%err, "a background job stopped unexpectedly");
                            break;
                        }
                    }
                }
            });
        }
    });

    use_hook(|| {
        let opening = take(&context.opening);
        let runtime = context.runtime.clone();
        spawn(async move {
            let Some(opening) = opening else {
                return;
            };
            match runtime.spawn(opening).await {
                Ok(Ok(services)) => {
                    backend.set(Some(services));
                    run.call(vec![Job::Start]);
                }
                Ok(Err(notice)) => state.set(AppState::Unavailable(notice)),
                Err(err) => state.set(AppState::Unavailable(Notice {
                    title: "Démarrage interrompu".to_string(),
                    text: "KAAP n'a pas pu ouvrir son profil local.".to_string(),
                    detail: Some(err.to_string()),
                })),
            }
        });
    });

    use_hook(|| {
        let links = take(&context.links);
        spawn(async move {
            let Some(mut links) = links else {
                return;
            };
            while let Some(url) = links.recv().await {
                state.write().link_requested(url);
            }
        });
    });

    let view = state.read().view(Local::now().fixed_offset());
    rsx! {
        document::Title { "KAAP" }
        ThemeRoot { theme: ThemeChoice::System,
            AppScreen {
                view,
                onaction: move |action: InboxAction| {
                    let jobs = state.write().begin(action);
                    run.call(jobs);
                },
            }
        }
    }
}

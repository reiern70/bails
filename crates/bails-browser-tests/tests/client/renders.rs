//! Each render's events count once (#176), in a browser without the client: a form sent twice, as a double click sends
//! it while the first submit's version is still being saved, runs its handler once, and the browser shows what the
//! first made, not a copy with a warning.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use bails::form::FeedbackPanel;
use bails::{
    App, BoxFuture, Button, Component, Form, Label, MemoryStore, Mode, Page, PageContext, RenderKey, Result, SessionId,
    Spend, StateKey, StateStore, StateToken, StoredState, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Server, by_id};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::no_client::{events, next_version, open, text_of, without_client};

#[template("renders.html")]
struct TallyView;

#[derive(Default, Serialize, Deserialize)]
struct Tally {
    count: u32,
}

/// How many times the handler ran, in every request's extensions.
#[derive(Clone, Default)]
struct Runs(Arc<AtomicUsize>);

struct TallyPage;

impl Page for TallyPage {
    type Params = ();
    type State = Tally;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Tally> {
        Ok(Tally::default())
    }

    fn build(_tally: &Tally) -> Box<dyn Component<Tally>> {
        Box::new(TallyView {
            messages: FeedbackPanel::new(),
            count: Label::new(|tally: &Tally| tally.count),
            form: Form::new(tally_view::Form {
                save: Button::new(|tally: &mut Tally, cx| {
                    cx.extension::<Runs>()
                        .expect("the runs are in the extensions")
                        .0
                        .fetch_add(1, Ordering::SeqCst);
                    tally.count += 1;
                }),
            }),
        })
    }
}

/// A store in memory whose next save, once armed, takes a while: a submit that takes long.
#[derive(Clone, Default)]
struct SlowSave {
    store: Arc<MemoryStore>,
    armed: Arc<AtomicBool>,
}

impl StateStore for SlowSave {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            if self.armed.swap(false, Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            self.store.save(key, state, ttl).await
        })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_the_client_a_form_sent_twice_runs_once_and_shows_what_the_first_made() {
    let (runs, store) = (Runs::default(), SlowSave::default());
    let app = App::builder()
        .mount::<TallyPage>("/")
        .store(store.clone())
        .extension(runs.clone())
        .mode(Mode::Development)
        .build();
    let server = Server::start(without_client(Router::new().bails(app))).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // The browser drops the first submit for the second, while the first's version is being saved.
    store.armed.store(true, Ordering::SeqCst);
    tab.double_click(&by_id("bails-form:save")).await;

    next_version(&tab, &first).await;
    tab.wait_for(&format!("{} === '1'", text_of("bails-count"))).await;
    let sent = events(&server);
    assert_eq!(sent.len(), 2, "both submits were sent: {sent:#?}");
    assert_eq!(runs.0.load(Ordering::SeqCst), 1);
    assert!(
        !tab.eval::<bool>("document.body.textContent.includes('still being processed')")
            .await,
        "the browser shows what the first made, not a copy"
    );
    browser.close().await;
}

//! Each render's events count once (#176), in a browser without the client: a form sent twice, as a double click sends
//! it while the first submit's version is still being saved, runs its handler once, and the browser shows what the
//! first made, not a copy with a warning. The page sends the second submit once the server is saving the first (#220):
//! a double click sends both only when the browser had sent the first already, which is a matter of timing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use bails::form::FeedbackPanel;
use bails::{
    App, BoxFuture, Button, Component, Form, Label, MemoryStore, Mode, Page, PageContext, RenderKey, Result, SessionId,
    Spend, StateKey, StateStore, StateToken, StoredState, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::Server;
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

/// A store in memory whose next save, once armed, takes a while, and which tells when that save began: a submit that
/// takes long.
#[derive(Clone, Default)]
struct SlowSave {
    store: Arc<MemoryStore>,
    armed: Arc<AtomicBool>,
    saving: Arc<AtomicBool>,
}

impl StateStore for SlowSave {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move {
            if self.armed.swap(false, Ordering::SeqCst) {
                self.saving.store(true, Ordering::SeqCst);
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
    // Whether the first submit's version is being saved, for the page to know when to send the second.
    let saving = Arc::clone(&store.saving);
    let router = Router::new().route(
        "/saving",
        get(move || {
            let saving = saving.load(Ordering::SeqCst);
            async move { if saving { "yes" } else { "no" } }
        }),
    );
    let server = Server::start(without_client(router.bails(app))).await;
    let (browser, tab) = open(&server, "/").await;
    let first = tab.eval::<String>("location.href").await;

    // The browser drops the first submit for the second, which the page sends once the first's version is being saved
    // (#220). It is the page's script that sends both, with the button as a click does: a click the test sends once the
    // first is on its way sends nothing more.
    store.armed.store(true, Ordering::SeqCst);
    tab.run(
        "const form = document.getElementById('bails-form'), save = document.getElementById('bails-form:save');
         form.requestSubmit(save);
         const again = () => fetch('/saving').then(answer => answer.text())
             .then(saving => saving === 'yes' ? form.requestSubmit(save) : setTimeout(again, 10));
         again();",
    )
    .await;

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

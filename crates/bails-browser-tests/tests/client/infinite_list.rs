//! A polled infinite list (#1195) in a browser: its entries renew themselves in place, with their focus and scroll.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use antilia_widgets::infinite_list::InfiniteList;
use antilia_widgets::table::{Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::data::{DataProvider, Query};
use bails::text::Texts;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server};
use serde::{Deserialize, Serialize};

/// What the names of the users end with, which the test changes behind the page's back.
static VERSION: AtomicU32 = AtomicU32::new(1);

#[template("infinite_list.html")]
struct ListView;

#[derive(Clone, Serialize)]
struct User {
    id: u32,
    name: String,
}

impl Keyed for User {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

struct Users;

impl DataProvider for Users {
    type Row = User;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(30)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let version = VERSION.load(Ordering::SeqCst);
        let users: Vec<User> = (1..=30)
            .map(|id| User {
                id,
                name: format!("User {id} v{version}"),
            })
            .collect();
        Ok(query.slice(&users).to_vec())
    }

    async fn row(&self, _id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(None)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    users: TableState<()>,
}

struct ListPage;

type View = Loaded<Shown, TableData<User>>;

impl DataPage for ListPage {
    type Params = ();
    type State = Shown;
    type Data = TableData<User>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<TableData<User>> {
        Reading::new()
            .per_page(10)
            .infinite()
            .load(&Users, &shown.users, cx)
            .await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(ListView {
            users: InfiniteList::new(InState(lens!(Shown => users)), |page: &View| page.data())
                .scrolling()
                .poll(Duration::from_secs(1)),
        })
    }
}

/// The JavaScript expression of the entries the list shows.
const ENTRIES: &str = "[...document.querySelectorAll('#bails-users article[data-key]')]";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_polled_list_renews_its_entries_in_place() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<ListPage>("/list")
        .texts(texts)
        .widgets()
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/list")).await;
    tab.wait_for(&format!("window.Bails !== undefined && {ENTRIES}.length === 10"))
        .await;

    tab.run("const list = document.getElementById('bails-users'); list.scrollTop = list.scrollHeight")
        .await;
    tab.wait_for(&format!("{ENTRIES}.length === 20")).await;
    tab.run(&format!(
        "window.entry = {ENTRIES}[4]; entry.focus(); window.at = document.getElementById('bails-users').scrollTop"
    ))
    .await;

    VERSION.store(2, Ordering::SeqCst);
    tab.wait_for(&format!(
        "{ENTRIES}.length === 20 && {ENTRIES}.every((entry) => entry.textContent.endsWith(' v2'))"
    ))
    .await;
    assert!(
        tab.eval::<bool>(&format!(
            "{ENTRIES}[4] === window.entry && document.activeElement === window.entry \
             && window.at > 0 && document.getElementById('bails-users').scrollTop === window.at"
        ))
        .await,
        "the entry keeps its element and its focus, the list its scroll"
    );

    VERSION.store(3, Ordering::SeqCst);
    tab.wait_for(&format!(
        "{ENTRIES}.every((entry) => entry.textContent.endsWith(' v3'))"
    ))
    .await;
    browser.close().await;
}

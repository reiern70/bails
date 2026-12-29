//! Infinite lists in a browser: a polled one (#1195) renews its entries in place, with their focus and scroll; one whose
//! entries leave one at a time (#1523) numbers and refills those left; one that grows
//! upwards (#1888) stays at its end, or where the user is.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use antilia_widgets::infinite_list::{InfiniteList, reload, remove_entry};
use antilia_widgets::table::{BodyHeight, Reading, TableData, TableState};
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

/// The list of twenty-five rows whose entries leave by a click, ten a page.
struct DeletePage;

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    users: TableState<()>,
    deleted: Vec<u32>,
}

struct KeptUsers<'a>(&'a [u32]);

impl KeptUsers<'_> {
    fn kept(&self) -> Vec<User> {
        (1..=25)
            .filter(|id| !self.0.contains(id))
            .map(|id| User {
                id,
                name: format!("User {id}"),
            })
            .collect()
    }
}

impl DataProvider for KeptUsers<'_> {
    type Row = User;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(self.kept().len() as u64)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        Ok(query.slice(&self.kept()).to_vec())
    }

    async fn row(&self, _id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(None)
    }
}

impl DataPage for DeletePage {
    type Params = ();
    type State = Kept;
    type Data = TableData<User>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Kept> {
        Ok(Kept::default())
    }

    async fn load(kept: &Kept, cx: &PageContext<'_>) -> Result<TableData<User>> {
        Reading::new()
            .per_page(10)
            .infinite()
            .load(&KeptUsers(&kept.deleted), &kept.users, cx)
            .await
    }

    fn build(_page: &Loaded<Kept, TableData<User>>) -> Box<dyn Component<Loaded<Kept, TableData<User>>>> {
        Box::new(ListView {
            users: InfiniteList::new(InState(lens!(Kept => users)), |page: &Loaded<Kept, TableData<User>>| {
                page.data()
            })
            .scrolling()
            .entry_action("delete")
            .action("delete", |page: &mut Loaded<Kept, TableData<User>>, user: &User, cx| {
                page.deleted.push(user.id);
                remove_entry(cx, "users", &user.id);
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_list_whose_entries_leave_renumbers_and_refills_until_it_is_empty() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<DeletePage>("/list")
        .texts(texts)
        .widgets()
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/list")).await;
    tab.wait_for(&format!("window.Bails !== undefined && {ENTRIES}.length === 10"))
        .await;
    tab.run(&format!(
        "window.fourth = {ENTRIES}[3]; window.keys = () => {ENTRIES}.map((entry) => +entry.dataset.key); \
         window.right = (count) => {ENTRIES}.every((entry, index) => entry.ariaPosInSet === String(index + 1) \
         && entry.ariaSetSize === String(count))"
    ))
    .await;

    tab.run(&format!("{ENTRIES}[2].click()")).await;
    tab.wait_for("window.keys().length === 9 && window.right(24)").await;
    assert!(
        tab.eval::<bool>(&format!("{ENTRIES}[2] === window.fourth")).await,
        "the others keep their elements"
    );

    // Down to the end: every row comes once, in its order.
    tab.wait_for(
        "(() => { const list = document.getElementById('bails-users'); list.scrollTop = list.scrollHeight; \
         return window.keys().length === 24; })()",
    )
    .await;
    assert!(
        tab.eval::<bool>(
            "window.right(24) && window.keys().join() === \
             Array.from({ length: 25 }, (_, index) => index + 1).filter((id) => id !== 3).join()"
        )
        .await,
        "no row skipped nor twice"
    );
    assert!(
        tab.eval::<bool>("document.getElementById('bails-users:end').textContent === 'All 24 shown'")
            .await
    );

    for left in (0..24).rev() {
        tab.run(&format!("{ENTRIES}[0].click()")).await;
        tab.wait_for(&format!("window.keys().length === {left} && window.right({left})"))
            .await;
    }
    tab.wait_for("document.getElementById('bails-users:end').textContent === 'Nothing to show'")
        .await;

    // A list nobody scrolls loads more once the entries left no longer fill it.
    let tab = browser.open(&server.url("/list")).await;
    tab.wait_for(&format!("window.Bails !== undefined && {ENTRIES}.length === 10"))
        .await;
    for key in 1..=9 {
        tab.run(&format!("document.querySelector('[data-key=\"{key}\"]').click()"))
            .await;
        tab.wait_for(&format!("document.querySelector('[data-key=\"{key}\"]') === null"))
            .await;
    }
    tab.wait_for(&format!(
        "{ENTRIES}.length >= 4 && {ENTRIES}[0].dataset.key === '10' \
         && {ENTRIES}.every((entry, index) => +entry.dataset.key === index + 10)"
    ))
    .await;
    browser.close().await;
}

/// A chat of ten messages a page, whose newest is at its end.
struct ChatPage;

#[derive(Default, Serialize, Deserialize)]
struct Chat {
    messages: TableState<()>,
    sent: u32,
}

struct Messages(u32);

impl DataProvider for Messages {
    type Row = User;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(self.0.into())
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        let messages: Vec<User> = (1..=self.0)
            .rev()
            .map(|id| User {
                id,
                name: format!("Message {id}"),
            })
            .collect();
        Ok(query.slice(&messages).to_vec())
    }

    async fn row(&self, _id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(None)
    }
}

impl DataPage for ChatPage {
    type Params = ();
    type State = Chat;
    type Data = TableData<User>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Chat> {
        Ok(Chat {
            sent: 35,
            ..Chat::default()
        })
    }

    async fn load(chat: &Chat, cx: &PageContext<'_>) -> Result<TableData<User>> {
        Reading::new()
            .per_page(10)
            .infinite()
            .load(&Messages(chat.sent), &chat.messages, cx)
            .await
    }

    fn build(_page: &Loaded<Chat, TableData<User>>) -> Box<dyn Component<Loaded<Chat, TableData<User>>>> {
        Box::new(ListView {
            users: InfiniteList::new(
                InState(lens!(Chat => messages)),
                |page: &Loaded<Chat, TableData<User>>| page.data(),
            )
            .upwards()
            .height(BodyHeight::Pixels(200))
            .action("come", |page: &mut Loaded<Chat, TableData<User>>, _: &User, cx| {
                page.sent += 1;
                cx.add_self();
            })
            .action("send", |page: &mut Loaded<Chat, TableData<User>>, _: &User, cx| {
                page.sent += 1;
                reload(cx, "users");
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_list_that_grows_upwards_stays_at_its_end_or_where_the_user_is() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<ChatPage>("/chat")
        .texts(texts)
        .widgets()
        .mode(Mode::Production)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/chat")).await;
    tab.wait_for(&format!("window.Bails !== undefined && {ENTRIES}.length === 10"))
        .await;
    tab.run(&format!(
        "window.list = () => document.getElementById('bails-users'); \
         window.keys = () => {ENTRIES}.map((entry) => +entry.dataset.key); \
         window.atEnd = () => list().scrollTop > 0 && list().scrollHeight - list().scrollTop - list().clientHeight < 2; \
         window.topOf = (key) => list().querySelector(`article[data-key=\"${{key}}\"]`).getBoundingClientRect().top; \
         window.act = (action) => Bails.fire(list(), 'action', {{ action, key: String(keys().at(-1)) }})"
    ))
    .await;
    tab.wait_for("atEnd() && keys()[0] === 26 && keys().at(-1) === 35")
        .await;

    // A message comes: the list stays at its end.
    tab.run("act('come')").await;
    tab.wait_for("atEnd() && keys().at(-1) === 36").await;

    // The earlier ones come above, and what the user reads stays.
    tab.run("list().scrollTop = 0; window.first = keys()[0]; window.was = topOf(first)")
        .await;
    tab.wait_for("keys()[0] < first && !list().querySelector('.json-infinite-list-loading')")
        .await;
    let moved = tab.eval::<f64>("Math.abs(topOf(first) - was)").await;
    assert!(moved < 2.0, "the first entry moved by {moved}");
    assert!(
        tab.eval::<bool>("keys().every((key, index) => key === keys()[0] + index)")
            .await,
        "the entries are in their order"
    );

    // One more while the user reads: nothing moves, until they write one themselves.
    tab.run(
        "window.first = keys()[Math.floor(keys().length / 2)]; topOf(first); \
             list().scrollTop += topOf(first) - list().getBoundingClientRect().top",
    )
    .await;
    tab.run("requestAnimationFrame(() => requestAnimationFrame(() => { window.framed = true; }))")
        .await;
    tab.wait_for("window.framed === true").await;
    tab.run("window.was = topOf(first); act('come')").await;
    tab.wait_for("keys().at(-1) === 37").await;
    let moved = tab.eval::<f64>("Math.abs(topOf(first) - was)").await;
    assert!(moved < 2.0, "the entry read moved by {moved}");
    tab.run("act('send')").await;
    tab.wait_for("atEnd() && keys().at(-1) === 38").await;

    // Up to the first of all, each once.
    tab.wait_for("(() => { list().scrollTop = 0; return keys().length === 38; })()")
        .await;
    assert!(
        tab.eval::<bool>(&format!(
            "keys().every((key, index) => key === index + 1) \
             && {ENTRIES}.every((entry, index) => entry.ariaPosInSet === String(index + 1)) \
             && !list().querySelector('.json-infinite-list-more')"
        ))
        .await,
        "every message once, in its order"
    );
    let violations = browser.take_violations();
    assert!(violations.is_empty(), "{violations:?}");
    browser.close().await;
}

//! The page most tests drive, `board.html`: a count and the links that change it, a search box whose input goes to
//! the server as the user types, and a form, each answered by Ajax with the components it changes. Its state is kept
//! in a store that forgets it when a test asks.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Router;
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, Container, Form, Handle, Label, Link, MemoryStore, Mode, Page,
    PageContext, RenderKey, Result, SessionId, Spend, StateKey, StateStore, StateToken, StoredState, TextField, lens,
    template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;

const COUNT: Handle = Handle::new();
const SAVED: Handle = Handle::new();
const SEARCH: Handle = Handle::new();

#[template("board.html")]
struct BoardView;

/// The page's state.
#[derive(Default, Serialize, Deserialize)]
pub struct Board {
    count: u32,
    query: String,
    name: String,
    saves: u32,
}

struct BoardPage;

impl Page for BoardPage {
    type Params = ();
    type State = Board;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Board> {
        Ok(Board::default())
    }

    fn build(_board: &Board) -> Box<dyn Component<Board>> {
        Box::new(BoardView {
            count: Label::new(|board: &Board| board.count).handle(COUNT),
            increment: Link::new(|board: &mut Board, cx| {
                board.count += 1;
                cx.add(&COUNT);
            })
            .with_markup_id(),
            // Adds a component that is not there: the answer is an error.
            broken: Link::new(|_board: &mut Board, cx| cx.add_path("nowhere")).with_markup_id(),
            reset: Container::empty()
                .on("dblclick", |board: &mut Board, cx| {
                    board.count = 0;
                    board.query.clear();
                    cx.add(&COUNT);
                    cx.add(&SEARCH);
                    cx.focus_path("search:query");
                    cx.call("highlight", vec![json!("bails-count"), json!(300)]);
                    cx.call("scrollToTop", Vec::new());
                })
                .with_markup_id(),
            search: Container::new(board_view::Search {
                query: Container::empty()
                    .set_attribute("value", |board: &Board| board.query.clone())
                    .on("input", |board: &mut Board, cx| {
                        board.query = cx.params().get("q").unwrap_or_default().to_owned();
                        // The whole box again, the field the user types into with it.
                        cx.add(&SEARCH);
                    })
                    .with_markup_id(),
                found: Label::new(|board: &Board| format!("Looking for {:?}.", board.query)).with_markup_id(),
            })
            .handle(SEARCH),
            form: Form::new(board_view::Form {
                name: TextField::new(lens!(Board => name)),
                save: Button::new(|board: &mut Board, _| board.saves += 1).with_markup_id(),
            })
            .on("submit", |_board: &mut Board, cx| cx.add(&SAVED)),
            saved: Label::new(|board: &Board| format!("Saved {} times, the last as {:?}.", board.saves, board.name))
                .handle(SAVED),
        })
    }
}

/// A store in memory that forgets every state it holds when asked, as when they expire or the server restarts; it
/// keeps those saved afterwards.
#[derive(Clone, Default)]
pub struct Forgetful(Arc<Mutex<Arc<MemoryStore>>>);

impl Forgetful {
    /// Forgets every state saved so far.
    pub fn forget(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::default();
    }

    fn store(&self) -> Arc<MemoryStore> {
        Arc::clone(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl StateStore for Forgetful {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        let store = self.store();
        Box::pin(async move { store.save(key, state, ttl).await })
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        let store = self.store();
        Box::pin(async move { store.load(session, token).await })
    }

    fn spends_renders(&self) -> bool {
        true
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        let store = self.store();
        Box::pin(async move { store.spend(render, ttl).await })
    }
}

/// The board in a browser.
pub struct BoardTest {
    pub server: Server,
    pub browser: Browser,
    pub tab: Tab,
    pub store: Forgetful,
}

impl BoardTest {
    /// Serves the board, and opens it in a new browser.
    pub async fn open() -> Self {
        let store = Forgetful::default();
        let app = App::builder()
            .mount::<BoardPage>("/board")
            .store(store.clone())
            .mode(Mode::Production)
            .build();
        let server = Server::start(Router::new().bails(app)).await;
        let browser = Browser::launch().await;
        let tab = browser.open(&server.url("/board")).await;
        tab.wait_for("window.Bails !== undefined").await;
        Self {
            server,
            browser,
            tab,
            store,
        }
    }

    /// Puts the veil off for a minute, for the tests that click while requests wait.
    pub async fn without_veil(self) -> Self {
        self.tab.run("Bails.configure({ veilDelay: 60000 })").await;
        self
    }

    /// The text of the element with the markup id `id`.
    pub async fn text(&self, id: &str) -> String {
        self.tab.text(&bails_browser_tests::by_id(id)).await
    }

    /// Waits until the element with the markup id `id` shows `text`.
    pub async fn wait_for_text(&self, id: &str, text: &str) {
        let condition = format!(
            "document.getElementById({})?.textContent === {}",
            serde_json::to_string(id).unwrap(),
            serde_json::to_string(text).unwrap()
        );
        self.tab.wait_for(&condition).await;
    }

    /// The token of the page's state, in its `bails-state` meta element.
    pub async fn state(&self) -> String {
        self.tab
            .eval("document.querySelector('meta[name=\"bails-state\"]').content")
            .await
    }

    /// The page's address, its path and query.
    pub async fn address(&self) -> String {
        self.tab.eval("location.pathname + location.search").await
    }

    /// Closes the browser.
    pub async fn close(self) {
        self.browser.close().await;
    }
}

/// Waits a moment, for what should not happen to have its chance.
pub async fn moment() {
    tokio::time::sleep(Duration::from_millis(300)).await;
}

//! The state of the pages per browser tab (#576): with `AppBuilder::state_per_tab`, each page tells the client to send
//! its tab's id with its events, and the application gives the store the tab of each version an event makes.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::state::Spend;
use bails::{
    App, AppBuilder, BoxFuture, Component, Label, Link, MemoryStore, Mode, Page, PageContext, RenderKey, Result,
    SessionId, StateKey, StateStore, StateToken, StoredState, template,
};
use bails_test::Tester;
use bytes::Bytes;
use serde::{Deserialize, Serialize};

#[template("templates/counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Count {
    count: u32,
}

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(CounterView {
            count: Label::new(|count: &Count| count.count),
            increment: Link::new(|count: &mut Count, _cx| count.count += 1),
        })
    }
}

/// A memory store that notes the tab of each version saved.
#[derive(Default)]
struct Tabs {
    store: MemoryStore,
    saved: Arc<Mutex<Vec<Option<String>>>>,
}

impl StateStore for Tabs {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        let tab = key.tab.as_ref().map(|tab| tab.as_str().to_owned());
        self.saved.lock().unwrap().push(tab);
        self.store.save(key, state, ttl)
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        self.store.load(session, token)
    }

    fn spends_renders(&self) -> bool {
        self.store.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }

    fn keep<'a>(
        &'a self,
        render: &'a RenderKey,
        token: &'a StateToken,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<StateToken>>> {
        self.store.keep(render, token, ttl)
    }
}

const META: &str = r#"<meta name="bails-tab-state" content="1">"#;

/// A tester of the counter, its state kept per tab with `per_tab`, and the tabs of the versions saved.
async fn counter(per_tab: bool) -> (Tester, Arc<Mutex<Vec<Option<String>>>>) {
    let store = Tabs::default();
    let saved = store.saved.clone();
    let builder: AppBuilder = App::builder()
        .mount::<CounterPage>("/counter")
        .store(store)
        .mode(Mode::Development);
    let mut tester = Tester::new(builder.state_per_tab(per_tab).build());
    tester.start::<CounterPage>(()).await;
    (tester, saved)
}

#[tokio::test]
async fn an_event_gives_the_store_the_tab_it_came_from() {
    let (mut tester, saved) = counter(true).await;
    assert!(tester.html().contains(META), "{}", tester.html());

    tester
        .fire_with("increment", "click", &[("bails-tab", "tab-A_1")])
        .await;
    tester.fire("increment", "click").await;

    tester.assert_text("count", "2");
    assert_eq!(
        *saved.lock().unwrap(),
        [None, Some("tab-A_1".to_owned()), None],
        "the page as opened, then as each event left it, the last with no tab, which leaves it in its own"
    );
}

#[tokio::test]
async fn a_tab_that_is_no_id_of_the_client_is_none() {
    let (mut tester, saved) = counter(true).await;
    let long = "a".repeat(65);

    tester.fire_with("increment", "click", &[("bails-tab", "a/b")]).await;
    tester.fire_with("increment", "click", &[("bails-tab", &long)]).await;

    tester.assert_text("count", "2");
    assert_eq!(*saved.lock().unwrap(), [None, None, None]);
}

#[tokio::test]
async fn without_state_per_tab_the_page_asks_for_no_tab_and_the_store_gets_none() {
    let (mut tester, saved) = counter(false).await;
    assert!(!tester.html().contains("bails-tab-state"));

    tester.fire_with("increment", "click", &[("bails-tab", "tab")]).await;

    tester.assert_text("count", "1");
    assert_eq!(*saved.lock().unwrap(), [None, None]);
}

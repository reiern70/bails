//! The pages the tests serve.

use std::time::Duration;

use bails::push::{Push, TopicOf};
use bails::{App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[cfg(feature = "compression")]
const ROWS: Handle = Handle::new();
const TALK_HANDLE: Handle = Handle::new();

const NEWS: TopicOf<()> = TopicOf::new("news");
const TALK: TopicOf<()> = TopicOf::new("talk");

#[template("counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
pub struct Counter {
    count: u32,
}

/// A counter, with a link that counts.
pub struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: Label::new(|counter: &Counter| counter.count),
            increment: Link::new(|counter: &mut Counter, _| counter.count += 1),
        })
    }
}

#[template("news.html")]
struct NewsView;

/// A page subscribed to the topic `news` (#13).
pub struct NewsPage;

impl Page for NewsPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(NewsView {
            news: Container::empty().subscribe_to(NEWS),
        })
    }
}

#[template("talk.html")]
struct TalkView;

/// A page subscribed to the topic `talk`, whose link pushes to it (#14).
pub struct TalkPage;

impl Page for TalkPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(TalkView {
            talk: Container::new(talk_view::Talk {
                count: Label::new(|counter: &Counter| counter.count),
            })
            .subscribe_to(TALK)
            .handle(TALK_HANDLE),
            say: Link::new(|counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&TALK_HANDLE);
                cx.push(TALK, Push::new().message(json!("said")));
            }),
        })
    }
}

/// The application's first page, at its prefix.
pub struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter { count: 100 })
    }

    fn build(state: &Counter) -> Box<dyn Component<Counter>> {
        CounterPage::build(state)
    }
}

/// A page that takes a minute to make.
struct SlowPage;

impl Page for SlowPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok(Counter::default())
    }

    fn build(state: &Counter) -> Box<dyn Component<Counter>> {
        CounterPage::build(state)
    }
}

/// An application with its pages below `prefix`, such as `/admin` (or `` for none): the home page at the prefix
/// itself, the counter at `<prefix>/counter` and the slow page at `<prefix>/slow`.
pub fn app(prefix: &str) -> App {
    app_in(prefix, Mode::Development)
}

/// A page whose link adds 200 rows to it, in an Ajax answer Bails compresses (#768, #773).
#[cfg(feature = "compression")]
pub fn compressing_app() -> App {
    App::builder()
        .mount::<RowsPage>("/rows")
        .mode(Mode::Development)
        .compression(bails::Compression::on())
        .build()
}

#[cfg(feature = "compression")]
#[template("rows.html")]
struct RowsView;

#[cfg(feature = "compression")]
#[derive(Default, Serialize, Deserialize)]
struct Rows {
    rows: u32,
}

#[cfg(feature = "compression")]
struct RowsPage;

#[cfg(feature = "compression")]
impl Page for RowsPage {
    type Params = ();
    type State = Rows;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Rows> {
        Ok(Rows::default())
    }

    fn build(_state: &Rows) -> Box<dyn Component<Rows>> {
        Box::new(RowsView {
            rows: Label::new(|rows: &Rows| {
                (0..rows.rows)
                    .map(|row| format!("<tr><td>row {row}</td></tr>"))
                    .collect::<String>()
            })
            .handle(ROWS),
            grow: Link::new(|rows: &mut Rows, cx| {
                rows.rows += 200;
                cx.add(&ROWS);
            }),
        })
    }
}

/// The application of [`app`], in `mode`.
pub fn app_in(prefix: &str, mode: Mode) -> App {
    let home = if prefix.is_empty() { "/" } else { prefix };
    App::builder()
        .mount::<HomePage>(home)
        .mount::<CounterPage>(&format!("{prefix}/counter"))
        .mount::<SlowPage>(&format!("{prefix}/slow"))
        .mode(mode)
        .build()
}

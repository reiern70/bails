//! The pages the tests serve.

use bails::push::{Push, TopicOf};
use bails::{App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};
use serde_json::json;

const NEWS: TopicOf<()> = TopicOf::new("news");
const TALKING: TopicOf<()> = TopicOf::new("talk");

const TALK: Handle = Handle::new();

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
            .subscribe_to(TALKING)
            .handle(TALK),
            say: Link::new(|counter: &mut Counter, cx| {
                counter.count += 1;
                cx.add(&TALK);
                cx.push(TALKING, Push::new().message(json!("said")));
            }),
        })
    }
}

/// An application with the counter at `/counter`, in `mode`.
pub fn app_in(mode: Mode) -> App {
    App::builder().mount::<CounterPage>("/counter").mode(mode).build()
}

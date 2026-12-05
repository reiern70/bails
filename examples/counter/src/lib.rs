//! The counter, the smallest Bails application that does something: a number, a link that adds one to it, and a link
//! that sets it back to zero. The page shows it twice, as a panel with a template of its own: once over plain `POST`,
//! and once over Ajax.
//!
//! The page keeps both numbers in its state, a plain `serde` struct, which the application stores between requests;
//! the components are built from it again for each request. A click is sent by the JavaScript client that every page
//! loads. The plain counter's handlers change the state alone: the application stores it as the page's next version
//! and sends the browser there, which loads it whole (post/redirect/get). The Ajax counter's handlers also add the
//! counter's panel to the answer, which then brings the panel alone, rendered from the changed state, for the client
//! to put in place of the old one; the browser's address still changes to the new version. Either way the page's URL
//! names the version it shows: reloading shows the same numbers, and the back button the ones before. Without
//! JavaScript, both counters work as the plain one.
//!
//! `main.rs` serves the application on Axum, and `tests/counter.rs` drives it with the tester.

use bails::{
    App, AppBuilder, Component, ComponentExt, EventContext, Label, Link, Mode, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

#[template("page.html")]
struct PageView;

#[template("counter.html")]
struct CounterPanel;

/// What the page keeps between requests: the numbers of its two counters, and nothing else.
#[derive(Default, Serialize, Deserialize)]
pub struct Counters {
    /// How many times the plain counter was clicked since it last started.
    pub plain: u32,
    /// How many times the Ajax counter was clicked since it last started.
    pub ajax: u32,
}

/// One of the page's counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counter {
    /// The counter over plain `POST`, at `plain`.
    Plain,
    /// The counter over Ajax, at `ajax`.
    Ajax,
}

impl Counters {
    /// The number of `counter`.
    pub fn count(&self, counter: Counter) -> u32 {
        match counter {
            Counter::Plain => self.plain,
            Counter::Ajax => self.ajax,
        }
    }

    fn count_mut(&mut self, counter: Counter) -> &mut u32 {
        match counter {
            Counter::Plain => &mut self.plain,
            Counter::Ajax => &mut self.ajax,
        }
    }
}

/// The page, at `/`.
pub struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counters;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counters> {
        Ok(Counters::default())
    }

    fn build(_counters: &Counters) -> Box<dyn Component<Counters>> {
        Box::new(PageView {
            plain: panel(Counter::Plain),
            ajax: panel(Counter::Ajax),
        })
    }
}

/// The panel of `counter.html` for `counter`: its number, and the links that change it, the second one enabled only
/// while there is something to start again.
fn panel(counter: Counter) -> impl Component<Counters> {
    CounterPanel {
        count: Label::new(move |counters: &Counters| counters.count(counter)),
        increment: Link::new(move |counters: &mut Counters, cx| {
            let count = counters.count_mut(counter);
            *count = count.saturating_add(1);
            answer(counter, cx);
        }),
        reset: Link::new(move |counters: &mut Counters, cx| {
            *counters.count_mut(counter) = 0;
            answer(counter, cx);
        })
        .enabled_when(move |counters: &Counters| counters.count(counter) > 0),
    }
}

/// How a click on one of `counter`'s links is answered. The Ajax counter's handlers add its panel: an Ajax answer
/// brings the panel alone, with the new number and the links enabled as it asks. The plain counter's add nothing, so
/// the answer sends the browser to the page's new version.
fn answer(counter: Counter, cx: &mut EventContext<'_>) {
    if counter == Counter::Ajax {
        cx.add("ajax");
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder().mount::<CounterPage>("/").mode(mode)
}

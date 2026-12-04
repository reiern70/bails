//! The counter, the smallest Bails application that does something: a page with a number, a link that adds one to
//! it, and a link that sets it back to zero.
//!
//! The page keeps the number in its state, a plain `serde` struct, which the application stores between requests;
//! the components are built from it again for each request. A click is a `POST` of the link's event, sent by the
//! JavaScript client that every page loads; its handler changes the state, which is stored as the page's next
//! version, and the answer sends the browser there (post/redirect/get). So the page's URL names the version it shows:
//! reloading shows the same number, and the back button the one before.
//!
//! `main.rs` serves the application on Axum, and `tests/counter.rs` drives it with the tester.

use bails::{App, Component, ComponentExt, Label, Link, Mode, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};

#[template("counter.html")]
struct CounterView;

/// What the page keeps between requests: the number, and nothing else.
#[derive(Default, Serialize, Deserialize)]
pub struct Counter {
    /// How many times the link was clicked since the counter last started.
    pub count: u32,
}

/// The page, at `/`.
pub struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_counter: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: Label::new(|counter: &Counter| counter.count),
            increment: Link::new(|counter: &mut Counter, _| counter.count = counter.count.saturating_add(1)),
            reset: Link::new(|counter: &mut Counter, _| counter.count = 0)
                .enabled_when(|counter: &Counter| counter.count > 0),
        })
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page.
pub fn app(mode: Mode) -> App {
    App::builder().mount::<CounterPage>("/").mode(mode).build()
}

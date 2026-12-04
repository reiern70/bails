//! Checks that the shared interfaces fit together, by compiling a small counter page against them by hand: what the
//! template macro (#2), the components (#3) and the lenses (#4) will later write for us, with a text in the page's
//! language (#11) and a resource of a component (#27).
//!
//! Nothing here runs a stub: compiling it is the test. Once the stubs are filled in, #12's examples take its place.

use std::convert::Infallible;
use std::time::Duration;

use bails::{
    Answer, App, Args, Body, BoxFuture, Child, Component, ComponentExt, ComponentPath, Constant, Event, EventContext,
    Language, Lens, Markup, Mode, Model, Page, PageContext, Params, RenderContext, ResourceContext, Result, SessionId,
    StateKey, StateStore, StateToken, StoredState, Texts,
};
use bytes::Bytes;
use http::{Request, Response};
use http_body_util::Full;
use serde::{Deserialize, Serialize};
use tower_service::Service;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

/// `lens!(Counter => count)`, by hand.
struct CountLens;

impl Lens<Counter> for CountLens {
    type Target = u32;

    fn get<'s>(&self, state: &'s Counter) -> Option<&'s u32> {
        Some(&state.count)
    }

    fn get_mut<'s>(&self, state: &'s mut Counter) -> Option<&'s mut u32> {
        Some(&mut state.count)
    }
}

/// A label that shows a model's value.
struct CountLabel<M> {
    model: M,
}

impl<M: Model<Counter, Value = u32>> Component<Counter> for CountLabel<M> {
    fn render(&self, _markup: &Markup, state: &Counter, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = self.model.get(state).to_string();
        cx.out().text(&text);
        Ok(())
    }
}

/// A link that adds one by Ajax and updates the label; its title is a text, `{ $count }` in Fluent. It answers the
/// count as JSON at a URL of its own, `?s=…&r=increment.count`, and adds the number a form posts there.
struct Increment;

impl Component<Counter> for Increment {
    fn render(&self, _markup: &Markup, state: &Counter, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.event_url("click");
        let count_url = cx.resource_url("count");
        let title = cx.text_with("increment-title", &Args::new().with("count", state.count))?;
        let _: &Language = cx.language();
        cx.out().markup("<a href=\"#\"");
        cx.out().attribute("data-bails-on-click", &url);
        cx.out().attribute("data-count-url", &count_url);
        cx.out().attribute("title", &title);
        cx.out().markup(">More</a>");
        Ok(())
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut Counter,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            let _: &ComponentPath = cx.path();
            if cx.method() == http::Method::POST {
                state.count += params.get("add").and_then(|add| add.parse().ok()).unwrap_or(0);
            }
            match name {
                "count" => Answer::json(&state.count),
                _ => Err(bails::Error::new(bails::ErrorKind::NotFound, "no such resource")),
            }
        })
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut Counter,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if event.name() == "click" {
                let count = CountLens.get(state).copied().unwrap_or_default();
                CountLens.set(state, count + 1);
                cx.add(ComponentPath::parse("count").expect("a valid path"));
                let _: String = cx.text("incremented")?;
            }
            Ok(())
        })
    }
}

/// The page's root: `<p>Clicked <span bails:id="count">0</span> times.</p> <a bails:id="increment">More</a>`.
struct CounterView<M> {
    count: CountLabel<M>,
    increment: Increment,
}

impl<M: Model<Counter, Value = u32>> Component<Counter> for CounterView<M> {
    fn render(&self, markup: &Markup, state: &Counter, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.out().markup("<p>Clicked ");
        cx.render_child("count", &self.count, markup, state)?;
        cx.out().markup(" times.</p>");
        cx.render_child("increment", &self.increment, markup, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &Counter, id: &str) -> Option<Child<'a, Counter>> {
        match id {
            "count" => Some(Child::borrowed(&self.count, markup)),
            "increment" => Some(Child::borrowed(&self.increment, markup)),
            _ => None,
        }
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &Counter,
        visit: &mut dyn FnMut(&str, Child<'_, Counter>) -> Result<()>,
    ) -> Result<()> {
        visit("count", Child::borrowed(&self.count, markup))?;
        visit("increment", Child::borrowed(&self.increment, markup))
    }
}

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: CountLabel {
                model: |state: &Counter| state.count,
            },
            increment: Increment,
        })
    }
}

/// A label with a resource added by `ComponentExt`, which answers a text in the request's language.
fn label_with_resource() -> impl Component<Counter> {
    CountLabel { model: Constant(1) }.with_resource("title", |_params, _state: &mut Counter, cx| {
        Ok(Answer::text(cx.text("title")?))
    })
}

/// A store that keeps nothing.
struct Forgetful;

impl StateStore for Forgetful {
    fn save<'a>(&'a self, key: &'a StateKey, _state: Bytes, _ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        Box::pin(async move { Ok(StateToken::new(format!("{}.{}", key.instance.0, key.version))) })
    }

    fn load<'a>(
        &'a self,
        _session: &'a SessionId,
        _token: &'a StateToken,
    ) -> BoxFuture<'a, Result<Option<StoredState>>> {
        Box::pin(async { Ok(None) })
    }
}

fn app() -> App {
    App::builder()
        .mount::<CounterPage>("/counter")
        .store(Forgetful)
        .mode(Mode::Development)
        .texts(Texts::default())
        .build()
}

/// A constant is a model too.
fn constant_label() -> CountLabel<Constant<u32>> {
    CountLabel { model: Constant(7) }
}

fn is_a_tower_service<T>()
where
    T: Service<Request<Full<Bytes>>, Response = Response<Body>, Error = Infallible> + Clone + Send + Sync + 'static,
    T::Future: Send + 'static,
{
}

#[test]
fn the_interfaces_fit_together() {
    is_a_tower_service::<App>();
    let _: fn() -> App = app;
    let _: fn() -> CountLabel<Constant<u32>> = constant_label;
    let _ = label_with_resource;
}

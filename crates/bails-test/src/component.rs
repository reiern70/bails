//! A component tested without a page of its own (#1140).

use std::marker::PhantomData;
use std::sync::Arc;

use bails::{App, AppBuilder, Component, Mode, Page, PageContext, Result, template};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Tester;

#[template("templates/component.html")]
struct ComponentView;

/// The page that shows the component under test.
struct ComponentPage<S>(PhantomData<fn() -> S>);

/// What the page is made of, in the extensions of the application's requests.
struct Alone<S> {
    /// The state of a fresh visit, encoded.
    state: Vec<u8>,
    component: Arc<dyn Fn() -> Box<dyn Component<S>> + Send + Sync>,
}

impl<S> Clone for Alone<S> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            component: Arc::clone(&self.component),
        }
    }
}

impl<S: Serialize + DeserializeOwned + Send + Sync + 'static> Page for ComponentPage<S> {
    type Params = ();
    type State = S;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<S> {
        let alone = cx.extension::<Alone<S>>().expect("the application holds the component");
        Ok(postcard::from_bytes(&alone.state).expect("a state reads as it was written"))
    }

    fn build(_state: &S) -> Box<dyn Component<S>> {
        let alone = bails::current::extension::<Alone<S>>().expect("the application holds the component");
        Box::new(ComponentView {
            component: (alone.component)(),
        })
    }
}

impl Tester {
    /// Shows the component `component` makes, with `state` as the page's, in a page of the tester's own (#1140): a
    /// panel, at the path `component`, so its children are at `component:name`. The page works as any other from then
    /// on.
    ///
    /// ```
    /// use bails::{Label, Link, template};
    /// use bails_test::Tester;
    ///
    /// #[template("tests/templates/tally.html")]
    /// struct Tally;
    ///
    /// # tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
    /// let mut tester = Tester::start_component(1u32, || Tally {
    ///     count: Label::new(|count: &u32| *count),
    ///     more: Link::new(|count: &mut u32, _cx| *count += 1),
    /// })
    /// .await;
    /// tester.click("component:more").await.assert_text("component:count", "2");
    /// # });
    /// ```
    ///
    /// # Panics
    ///
    /// When `state` cannot be encoded, as the state of a page is.
    #[track_caller]
    pub fn start_component<S, C>(
        state: S,
        component: impl Fn() -> C + Send + Sync + 'static,
    ) -> impl Future<Output = Self>
    where
        S: Serialize + DeserializeOwned + Send + Sync + 'static,
        C: Component<S> + 'static,
    {
        Self::start_component_in(App::builder(), state, component)
    }

    /// [`start_component`](Self::start_component), in the application of `app`: with its texts, its session, its
    /// extensions and the pages the component links to. It runs in [`Mode::Development`].
    ///
    /// # Panics
    ///
    /// As [`start_component`](Self::start_component), and when `app` does not build or mounts another page at
    /// `/component`.
    #[track_caller]
    pub fn start_component_in<S, C>(
        app: AppBuilder,
        state: S,
        component: impl Fn() -> C + Send + Sync + 'static,
    ) -> impl Future<Output = Self>
    where
        S: Serialize + DeserializeOwned + Send + Sync + 'static,
        C: Component<S> + 'static,
    {
        let alone = Alone::<S> {
            state: postcard::to_allocvec(&state)
                .unwrap_or_else(|error| panic!("the state of the component cannot be encoded: {error}")),
            component: Arc::new(move || Box::new(component())),
        };
        let app = app
            .mode(Mode::Development)
            .mount::<ComponentPage<S>>("/component")
            .extension(alone)
            .build();
        async move {
            let mut tester = Self::new(app);
            tester.start::<ComponentPage<S>>(()).await;
            tester
        }
    }
}

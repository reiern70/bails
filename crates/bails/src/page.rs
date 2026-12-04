//! Pages: a state, the parameters of a bookmarkable URL, and the component tree built from the state (#5, #6).

use std::future::Future;

use http::request::Parts;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Component, Result};

/// A page, mounted at a URL with [`AppBuilder::mount`](crate::AppBuilder::mount).
///
/// A fresh visit to the page's URL makes its state with [`init`](Self::init), from the URL's parameters alone, so the
/// page is bookmarkable. From then on the state is stored (#5), and each request loads it, builds the tree from it
/// with [`build`](Self::build), sends the event to the component it is for (which may change the state), builds the
/// tree again from the changed state, and renders it (#6).
pub trait Page: Send + Sync + 'static {
    /// The typed parameters of the page's URL, from its path (`/customers/{id}`) and query, through `serde`; `()` for
    /// a page without any.
    type Params: Serialize + DeserializeOwned + Send + 'static;

    /// Everything the page keeps between requests. Only this is stored, never the components.
    type State: Serialize + DeserializeOwned + Send + Sync + 'static;

    /// The state of a fresh visit, from the URL's parameters. An error of kind
    /// [`NotFound`](crate::ErrorKind::NotFound) when they point at nothing.
    fn init(params: Self::Params, cx: &PageContext<'_>) -> impl Future<Output = Result<Self::State>> + Send;

    /// The component tree for `state`. It lives for one request, and may be built twice in one: before an event and
    /// after it has changed the state. It must not keep references into the state; models and lenses read it
    /// when the tree renders.
    fn build(state: &Self::State) -> Box<dyn Component<Self::State>>;
}

/// What a page's [`init`](Page::init) can see of the request.
pub struct PageContext<'r> {
    parts: &'r Parts,
}

impl<'r> PageContext<'r> {
    pub(crate) fn new(parts: &'r Parts) -> Self {
        Self { parts }
    }

    /// The request's headers.
    pub fn headers(&self) -> &'r http::HeaderMap {
        &self.parts.headers
    }

    /// A value the application put into the request's extensions, such as a database pool added with a `tower`
    /// layer; `None` when there is none of type `T`.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }
}

//! Events sent to components, and what their handlers can do (#6, #9, #10).

use http::request::Parts;

use crate::app::routes::Routes;
use crate::text::Scope;
use crate::{Args, ComponentPath, DataPage, Language, Resource, Result, Texts};

/// An event sent to a component: its name (`click`, `submit`, `change`) and the request's parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Event {
    name: String,
    params: Params,
}

impl Event {
    /// An event named `name`, with the request's `params`.
    pub fn new(name: impl Into<String>, params: Params) -> Self {
        Self {
            name: name.into(),
            params,
        }
    }

    /// The event's name: `click`, `submit`, `change`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The request's parameters: its query's and its form body's.
    pub fn params(&self) -> &Params {
        &self.params
    }
}

/// The parameters of a request, in their order: its query's, then its form body's. A name may repeat, as check boxes
/// do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params(Vec<(String, String)>);

impl Params {
    /// No parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a parameter after the others.
    pub fn push(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.0.push((name.into(), value.into()));
    }

    /// The first value of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.iter().find(|(n, _)| *n == name).map(|(_, value)| value)
    }

    /// Every value of `name`, in order.
    pub fn get_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.iter().filter(move |(n, _)| *n == name).map(|(_, value)| value)
    }

    /// Every parameter, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl<N: Into<String>, V: Into<String>> FromIterator<(N, V)> for Params {
    fn from_iter<I: IntoIterator<Item = (N, V)>>(params: I) -> Self {
        Self(
            params
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect(),
        )
    }
}

/// What an event handler can do besides changing the state.
///
/// Later issues add what they need, each through a pull request of its own: feedback messages (#9).
pub struct EventContext<'r> {
    parts: &'r Parts,
    routes: &'r Routes,
    path: ComponentPath,
    texts: &'r Texts,
    language: Language,
    /// The templates the component sits in, found on the way down to it.
    scope: Scope,
    ajax: bool,
    redirect: Option<String>,
    updates: Vec<ComponentPath>,
    focus: Option<ComponentPath>,
    calls: Vec<(String, Vec<serde_json::Value>)>,
}

impl<'r> EventContext<'r> {
    pub(crate) fn new(
        parts: &'r Parts,
        routes: &'r Routes,
        path: ComponentPath,
        ajax: bool,
        texts: &'r Texts,
        language: Language,
    ) -> Self {
        Self {
            parts,
            routes,
            path,
            texts,
            language,
            scope: Scope::default(),
            ajax,
            redirect: None,
            updates: Vec::new(),
            focus: None,
            calls: Vec::new(),
        }
    }

    /// The path of the component the event was sent to.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The language of the request (#11).
    pub fn language(&self) -> &Language {
        &self.language
    }

    /// The text `key` for the component the event was sent to, in the request's language (#11), as
    /// [`RenderContext::text`](crate::RenderContext::text) finds it while rendering.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when there is no such text, or it needs arguments.
    pub fn text(&self, key: &str) -> Result<String> {
        self.texts.find(&self.language, &self.scope, &self.path, key, None)
    }

    /// The text `key` with its arguments, `{ $count }` in Fluent; see [`text`](Self::text).
    pub fn text_with(&self, key: &str, args: &Args) -> Result<String> {
        self.texts
            .find(&self.language, &self.scope, &self.path, key, Some(args))
    }

    /// Whether the event came by Ajax, so the answer updates components instead of the whole page (#10).
    pub fn is_ajax(&self) -> bool {
        self.ajax
    }

    /// Re-renders the component at `path` in the Ajax answer (#10). Without Ajax the whole page renders anyway.
    pub fn add(&mut self, path: ComponentPath) {
        self.updates.push(path);
    }

    /// Moves the focus to the component at `path` after an Ajax answer is applied (#10).
    pub fn focus(&mut self, path: ComponentPath) {
        self.focus = Some(path);
    }

    /// Calls a function the application registered with the JavaScript client, after an Ajax answer is applied
    /// (#10, #18).
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.calls.push((name.into(), args));
    }

    /// Sends the browser to page `P` with `params` once the event is handled, instead of rendering this page again:
    /// a fresh visit to its bookmarkable URL. The changes the handler made to this page's state are not kept.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `P` is not mounted or `params` do not fit its
    /// path.
    pub fn redirect<P: DataPage>(&mut self, params: P::Params) -> Result<()> {
        self.redirect = Some(self.routes.url_of::<P>(&params)?);
        Ok(())
    }

    /// The URL of resource `R` with `params` (#26), as [`App::url_of_resource`](crate::App::url_of_resource) gives it.
    ///
    /// An error of kind [`Internal`](crate::ErrorKind::Internal) when `R` is not mounted or `params` do not fit its
    /// path.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        self.routes.url_of_resource::<R>(params)
    }

    /// A value the application put into the request's extensions, such as a database pool added with a `tower`
    /// layer; `None` when there is none of type `T`.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&'r T> {
        self.parts.extensions.get::<T>()
    }

    /// The templates the component sits in, which the dispatch finds on its way down.
    pub(crate) fn scope_mut(&mut self) -> &mut Scope {
        &mut self.scope
    }

    /// Where [`redirect`](Self::redirect) sends the browser, if it was called.
    pub(crate) fn take_redirect(&mut self) -> Option<String> {
        self.redirect.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_keep_their_order_and_repeated_names() {
        let params: Params = [("tag", "a"), ("name", "Ana"), ("tag", "b")].into_iter().collect();

        assert_eq!(params.get("name"), Some("Ana"));
        assert_eq!(params.get("tag"), Some("a"));
        assert_eq!(params.get_all("tag").collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(params.get("missing"), None);
        assert_eq!(params.len(), 3);
    }

    #[test]
    fn an_event_has_a_name_and_the_params() {
        let mut params = Params::new();
        params.push("name", "Ana");
        let event = Event::new("submit", params);

        assert_eq!(event.name(), "submit");
        assert_eq!(event.params().get("name"), Some("Ana"));
    }
}

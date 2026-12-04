//! Events sent to components, and what their handlers can do (#6, #9, #10).

use http::request::Parts;

use crate::ajax::Call;
use crate::app::routes::Routes;
use crate::app::{Exchange, accept_language};
use crate::session::SessionCell;
use crate::text::Scope;
use crate::{Args, ComponentPath, DataPage, Language, Resource, Result, SessionData, SessionGuard, Texts};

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
/// # Ajax
///
/// The JavaScript client sends every event by Ajax (#18). By default the answer sends the browser to the page's new
/// version, which it loads whole, as it does without JavaScript. A handler that [adds](Self::add) components, moves the
/// [focus](Self::focus) or [calls](Self::call) a function of the client keeps the page instead: the answer holds the
/// components it added, rendered again from the changed state, and the browser puts them in place of their elements,
/// so the rest of the page, its scroll position, focus and typed input, stays as it is (#10). An Ajax behavior,
/// [`ComponentExt::on`](crate::ComponentExt::on), always keeps the page, and [`keep_page`](Self::keep_page) does so
/// with nothing added.
///
/// Without JavaScript the same handler runs, and the browser loads the page's new version: links and forms work
/// either way.
///
/// Later issues add what they need, each through a pull request of its own: feedback messages (#9).
pub struct EventContext<'r> {
    parts: &'r Parts,
    routes: &'r Routes,
    path: ComponentPath,
    params: &'r Params,
    texts: &'r Texts,
    language: Language,
    session: &'r SessionCell,
    /// The templates the component sits in, found on the way down to it.
    scope: Scope,
    ajax: bool,
    redirect: Option<String>,
    keep: bool,
    updates: Vec<String>,
    focus: Option<String>,
    calls: Vec<Call>,
}

/// What a handler that keeps the page asked the Ajax answer for (#10): the paths of the components to render again,
/// as the handler gave them, the component to focus and the functions to call.
pub(crate) struct Requested {
    pub(crate) updates: Vec<String>,
    pub(crate) focus: Option<String>,
    pub(crate) calls: Vec<Call>,
}

impl<'r> EventContext<'r> {
    pub(crate) fn new(
        exchange: &'r Exchange,
        routes: &'r Routes,
        path: ComponentPath,
        params: &'r Params,
        texts: &'r Texts,
    ) -> Self {
        Self {
            parts: &exchange.parts,
            routes,
            path,
            params,
            texts,
            language: exchange.language.clone(),
            session: &exchange.session,
            scope: Scope::default(),
            ajax: exchange.ajax,
            redirect: None,
            keep: false,
            updates: Vec::new(),
            focus: None,
            calls: Vec::new(),
        }
    }

    /// The path of the component the event was sent to.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }

    /// The request's parameters, its query's and its form body's, as the event brought them: a `change` or `input`
    /// event of a form control brings the control's name and value (`docs/ajax-protocol.md`). Bails' own fields,
    /// `bails-state` and `bails-token`, are among them.
    pub fn params(&self) -> &'r Params {
        self.params
    }

    /// The language of the request (#11).
    /// The language of the request (#11): the one the user chose, kept in the session, or else the one its
    /// `Accept-Language` asks for (#28).
    pub fn language(&self) -> &Language {
        &self.language
    }

    /// Keeps `language` in the session as the one the user chose, for this request's texts from now on and for the
    /// next requests' (#28); `None` forgets the choice, so the request's `Accept-Language` chooses again. A language
    /// the application does not speak counts as no choice, until it does.
    pub fn set_language(&mut self, language: Option<Language>) {
        self.language = self.texts.choose(language.as_ref(), accept_language(self.parts));
        self.session.lock().set_language(language);
    }

    /// The session's data, to read and to change: the user's own, kept across the pages of the visit (#28). `S` is
    /// the type given with [`AppBuilder::session`](crate::AppBuilder::session); a session starts with its default.
    ///
    /// ```
    /// # use bails::{EventContext, Result};
    /// # #[derive(Default, serde::Serialize, serde::Deserialize)]
    /// # struct Visit { visits: u32 }
    /// # fn visit(cx: &mut EventContext<'_>) -> Result<()> {
    /// cx.session::<Visit>()?.visits += 1;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The guard holds the session while it lives, so it cannot be kept across an `.await`. An error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the application's session data is not an `S`.
    pub fn session<S: SessionData>(&mut self) -> Result<SessionGuard<'_, S>> {
        self.session.data()
    }

    /// Gives the session a new id, keeping its data: at login, against session fixation (#28). The old id's cookie
    /// then finds nothing, and its pages' states expire; the request token changes with the id. So the browser goes on
    /// to a page: the one [`redirect`](Self::redirect) names, or the next version of this page, kept under the new id.
    pub fn renew_session(&mut self) {
        self.session.lock().renew();
    }

    /// Ends the session: at logout (#28). Its data, the language the user chose and its pages' states go, and the
    /// browser gets a new id, with which it goes on to a page, as after [`renew_session`](Self::renew_session). What
    /// the handler puts into the session after this is kept under the new id.
    pub fn end_session(&mut self) {
        self.session.lock().end();
        self.language = self.texts.choose(None, accept_language(self.parts));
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

    /// Whether the event came by Ajax, so the answer can update components instead of the whole page (#10).
    pub fn is_ajax(&self) -> bool {
        self.ajax
    }

    /// Renders the component at `path`, such as `form:name`, again in the Ajax answer, from the state as the handler
    /// leaves it, and [keeps the page](Self::keep_page) (#10). Without Ajax the whole page renders anyway.
    ///
    /// - A component within another one added renders with it, once.
    /// - The page's root, the empty path, is the whole page: the browser loads the page's new version, and the
    ///   answer holds nothing else.
    /// - A component the handler hid renders as its placeholder, so a later update can show it again. One that is
    ///   not on the page, because a component around it is hidden, is left out.
    /// - The component must write an element of its own, which its update replaces: a [`ListView`](crate::ListView)
    ///   or a [`RepeatingView`](crate::RepeatingView) writes only its items, so update a
    ///   [`Container`](crate::Container) around it.
    ///
    /// A path that is malformed, names no component or names one that writes no element of its own is an error of
    /// kind [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn add(&mut self, path: impl AsRef<str>) {
        self.keep = true;
        self.updates.push(path.as_ref().to_owned());
    }

    /// Moves the focus to the element of the component at `path` once an Ajax answer is applied, and
    /// [keeps the page](Self::keep_page) (#10). The focus stays where it is when the page does not show the
    /// component. A path that is malformed or names no component is an error of kind
    /// [`Internal`](crate::ErrorKind::Internal) when the answer is written.
    pub fn focus(&mut self, path: impl AsRef<str>) {
        self.keep = true;
        self.focus = Some(path.as_ref().to_owned());
    }

    /// Calls the function the application registered with the JavaScript client under `name`
    /// (`Bails.register(name, fn)`), with `args`, once an Ajax answer is applied, and
    /// [keeps the page](Self::keep_page) (#10, #18). The calls go in the order they were asked for. The server never
    /// sends JavaScript to run, which a strict Content Security Policy would block.
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.keep = true;
        self.calls.push(Call {
            name: name.into(),
            args,
        });
    }

    /// Answers an Ajax event by updating the current page, with the components [added](Self::add) and no others,
    /// instead of sending the browser to the page's new version (#10). The browser still gets the new version's
    /// state and URL, so a reload shows the changed state. An Ajax behavior,
    /// [`ComponentExt::on`](crate::ComponentExt::on), keeps the page before its handler runs.
    ///
    /// Without Ajax it changes nothing: the browser loads the page's new version.
    pub fn keep_page(&mut self) {
        self.keep = true;
    }

    /// Sends the browser to page `P` with `params` once the event is handled, instead of rendering this page again:
    /// a fresh visit to its bookmarkable URL. The changes the handler made to this page's state are not kept, and
    /// neither are the components it added.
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

    /// What the Ajax answer is to hold, when the handler keeps the page.
    pub(crate) fn take_requested(&mut self) -> Option<Requested> {
        self.keep.then(|| Requested {
            updates: std::mem::take(&mut self.updates),
            focus: self.focus.take(),
            calls: std::mem::take(&mut self.calls),
        })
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

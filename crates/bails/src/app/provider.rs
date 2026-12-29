//! The page that answers a path, chosen by the application at each request (#1811).

use std::future::Future;
use std::marker::PhantomData;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use http::request::Parts;
use http::{Method, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::pages::sent;
use super::routes::{RESOURCE_PARAM, Route, Routes};
use super::{Exchange, Failure, Inner, answering, panics, prefix, routes};
use crate::ajax::AJAX_HEADER;
use crate::current::{self, Scope};
use crate::https::OverHttps;
use crate::page::Going;
use crate::session::SessionCell;
use crate::text::Texts;
use crate::{Body, BoxFuture, DataPage, Error, ErrorKind, Language, PageContext, Result};

/// Chooses the page that answers a path, at each request (#1811), as Wicket's `getHomePage()` does for the home page and
/// a request mapper's `IPageProvider` for any other: a home page that depends on who is signed in, or `/orders/{id}`,
/// the page of a draft or that of an invoice. Mounted with
/// [`AppBuilder::mount_provider`](crate::AppBuilder::mount_provider).
///
/// ```
/// use bails::{App, Label, Page, PageContext, PageProvider, ProvidedPage, Result, template};
/// use serde::{Deserialize, Serialize};
/// # use bails::Component;
///
/// #[derive(Default, Serialize, Deserialize)]
/// struct User {
///     admin: bool,
/// }
///
/// struct Home;
///
/// impl PageProvider for Home {
///     type Params = ();
///
///     async fn page(_params: (), cx: &PageContext<'_>) -> Result<ProvidedPage> {
///         Ok(if cx.session::<User>()?.admin {
///             ProvidedPage::of::<AdminHome>(())
///         } else {
///             ProvidedPage::of::<Welcome>(())
///         })
///     }
/// }
/// # macro_rules! page { ($name:ident) => {
/// # struct $name;
/// # impl Page for $name {
/// #     type Params = ();
/// #     type State = ();
/// #     async fn init(_: (), _: &PageContext<'_>) -> Result<()> { Ok(()) }
/// #     fn build(_: &()) -> Box<dyn Component<()>> { unimplemented!() }
/// # }
/// # } }
/// # page!(AdminHome);
/// # page!(Welcome);
///
/// let app = App::builder()
///     .mount::<AdminHome>("/admin")
///     .mount::<Welcome>("/welcome")
///     .mount_provider::<Home>("/")
///     .build();
/// assert_eq!(app.home_url()?.as_deref(), Some("/"));
/// # Ok::<(), bails::Error>(())
/// ```
///
/// # The page it gives
///
/// The page answers there, without a redirect, as a fresh visit to its own URL with the parameters given: it is mounted
/// at a path of its own, and all that is said of it holds. Its [access](DataPage::access) and the application's rule are
/// asked, with those parameters; it comes over HTTPS when
/// [`require_https`](crate::AppBuilder::require_https) says so; its [policy](DataPage::policy) and its host are its own;
/// and the [request listeners](crate::lifecycle::RequestListener) hear of a visit to that page. A page the visitor may
/// not see is refused as at its own path, whatever the provider chose.
///
/// The provider is asked again by each `GET` or `HEAD` of its path, a reload too, so signing in or out changes the page
/// there. The page's events, its versions and the links to it are of its own URL, where the browser goes with the first
/// of them that makes a new version: the provider is not asked for them.
///
/// Its answer is kept out of the caches that users share, as the application may choose by anything of the request.
///
/// # Elsewhere
///
/// [`PageContext::redirect`], and its kin, send the browser elsewhere from here, as from a page's
/// [`init`](DataPage::init), in place of the page given. An error is answered with its error page: of kind
/// [`NotFound`](ErrorKind::NotFound), when the path leads to nothing. A visitor sent to sign in from the page given goes
/// on to the provider's URL once they did, so it chooses again.
pub trait PageProvider: Send + Sync + 'static {
    /// The typed parameters of the path it is mounted at and of the query, as [`Page::Params`](crate::Page::Params).
    type Params: Serialize + DeserializeOwned + Send + 'static;

    /// The page that answers the request.
    fn page(params: Self::Params, cx: &PageContext<'_>) -> impl Future<Output = Result<ProvidedPage>> + Send;
}

/// A mounted page and its parameters, which a [`PageProvider`] chose (#1811).
pub struct ProvidedPage {
    name: &'static str,
    #[allow(clippy::type_complexity)]
    written: Box<dyn for<'r> FnOnce(&'r Routes) -> Result<(&'r Route, String)> + Send>,
}

impl ProvidedPage {
    /// Page `P` with `params`. The request fails with an error of kind [`Internal`](ErrorKind::Internal) when `P` is not
    /// mounted or `params` do not fit its path.
    pub fn of<P: DataPage>(params: P::Params) -> Self {
        Self {
            name: std::any::type_name::<P>(),
            written: Box::new(move |routes| routes.written_of::<P>(&params)),
        }
    }

    /// Its route, and the URL it writes, before the URL listeners.
    pub(super) fn written(self, routes: &Routes) -> Result<(&Route, String)> {
        (self.written)(routes)
    }
}

impl std::fmt::Debug for ProvidedPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ProvidedPage").field(&self.name).finish()
    }
}

/// A mounted page provider, with its type erased.
pub(crate) trait ProviderHandler: Send + Sync {
    /// The page for the URL's parameters, `path` and `query`.
    fn page<'a>(
        &'a self,
        route: &'a Route,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<ProvidedPage>>;
}

/// The [`ProviderHandler`] of provider `P`.
pub(super) struct ProviderType<P>(PhantomData<fn() -> P>);

impl<P> ProviderType<P> {
    pub(super) fn new() -> Self {
        Self(PhantomData)
    }
}

impl<P: PageProvider> ProviderHandler for ProviderType<P> {
    fn page<'a>(
        &'a self,
        route: &'a Route,
        path: Vec<(String, String)>,
        query: &'a [(String, String)],
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<ProvidedPage>> {
        Box::pin(async move { P::page(route.params::<P::Params>(path, query)?, cx).await })
    }
}

/// The URL of the provider that gave the page a request is answered with (#1811), which the browser shows.
pub(crate) struct AskedAt {
    /// As its parameters write it, before the URL listeners, the language and the base path.
    pub(crate) written: String,
    /// As the browser asks for it.
    pub(crate) url: String,
}

/// What a provider's request is answered with.
pub(super) enum Provided<'r> {
    /// The page mounted at the route, with the values of its path's `{…}` segments, at the URL it writes.
    Page(&'r Route, Vec<(String, String)>, String, AskedAt),
    /// The browser goes elsewhere.
    Answered(Response<Body>),
}

/// The page a request was answered with in place of its URL's provider (#1811), in the answer's extensions: its own URL,
/// for the tester (#8).
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct ProvidedUrl(pub String);

impl Inner {
    /// Asks `provider`, mounted at `route`, for the page that answers the request of `parts`, whose path brings
    /// `params`, in the request's `session`. It is the current request meanwhile, and its panic is caught as a page's.
    pub(super) async fn provide<'r>(
        self: &'r Arc<Self>,
        provider: &dyn ProviderHandler,
        (route, params): (&Route, Vec<(String, String)>),
        parts: &Parts,
        session: &Arc<SessionCell>,
        (language, locale): (&Language, &Language),
        texts: &Arc<Texts>,
    ) -> Result<Provided<'r>, Failure> {
        if !matches!(parts.method, Method::GET | Method::HEAD) {
            return Err(Failure::method_not_allowed("GET, HEAD"));
        }
        let asked = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes());
        if asked.into_owned().any(|(name, _)| name == RESOURCE_PARAM) {
            let error = "a page provider has no component, so no component's resource";
            return Err(Error::new(ErrorKind::NotFound, error).into());
        }
        // The application may choose by anything of the request, so no cache shares the answer (#1381).
        session.mark_read();
        // A version or an event of the URL is of a page mounted here before: the page is chosen anew.
        let written = routes::base_url(&parts.uri);
        let mut parts = parts.clone();
        parts.uri = parse(&written)?;
        let query: Vec<(String, String)> = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
        let answering = answering(route, &parts);
        let ajax = parts.headers.get(AJAX_HEADER).is_some_and(|value| value == "1");
        let url_language = parts.extensions.get::<prefix::UrlLanguage>().map(|url| url.0.clone());
        let exchange = Exchange {
            base: self.routes.page_url(route, written.clone())?,
            parts,
            session: Arc::clone(session),
            ajax,
            language: language.clone(),
            locale: locale.clone(),
            texts: Arc::clone(texts),
            resource: false,
            instance: None,
            unsaved: Mutex::new(None),
            remade: Mutex::new(None),
            restarted: AtomicBool::new(false),
            detached: Mutex::new(None),
            tab: OnceLock::new(),
            tracked: None,
            started: None,
            prefix: url_language.map(prefix::UrlPrefix::new),
            base_path: self.base.clone(),
            asked_at: None,
        };
        let scope = Scope::new(Arc::clone(self), exchange, Some(answering));
        let exchange = &scope.exchange;
        let url = exchange.page_url();
        let going = Mutex::new(None);
        let chosen = async {
            let cx = PageContext::new(exchange, &self.routes, None, None).showing(Going {
                to: &going,
                page_url: &url,
                base: exchange.base_path.as_ref(),
                route,
                itself: Some(&written),
                asked_at: None,
            });
            provider.page(route, params, &query, &cx).await
        };
        let caught = panics::catch(chosen, self.forward_panics);
        let page = match current::scoped(Some(Arc::clone(&scope)), caught).await {
            Ok(page) => page?,
            Err(panic) => return Err(Failure::panicked(scope.answering.as_ref(), &panic)),
        };
        if let Some(elsewhere) = sent(&going) {
            return Ok(Provided::Answered(self.redirect(exchange, &elsewhere)?));
        }
        let (route, params, own) = self.routes.provided(page)?;
        // The page chosen may have to come over HTTPS where the provider's path did not say (#184): the browser asks
        // there again, with the session's cookie.
        if let Some(guard) = &self.https
            && let Some(OverHttps(false)) = exchange.parts.extensions.get::<OverHttps>()
            && guard.requires(Some(route.type_id()))
        {
            session.lock().set_unstarted(true);
            return Ok(Provided::Answered(guard.refuse(&exchange.parts.method, &parse(&url)?)));
        }
        Ok(Provided::Page(route, params, own, AskedAt { written, url }))
    }
}

/// `url`, one Bails wrote, as a request's.
pub(super) fn parse(url: &str) -> Result<http::Uri> {
    url.parse()
        .map_err(|error| Error::internal(format!("a page's URL, `{url}`, is no URL"), error))
}

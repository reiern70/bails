//! The pages the application answers with when a request fails, which an application can replace.

use std::sync::Arc;

use http::header::{ACCEPT, ALLOW, RETRY_AFTER, SET_COOKIE};
use http::request::Parts;
use http::uri::PathAndQuery;
use http::{HeaderName, HeaderValue, Method, Response, StatusCode, Uri};
use serde::{Deserialize, Serialize};

use super::{Asks, Exchange, Failure, Inner, answering, base, html_response, panics, prefix, push, routes, security};
use crate::ajax::{ERROR_PAGE_HEADER, ERROR_PATH};
use crate::current::{self, Scope};
use crate::headers::{AnsweredPages, CspNonce};
use crate::session::SessionCell;
use crate::{Body, Error, ErrorKind, HtmlWriter, Mode, Result};

/// Writes the pages the application answers with when a request fails: not found, page expired, not allowed and
/// internal errors. Set with [`AppBuilder::error_pages`](crate::AppBuilder::error_pages); [`DefaultErrorPages`]
/// otherwise.
///
/// A closure `Fn(&ErrorPage<'_>) -> String` is one too, and can hand the pages it does not replace to
/// [`DefaultErrorPages`].
pub trait ErrorPages: Send + Sync + 'static {
    /// The whole HTML document for `page`.
    fn render(&self, page: &ErrorPage<'_>) -> String;
}

impl<F> ErrorPages for F
where
    F: Fn(&ErrorPage<'_>) -> String + Send + Sync + 'static,
{
    fn render(&self, page: &ErrorPage<'_>) -> String {
        self(page)
    }
}

/// What failed, for an [`ErrorPages`].
#[derive(Clone, Copy, Debug)]
pub struct ErrorPage<'a> {
    pub(crate) status: StatusCode,
    pub(crate) kind: ErrorKind,
    pub(crate) details: Option<&'a str>,
    pub(crate) restart: Option<&'a str>,
    pub(crate) home: Option<&'a str>,
    pub(crate) nonce: Option<&'a str>,
}

impl<'a> ErrorPage<'a> {
    /// The status of the answer: 404, 410 for an expired page, 403, 400, 405, 408, 413, 415, 503 or 500.
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// What went wrong.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The error and its causes, for the developer; only in [`Mode::Development`](crate::Mode::Development). Text, which
    /// the page escapes as any text: the message of a panic (#156) may hold what a user typed.
    pub fn details(&self) -> Option<&'a str> {
        self.details
    }

    /// For an expired page: the page's bookmarkable URL, where it starts again.
    pub fn restart_url(&self) -> Option<&'a str> {
        self.restart
    }

    /// The URL of the application's [home page](crate::AppBuilder::home) (#184), where a user goes from any error;
    /// `None` when the application has none.
    pub fn home_url(&self) -> Option<&'a str> {
        self.home
    }

    /// The nonce of the answer's `Content-Security-Policy` (#183), which an error page's own `<script>` and `<style>`
    /// elements carry, `nonce="…"`, to run under the policy; none when the application sends no policy. Style sheets
    /// and scripts of the application's own origin need none.
    pub fn nonce(&self) -> Option<&'a str> {
        self.nonce
    }
}

/// What the client shows when an Ajax request fails (#1138), set with
/// [`AppBuilder::ajax_errors`](crate::AppBuilder::ajax_errors). The failure handlers of the call and the event
/// `bails:error` hear of it first, and a listener that cancels the event shows its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AjaxErrors {
    /// A message on the page, which stays.
    #[default]
    Message,
    /// The application's error page, with the error's status, as for a request without Ajax. A request that got no
    /// answer shows the message.
    Page,
}

/// The most bytes of an error's details in the URL of its page, which only development writes.
const MAX_DETAILS: usize = 2000;

/// `text`, cut at a character within `limit` bytes.
pub(super) fn up_to(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The parameter of [`ERROR_PATH`] that holds the sealed error.
const ERROR_PARAM: &str = "e";

/// The kinds of errors, by what a [`SealedError`] writes for each: a new one goes at the end.
const KINDS: [ErrorKind; 9] = [
    ErrorKind::NotFound,
    ErrorKind::BadRequest,
    ErrorKind::Forbidden,
    ErrorKind::Expired,
    ErrorKind::Internal,
    ErrorKind::TooLarge,
    ErrorKind::TimedOut,
    ErrorKind::Unsupported,
    ErrorKind::Unavailable,
];

/// The error of a failed Ajax request, in the URL of its page (#1138).
#[derive(Serialize, Deserialize)]
struct SealedError<'a> {
    status: u16,
    kind: u8,
    #[serde(borrow)]
    details: Option<&'a str>,
    /// The language the request's path began with (#184).
    language: Option<String>,
    /// The mount of the page the request reached, whose policy the error's page follows (#1592).
    page: Option<u64>,
}

/// The error a mounted page shows (#1029), in the extensions of the request the page is made for.
#[derive(Clone, Debug)]
pub(crate) struct ShownError {
    status: StatusCode,
    kind: ErrorKind,
    details: Option<String>,
    restart: Option<String>,
    home: Option<String>,
}

impl ShownError {
    /// The error of the request of `parts`; none unless the request is made for an error.
    pub(crate) fn of(parts: &Parts) -> Option<ErrorPage<'_>> {
        let shown = parts.extensions.get::<Self>()?;
        Some(shown.page(parts.extensions.get::<CspNonce>().map(CspNonce::value)))
    }

    fn page<'a>(&'a self, nonce: Option<&'a str>) -> ErrorPage<'a> {
        ErrorPage {
            status: self.status,
            kind: self.kind,
            details: self.details.as_deref(),
            restart: self.restart.as_deref(),
            home: self.home.as_deref(),
            nonce,
        }
    }
}

impl Inner {
    /// Gives `response`, the answer to a failed Ajax request, the URL of the error's page (#1138), when the application
    /// shows one.
    pub(super) fn with_error_page(
        &self,
        response: &mut Response<Body>,
        kind: ErrorKind,
        details: &str,
        language: Option<&prefix::UrlLanguage>,
        page: Option<routes::MountId>,
    ) {
        if self.ajax_errors != AjaxErrors::Page {
            return;
        }
        let error = SealedError {
            status: response.status().as_u16(),
            kind: KINDS.iter().position(|known| *known == kind).unwrap_or_default() as u8,
            details: (self.mode == Mode::Development).then(|| up_to(details, MAX_DETAILS)),
            language: language.map(|language| language.0.to_string()),
            page: page.map(|page| page.0),
        };
        let payload = postcard::to_allocvec(&error).expect("an error is written in memory");
        let url = format!(
            "{}?{ERROR_PARAM}={}",
            base::join(self.base.as_ref(), ERROR_PATH),
            security::seal_error(&self.secret, &payload)
        );
        response.headers_mut().insert(
            HeaderName::from_static(ERROR_PAGE_HEADER),
            HeaderValue::try_from(url).expect("the URL is ASCII"),
        );
    }

    /// Answers [`ERROR_PATH`] (#1138): the error page of the failed Ajax request whose error the URL holds, sealed, with
    /// its status; a `404` for any other URL.
    pub(super) async fn asked_error(self: &Arc<Self>, parts: &Parts) -> Response<Body> {
        if !matches!(parts.method, Method::GET | Method::HEAD) {
            let mut response = push::plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            response
                .headers_mut()
                .insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
            return response;
        }
        let sealed = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .find(|(name, _)| name == ERROR_PARAM)
            .and_then(|(_, sealed)| security::open_error(&self.secret, &sealed));
        let error = sealed.as_deref().and_then(|payload| {
            let error: SealedError<'_> = postcard::from_bytes(payload).ok()?;
            let kind = *KINDS.get(usize::from(error.kind))?;
            Some((StatusCode::from_u16(error.status).ok()?, kind, error))
        });
        let Some((status, kind, error)) = error else {
            let error = Error::new(ErrorKind::NotFound, "the URL holds no error of this application");
            return self.refused(&Asks::of_parts(parts), parts, error);
        };
        if let Some(page) = error.page
            && let Some(pages) = parts.extensions.get::<AnsweredPages>()
        {
            pages.reach(routes::MountId(page));
        }
        let shown = ShownError {
            status,
            kind,
            details: error.details.map(str::to_owned),
            restart: None,
            home: self.error_home(),
        };
        let plain = html_response(
            status,
            self.error_page(&shown.page(parts.extensions.get::<CspNonce>().map(CspNonce::value))),
        );
        if !self.mounted_error_pages.contains_key(&kind) {
            return plain;
        }
        let mut parts = parts.clone();
        if let Some(language) = error.language.as_deref().and_then(crate::Language::parse) {
            parts.extensions.insert(prefix::UrlLanguage(language));
        }
        Box::pin(self.show_error(&parts, shown, plain)).await
    }

    /// The error of `failure` for the application's mounted page of its kind (#1029): none without one, and for a
    /// request that shows no page. A browser sends another site's post without the session's cookie, so a page for it
    /// would give the visitor a new session in place of theirs.
    pub(super) fn shown_error(&self, exchange: &Exchange, failure: &Failure) -> Option<ShownError> {
        let kind = failure.error.kind();
        let parts = &exchange.parts;
        if exchange.ajax
            || !self.mounted_error_pages.contains_key(&kind)
            || (parts.headers.contains_key(ACCEPT) && !super::accepts_html(&parts.headers))
            || (!matches!(parts.method, Method::GET | Method::HEAD) && !security::is_same_origin(parts, &self.origins))
        {
            return None;
        }
        Some(ShownError {
            status: failure.status,
            kind,
            details: (self.mode == Mode::Development).then(|| super::describe(&failure.error)),
            restart: (kind == ErrorKind::Expired && !exchange.resource).then(|| exchange.page_url()),
            home: self.error_home(),
        })
    }

    /// The answer to the failed request of `parts`: the application's mounted page for `shown` (#1029), or `plain`, the
    /// answer without it, when the page fails or sends the browser elsewhere.
    pub(super) async fn show_error(
        self: &Arc<Self>,
        parts: &Parts,
        shown: ShownError,
        mut plain: Response<Body>,
    ) -> Response<Body> {
        let status = shown.status;
        // The session could not be written, which failed the request anew.
        if plain.status() != status {
            return plain;
        }
        let made = panics::catch(self.mounted_error_page(parts, shown), self.forward_panics).await;
        let mut response = match made {
            Ok(Ok(response)) if response.status() == StatusCode::OK => response,
            Ok(Ok(response)) => {
                tracing::error!(
                    status = %response.status(),
                    "the page for an error answered no page, so the plain error page was answered"
                );
                return plain;
            }
            Ok(Err(error)) => {
                tracing::error!(
                    "the page for an error failed, so the plain error page was answered: {}",
                    super::describe(&error)
                );
                return plain;
            }
            Err(panic) => {
                tracing::error!(
                    location = panic.location.as_deref(),
                    backtrace = panic.backtrace.as_deref(),
                    "the page for an error panicked, so the plain error page was answered: {}",
                    panic.message
                );
                return plain;
            }
        };
        *response.status_mut() = status;
        for name in [ALLOW, RETRY_AFTER] {
            if let Some(value) = plain.headers_mut().remove(&name) {
                response.headers_mut().insert(name, value);
            }
        }
        // The failed request's cookies come first, so the page's win.
        let own: Vec<_> = response.headers().get_all(SET_COOKIE).iter().cloned().collect();
        response.headers_mut().remove(SET_COOKIE);
        for cookie in plain.headers().get_all(SET_COOKIE).iter().cloned().chain(own) {
            response.headers_mut().append(SET_COOKIE, cookie);
        }
        response
    }

    /// A fresh visit to the application's page for `shown`, by a request of its own with the headers of the failed one,
    /// `parts`: it reads the session anew, so nothing the failed request did to it is kept.
    async fn mounted_error_page(self: &Arc<Self>, parts: &Parts, shown: ShownError) -> Result<Response<Body>> {
        let (route, url) = self.routes.page_at(&self.mounted_error_pages[&shown.kind]);
        let mut parts = parts.clone();
        parts.method = Method::GET;
        let mut uri = parts.uri.into_parts();
        uri.path_and_query = Some(
            url.parse::<PathAndQuery>()
                .map_err(|error| Error::internal(format!("an error page's URL, `{url}`, is no URL"), error))?,
        );
        parts.uri = Uri::from_parts(uri).map_err(|error| Error::internal("cannot write an error page's URL", error))?;
        parts.extensions.insert(shown);
        let (_, path) = self
            .routes
            .find(parts.uri.path())
            .ok_or_else(|| Error::new(ErrorKind::Internal, "an error page is not mounted"))?;
        let query: Vec<(String, String)> = form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();

        let (session, opened) = self.sessions.open(&parts.headers).await;
        opened?;
        let texts = self.texts.current(self.development_poll());
        let (language, locale, cookies) = self.language_and_cookies(&parts, &session, &texts);
        let url_language = parts.extensions.get::<prefix::UrlLanguage>().map(|url| url.0.clone());
        let answering = answering(route, &parts);
        let exchange = Exchange {
            base: self.routes.page_url(route, routes::base_url(&parts.uri))?,
            parts,
            session: Arc::new(SessionCell::new(session).keyed(self.secret, true).answering(cookies)),
            ajax: false,
            language,
            locale,
            texts,
            resource: false,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            remade: std::sync::Mutex::new(None),
            restarted: std::sync::atomic::AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: url_language.map(prefix::UrlPrefix::new),
            base_path: self.base.clone(),
            asked_at: None,
        };
        let scope = Scope::new(Arc::clone(self), exchange, Some(answering));
        let answered = async {
            let exchange = &scope.exchange;
            let response = match &route.target {
                routes::Target::Page(page) => page.fresh(self, route, exchange, path, &query, false).await?,
                routes::Target::Resource(_) | routes::Target::Provider(_) => {
                    return Err(Error::new(ErrorKind::Internal, "an error page is no page"));
                }
            };
            if response.status() != StatusCode::OK {
                return Ok(response);
            }
            if let Some(pages) = exchange.parts.extensions.get::<AnsweredPages>() {
                pages.show_error(route.mount_id());
            }
            Ok(self.finish(exchange, response, true).await)
        };
        current::scoped(Some(Arc::clone(&scope)), answered).await
    }
}

/// Plain error pages, in English, that show the details in [`Mode::Development`](crate::Mode::Development).
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultErrorPages;

impl ErrorPages for DefaultErrorPages {
    fn render(&self, page: &ErrorPage<'_>) -> String {
        let (title, text) = match (page.status, page.kind) {
            (StatusCode::METHOD_NOT_ALLOWED, _) => ("Method not allowed", "This address does not take such requests."),
            (StatusCode::PAYLOAD_TOO_LARGE, _) => ("Request too large", "The request was larger than allowed."),
            (_, ErrorKind::TimedOut) => ("Request too slow", "The request stopped coming before it ended."),
            (_, ErrorKind::Unsupported) => ("Request not taken", "This address does not take such content."),
            (_, ErrorKind::NotFound) => ("Page not found", "There is no page at this address."),
            (_, ErrorKind::Expired) => (
                "Page expired",
                "This page was left open too long, or the server was restarted, so its last changes are gone.",
            ),
            (_, ErrorKind::Forbidden) => ("Not allowed", "This request is not allowed."),
            (_, ErrorKind::BadRequest) => ("Bad request", "The request could not be understood."),
            (_, ErrorKind::Unavailable) => ("Try again soon", "The server cannot take this request now."),
            _ => (
                "Something went wrong",
                "The page could not be shown. Please try again later.",
            ),
        };
        let mut out = HtmlWriter::new();
        out.markup("<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>");
        out.text(title);
        out.markup("</title></head>\n<body>\n<h1>");
        out.text(title);
        out.markup("</h1>\n<p>");
        out.text(text);
        out.markup("</p>\n");
        if let Some(restart) = page.restart {
            out.markup("<p><a");
            out.attribute("href", restart);
            out.markup(">Start the page again</a></p>\n");
        }
        if let Some(home) = page.home {
            out.markup("<p><a");
            out.attribute("href", home);
            out.markup(">Go to the home page</a></p>\n");
        }
        if let Some(details) = page.details {
            out.markup("<pre>");
            out.text(details);
            out.markup("</pre>\n");
        }
        out.markup("</body>\n</html>\n");
        out.into_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(status: StatusCode, kind: ErrorKind) -> ErrorPage<'static> {
        ErrorPage {
            status,
            kind,
            details: None,
            restart: None,
            home: None,
            nonce: None,
        }
    }

    #[test]
    fn the_default_pages_name_what_failed() {
        for (status, kind, title) in [
            (StatusCode::NOT_FOUND, ErrorKind::NotFound, "Page not found"),
            (StatusCode::GONE, ErrorKind::Expired, "Page expired"),
            (StatusCode::FORBIDDEN, ErrorKind::Forbidden, "Not allowed"),
            (StatusCode::BAD_REQUEST, ErrorKind::BadRequest, "Bad request"),
            (
                StatusCode::METHOD_NOT_ALLOWED,
                ErrorKind::BadRequest,
                "Method not allowed",
            ),
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorKind::Internal,
                "Something went wrong",
            ),
            (StatusCode::PAYLOAD_TOO_LARGE, ErrorKind::TooLarge, "Request too large"),
            (StatusCode::REQUEST_TIMEOUT, ErrorKind::TimedOut, "Request too slow"),
            (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                ErrorKind::Unsupported,
                "Request not taken",
            ),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorKind::Unavailable,
                "Try again soon",
            ),
        ] {
            let html = DefaultErrorPages.render(&page(status, kind));
            assert!(html.contains(&format!("<h1>{title}</h1>")), "{html}");
        }
    }

    #[test]
    fn an_expired_page_links_to_its_start_and_details_are_escaped() {
        let page = ErrorPage {
            details: Some("<b>no state</b>"),
            restart: Some("/search?q=a&page=2"),
            ..page(StatusCode::GONE, ErrorKind::Expired)
        };

        let html = DefaultErrorPages.render(&page);

        assert!(
            html.contains("<a href=\"/search?q=a&amp;page=2\">Start the page again</a>"),
            "{html}"
        );
        assert!(html.contains("<pre>&lt;b&gt;no state&lt;/b&gt;</pre>"), "{html}");
    }

    #[test]
    fn every_page_links_to_the_home_page_when_there_is_one() {
        for (status, kind) in [
            (StatusCode::NOT_FOUND, ErrorKind::NotFound),
            (StatusCode::GONE, ErrorKind::Expired),
            (StatusCode::FORBIDDEN, ErrorKind::Forbidden),
            (StatusCode::INTERNAL_SERVER_ERROR, ErrorKind::Internal),
        ] {
            let without = DefaultErrorPages.render(&page(status, kind));
            assert!(!without.contains("home page"), "{without}");

            let html = DefaultErrorPages.render(&ErrorPage {
                home: Some("/start?from=\"x\""),
                ..page(status, kind)
            });
            assert!(
                html.contains("<a href=\"/start?from=&quot;x&quot;\">Go to the home page</a>"),
                "{html}"
            );
        }
    }

    #[test]
    fn a_closure_is_an_error_page_writer() {
        let pages = |page: &ErrorPage<'_>| match page.kind() {
            ErrorKind::NotFound => "<h1>Lost?</h1>".to_owned(),
            _ => DefaultErrorPages.render(page),
        };

        assert_eq!(
            pages.render(&page(StatusCode::NOT_FOUND, ErrorKind::NotFound)),
            "<h1>Lost?</h1>"
        );
        assert!(
            pages
                .render(&page(StatusCode::FORBIDDEN, ErrorKind::Forbidden))
                .contains("Not allowed")
        );
    }

    #[test]
    fn a_sealed_error_reads_as_it_was() {
        let error = SealedError {
            status: 503,
            kind: 2,
            details: Some("the database is away"),
            language: Some("es".into()),
            page: Some(42),
        };
        let written = postcard::to_allocvec(&error).unwrap();
        let kept = crate::fixtures::kept("ajax-error-2.bin", &written);
        assert_eq!(
            written, kept,
            "a change to the error needs a new `ERROR_AAD`, and a fixture of its own"
        );
    }
}

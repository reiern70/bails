//! The pages the application answers with when a request fails, which an application can replace.

use std::sync::Arc;

use http::header::{ACCEPT, ALLOW, RETRY_AFTER, SET_COOKIE};
use http::request::Parts;
use http::uri::PathAndQuery;
use http::{Method, Response, StatusCode, Uri};

use super::{Exchange, Failure, Inner, answering, panics, prefix, routes, security};
use crate::current::{self, Scope};
use crate::headers::CspNonce;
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
        Some(ErrorPage {
            status: shown.status,
            kind: shown.kind,
            details: shown.details.as_deref(),
            restart: shown.restart.as_deref(),
            home: shown.home.as_deref(),
            nonce: parts.extensions.get::<CspNonce>().map(CspNonce::value),
        })
    }
}

impl Inner {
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
            base: self.routes.listened(route, routes::base_url(&parts.uri))?,
            parts,
            session: Arc::new(SessionCell::new(session).keyed(self.secret, true).answering(cookies)),
            ajax: false,
            language,
            locale,
            texts,
            resource: false,
            instance: None,
            unsaved: std::sync::Mutex::new(None),
            restarted: std::sync::atomic::AtomicBool::new(false),
            detached: std::sync::Mutex::new(None),
            tab: std::sync::OnceLock::new(),
            tracked: None,
            started: None,
            prefix: url_language.map(prefix::UrlPrefix::new),
            base_path: self.base.clone(),
        };
        let scope = Scope::new(Arc::clone(self), exchange, Some(answering));
        let answered = async {
            let exchange = &scope.exchange;
            let response = match &route.target {
                routes::Target::Page(page) => page.fresh(self, route, exchange, path, &query, false).await?,
                routes::Target::Resource(_) => {
                    return Err(Error::new(ErrorKind::Internal, "an error page is a resource"));
                }
            };
            if response.status() != StatusCode::OK {
                return Ok(response);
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
}

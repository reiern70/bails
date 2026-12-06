//! The pages the application answers with when a request fails, which an application can replace.

use http::StatusCode;

use crate::{ErrorKind, HtmlWriter};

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

//! The error pages, as Advanced Widgets' demo has them.

use antilia_widgets::Theme;
use bails::html::HtmlWriter;
use bails::{ErrorKind, ErrorPage, ErrorPages, current};

use crate::style;

pub struct ShowcaseErrors;

/// The keys of an error's title and message, and their English.
fn texts_of(page: &ErrorPage<'_>) -> (&'static str, &'static str, &'static str, &'static str) {
    match (page.status().as_u16(), page.kind()) {
        (404, _) | (_, ErrorKind::NotFound) => (
            "error-not-found",
            "error-not-found-message",
            "Page not found",
            "No page is at this address: the link may be wrong, or the page may have moved.",
        ),
        (_, ErrorKind::Expired) => (
            "error-expired",
            "error-expired-message",
            "This page has expired",
            "The server no longer keeps this page: it keeps a page for a while after its last request. Open it \
             again from the home page.",
        ),
        (_, ErrorKind::Forbidden) => (
            "error-forbidden",
            "error-forbidden-message",
            "Not allowed",
            "This request is not allowed.",
        ),
        _ => (
            "error-internal",
            "error-internal-message",
            "Something went wrong",
            "The page failed on the server, which noted what happened. Try again, or start from the home page.",
        ),
    }
}

fn text(key: &str, default: &str) -> String {
    current::request()
        .and_then(|request| request.text(key).ok())
        .unwrap_or_else(|| default.to_owned())
}

impl ErrorPages for ShowcaseErrors {
    fn render(&self, page: &ErrorPage<'_>) -> String {
        let (title_key, message_key, title, message) = texts_of(page);
        let title = text(title_key, title);
        let message = text(message_key, message);
        let brand = text("brand", "Bails Widgets (BW)");
        let home = text("error-home", "Back to the demos");
        let language = current::request().map_or_else(|| "en".to_owned(), |request| request.language().to_string());

        let mut out = HtmlWriter::new();
        out.markup("<!DOCTYPE html>\n<html");
        out.attribute("lang", &language);
        out.attribute("class", &Theme::BROWSER.classes());
        out.markup(
            "><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
        );
        out.markup("<link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\"><title>");
        out.text(&format!("{title} · {brand}"));
        out.markup("</title>");
        for sheet in Theme::styles().into_iter().chain([&style::BASE]) {
            out.markup("<link rel=\"stylesheet\"");
            out.attribute("href", sheet.url());
            out.markup(">");
        }
        out.markup("</head><body><header class=\"topbar\"><div class=\"container topbar__inner\"><a class=\"brand\"");
        out.attribute("href", page.home_url().unwrap_or("/"));
        out.markup("><span>");
        out.text(&brand);
        out.markup("</span></a></div></header>");
        out.markup("<main class=\"container register\"><div class=\"register__card register__card--done\"><h1>");
        out.text(&title);
        out.markup("</h1><p>");
        out.text(&message);
        out.markup("</p>");
        if let Some(restart) = page.restart_url() {
            out.markup("<p><a");
            out.attribute("href", restart);
            out.markup(">");
            out.text(&text("error-restart", "Open the page again"));
            out.markup("</a></p>");
        }
        out.markup("<p><a");
        out.attribute("href", page.home_url().unwrap_or("/"));
        out.markup(">");
        out.text(&home);
        out.markup("</a></p>");
        if let Some(details) = page.details() {
            out.markup("<pre>");
            out.text(details);
            out.markup("</pre>");
        }
        out.markup("</div></main></body></html>\n");
        out.into_string()
    }
}

//! The language in the first segment of a URL's path (#184), with
//! [`AppBuilder::language_prefix`](crate::AppBuilder::language_prefix): `/es/orders/7` is the page at `/orders/7`, in
//! Spanish.

use std::sync::{Mutex, PoisonError};

use http::Uri;
use http::request::Parts;

use crate::Language;
use crate::app::routes::is_bails_path;

/// The language a request's path began with, in its extensions once the prefix is taken off its path.
#[derive(Clone, Debug)]
pub(crate) struct UrlLanguage(pub(crate) Language);

/// The language of the URLs a request writes, when it came with one in its path: the one it came with, or the one its
/// event chose since.
#[derive(Debug)]
pub(crate) struct UrlPrefix(Mutex<Language>);

impl UrlPrefix {
    pub(crate) fn new(language: Language) -> Self {
        Self(Mutex::new(language))
    }

    /// The language the URLs are written with now.
    pub(crate) fn language(&self) -> Language {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Writes the URLs with `language` from now on.
    pub(crate) fn set(&self, language: Language) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = language;
    }

    /// `url`, a path with its query that Bails wrote, with the language in front of its path: `/es/orders/7`, and
    /// `/es/` for `/`. A URL that is not a path of the application's, another site's or Bails' own, stays as it is.
    pub(crate) fn add(&self, url: &str) -> String {
        if !url.starts_with('/') || url.starts_with("//") || is_bails_path(url) {
            return url.to_owned();
        }
        format!("/{}{url}", self.language())
    }
}

/// The language `path` begins with, one of `languages` exactly as it writes it, and the path without it: `/es/orders`
/// gives `es` and `/orders`, and `/es` gives `es` and `/`. `None` when its first segment names none of them, when the
/// rest is one of Bails' own paths, which are never written with a language, or when it begins with an empty segment,
/// which would make it look like another site's URL, `//other.example/`.
pub(crate) fn strip<'l>(path: &str, mut languages: impl Iterator<Item = &'l Language>) -> Option<(Language, String)> {
    let rest = path.strip_prefix('/')?;
    let (first, rest) = match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, "/"),
    };
    if first.is_empty() || rest.starts_with("//") || is_bails_path(rest) {
        return None;
    }
    let language = languages.find(|language| language.to_string() == first)?;
    Some((language.clone(), rest.to_owned()))
}

/// `uri` with `path` in place of its path, and its query kept.
pub(crate) fn with_path(uri: &Uri, path: &str) -> Uri {
    let path_and_query = match uri.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    };
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = path_and_query.parse().ok();
    Uri::from_parts(parts).unwrap_or_else(|_| uri.clone())
}

/// Whether the request of `parts` is the browser's navigation from the application's own pages, or one the user made,
/// typing or choosing a bookmark: a `GET` or a `HEAD` whose `Sec-Fetch-Site` is `same-origin` or `none`. Only such a
/// request keeps the language of its path as the user's choice, so a link of another site cannot change it.
pub(crate) fn is_own_navigation(parts: &Parts, ajax: bool) -> bool {
    !ajax
        && matches!(parts.method, http::Method::GET | http::Method::HEAD)
        && parts
            .headers
            .get("sec-fetch-site")
            .is_some_and(|site| site == "same-origin" || site == "none")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn languages() -> Vec<Language> {
        ["en", "es", "pt-BR"]
            .iter()
            .map(|tag| Language::parse(tag).unwrap())
            .collect()
    }

    fn stripped(path: &str) -> Option<(String, String)> {
        let languages = languages();
        strip(path, languages.iter()).map(|(language, rest)| (language.to_string(), rest))
    }

    #[test]
    fn a_path_loses_the_language_it_begins_with() {
        let pair = |language: &str, rest: &str| Some((language.to_owned(), rest.to_owned()));
        assert_eq!(stripped("/es/orders/7"), pair("es", "/orders/7"));
        assert_eq!(stripped("/es"), pair("es", "/"));
        assert_eq!(stripped("/es/"), pair("es", "/"));
        assert_eq!(stripped("/pt-BR/orders"), pair("pt-BR", "/orders"));
        // Only the application's languages, as they are written.
        assert_eq!(stripped("/fr/orders"), None);
        assert_eq!(stripped("/ES/orders"), None);
        assert_eq!(stripped("/pt-br/orders"), None);
        assert_eq!(stripped("/espresso"), None);
        assert_eq!(stripped("/"), None);
        assert_eq!(stripped("//es/orders"), None);
        // Nor a rest that would look like another site's URL.
        assert_eq!(stripped("/es//other.example/x"), None);
        assert_eq!(stripped("/es//"), None);
        // Bails' own paths never carry a language.
        assert_eq!(stripped("/es/_bails/client.js"), None);
        assert_eq!(stripped("/es/_bails"), None);
    }

    #[test]
    fn the_query_stays() {
        let uri: Uri = "/es/orders?s=1.2".parse().unwrap();
        assert_eq!(with_path(&uri, "/orders").to_string(), "/orders?s=1.2");
        let absolute: Uri = "https://app.example/es/orders".parse().unwrap();
        assert_eq!(
            with_path(&absolute, "/orders").to_string(),
            "https://app.example/orders"
        );
    }

    #[test]
    fn the_urls_written_get_the_language() {
        let prefix = UrlPrefix::new(Language::parse("es").unwrap());
        assert_eq!(prefix.add("/orders/7?s=1.2"), "/es/orders/7?s=1.2");
        assert_eq!(prefix.add("/"), "/es/");
        assert_eq!(prefix.add("/_bails/client.js"), "/_bails/client.js");
        assert_eq!(prefix.add("https://other.example/"), "https://other.example/");
        assert_eq!(prefix.add("//other.example/"), "//other.example/");
        prefix.set(Language::parse("pt-BR").unwrap());
        assert_eq!(prefix.add("/orders"), "/pt-BR/orders");
    }
}

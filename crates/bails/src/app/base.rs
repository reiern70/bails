//! The base path an application is served under (#199), [`AppBuilder::base_path`](crate::AppBuilder::base_path):
//! `/shop`, so that the page mounted at `/orders` answers `/shop/orders`, and every URL Bails writes begins with it.

use std::sync::Arc;

use http::Uri;

use crate::ajax::RESOURCES_PATH;
use crate::app::prefix;

/// The most bytes of a base path.
pub(crate) const MAX_BASE_LENGTH: usize = 256;

/// A base path, as [`new`](Self::new) checked it: `/` and segments of ASCII letters, digits, `-` and `_`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BasePath(Arc<str>);

impl BasePath {
    /// `path` as a base path, or what is wrong with it: it starts with `/`, is not `/` alone, has no `/` at its end and
    /// no empty segment, its segments are made of ASCII letters, digits, `-` and `_` only, so it holds no `.` or `..`,
    /// no `%`, no `\`, no `~` and no control or non-ASCII character, it is not Bails' own path, `/_bails`, or below it,
    /// and it has at most [`MAX_BASE_LENGTH`] bytes.
    pub(crate) fn new(path: &str) -> Result<Self, String> {
        if path.len() > MAX_BASE_LENGTH {
            return Err(format!("it is longer than {MAX_BASE_LENGTH} bytes"));
        }
        let Some(rest) = path.strip_prefix('/') else {
            return Err("it does not start with `/`".into());
        };
        if rest.is_empty() {
            return Err("it is the site's root, which an application without a base path answers".into());
        }
        for segment in rest.split('/') {
            if segment.is_empty() {
                return Err("it has an empty segment, or a `/` at its end".into());
            }
            if let Some(wrong) = segment
                .chars()
                .find(|c| !(c.is_ascii_alphanumeric() || *c == '-' || *c == '_'))
            {
                return Err(format!(
                    "its segment `{}` has `{}`: a segment is made of ASCII letters, digits, `-` and `_`",
                    segment.escape_debug(),
                    wrong.escape_debug()
                ));
            }
        }
        if rest.split('/').next() == Some(RESOURCES_PATH.trim_matches('/')) {
            return Err(format!("the paths under `{RESOURCES_PATH}` are Bails' own"));
        }
        Ok(Self(Arc::from(path)))
    }

    /// The base path: `/shop`.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The path within the application of `path`, a request's path: `/` for `/shop` and `/shop/`, `/orders` for
    /// `/shop/orders`; `None` when `path` is not the base path or below it, as `/`, `/shopping`, `/shop%2Forders` or
    /// `/SHOP`. The comparison is of the path's bytes as the request wrote them, percent-encoded or not.
    pub(crate) fn strip<'p>(&self, path: &'p str) -> Option<&'p str> {
        let rest = path.strip_prefix(&*self.0)?;
        if rest.is_empty() {
            Some("/")
        } else if rest.starts_with('/') {
            Some(rest)
        } else {
            None
        }
    }

    /// `uri` with the path within the application in place of its path, its query kept; `None` when its path is not
    /// below the base path (see [`strip`](Self::strip)).
    pub(crate) fn strip_uri(&self, uri: &Uri) -> Option<Uri> {
        let path = self.strip(uri.path())?;
        Some(prefix::with_path(uri, path))
    }

    /// `url`, a URL Bails wrote as a path of the application with its query, with the base path in front:
    /// `/shop/orders?tab=2`, and `/shop/` for `/`. A URL that is not such a path, another site's (`https://…`,
    /// `//…`) or a relative one, stays as it is.
    pub(crate) fn join(&self, url: &str) -> String {
        if !url.starts_with('/') || url.starts_with("//") {
            return url.to_owned();
        }
        format!("{}{url}", self.0)
    }

    /// Whether `url`, a path with its query, is the base path or below it: what an intercept's destination (#270) must
    /// be, so the sign-in page never sends the browser on to another application of the site.
    pub(crate) fn contains(&self, url: &str) -> bool {
        let path = url.split_once('?').map_or(url, |(path, _)| path);
        self.strip(path).is_some()
    }

    /// What the names of the session's cookies end with, after a `.`, so each application of a host has its own:
    /// `shop`, and `shop.admin` for `/shop/admin`. A `.` is in no segment, so two base paths never share it.
    pub(crate) fn cookie_suffix(&self) -> String {
        self.0[1..].replace('/', ".")
    }

    /// `path`, the path of a cookie the application set, a path of the application's, as the browser is to take it:
    /// the base path for `/`, and below it otherwise: `/shop/orders` for `/orders`.
    pub(crate) fn cookie_path(&self, path: &str) -> String {
        if path == "/" {
            self.0.to_string()
        } else {
            format!("{}{path}", self.0)
        }
    }
}

/// `url` with `base` in front, as [`BasePath::join`] writes it; itself without a base path.
pub(crate) fn join(base: Option<&BasePath>, url: &str) -> String {
    match base {
        Some(base) => base.join(url),
        None => url.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(path: &str) -> BasePath {
        BasePath::new(path).unwrap()
    }

    #[test]
    fn a_base_path_is_checked() {
        for path in [
            "/shop",
            "/shop/admin",
            "/a-b_C9",
            "/x",
            "/_bailsx",
            &format!("/{}", "a".repeat(255)),
        ] {
            assert_eq!(BasePath::new(path).unwrap().as_str(), path);
        }
        let wrong = [
            "",
            "/",
            "shop",
            "/shop/",
            "//shop",
            "/shop//admin",
            "/./shop",
            "/shop/.",
            "/shop/..",
            "/../shop",
            "/shop.admin",
            "/shop~",
            "/sh%6Fp",
            "/shop%2Fx",
            "/shop\\x",
            "/shop x",
            "/shop?x",
            "/shop#x",
            "/shop;x",
            "/shop:x",
            "/shop@x",
            "/caf\u{e9}",
            "/shop\n",
            "/shop\0",
            "/shop\u{7f}",
            "/_bails",
            "/_bails/x",
            "https://evil.example",
        ];
        for path in wrong {
            assert!(BasePath::new(path).is_err(), "{path:?}");
        }
        assert!(BasePath::new(&format!("/{}", "a".repeat(256))).is_err());
        assert!(BasePath::new("/shop/").unwrap_err().contains("empty segment"));
    }

    #[test]
    fn a_path_below_the_base_path_loses_it() {
        let shop = base("/shop");
        assert_eq!(shop.strip("/shop"), Some("/"));
        assert_eq!(shop.strip("/shop/"), Some("/"));
        assert_eq!(shop.strip("/shop/orders/7"), Some("/orders/7"));
        assert_eq!(shop.strip("/shop/_bails/push"), Some("/_bails/push"));
        // What follows the base path is the application's, as it is written: no route of its matches it.
        assert_eq!(shop.strip("/shop//x"), Some("//x"));
        assert_eq!(shop.strip("/shop/../x"), Some("/../x"));
        assert_eq!(shop.strip("/shop/%2e%2e/x"), Some("/%2e%2e/x"));
        // Not below it.
        for path in [
            "/",
            "",
            "/shopping",
            "/shop%2Fx",
            "/shop%2fx",
            "/SHOP",
            "/Shop/x",
            "/x/shop",
            "shop",
            "/sho",
        ] {
            assert_eq!(shop.strip(path), None, "{path}");
        }
        let admin = base("/shop/admin");
        assert_eq!(admin.strip("/shop/admin/x"), Some("/x"));
        assert_eq!(admin.strip("/shop/administration"), None);
        assert_eq!(admin.strip("/shop"), None);
    }

    #[test]
    fn a_uri_keeps_its_query() {
        let shop = base("/shop");
        let uri: Uri = "/shop/orders?s=1.2&e=x".parse().unwrap();
        assert_eq!(shop.strip_uri(&uri).unwrap().to_string(), "/orders?s=1.2&e=x");
        let root: Uri = "/shop?tab=2".parse().unwrap();
        assert_eq!(shop.strip_uri(&root).unwrap().to_string(), "/?tab=2");
        assert!(shop.strip_uri(&"/shopping?x=1".parse().unwrap()).is_none());
    }

    #[test]
    fn a_url_written_gets_the_base_path() {
        let shop = base("/shop");
        assert_eq!(shop.join("/orders/7?s=1.2"), "/shop/orders/7?s=1.2");
        assert_eq!(shop.join("/"), "/shop/");
        assert_eq!(shop.join("/?tab=2"), "/shop/?tab=2");
        assert_eq!(shop.join("/es/orders"), "/shop/es/orders");
        assert_eq!(shop.join("/_bails/client-1.js"), "/shop/_bails/client-1.js");
        assert_eq!(shop.join("https://other.example/"), "https://other.example/");
        assert_eq!(shop.join("//other.example/"), "//other.example/");
        assert_eq!(shop.join("orders"), "orders");
        assert_eq!(shop.join(""), "");
        assert_eq!(join(None, "/orders"), "/orders");
        assert_eq!(join(Some(&shop), "/orders"), "/shop/orders");
    }

    #[test]
    fn a_destination_must_be_below_the_base_path() {
        let shop = base("/shop");
        for url in ["/shop", "/shop/", "/shop/orders?tab=2", "/shop?x=1"] {
            assert!(shop.contains(url), "{url}");
        }
        for url in [
            "/",
            "/shopping",
            "/shopping?x=/shop/",
            "/shop%2Fx",
            "/other/shop/",
            "//shop/x",
        ] {
            assert!(!shop.contains(url), "{url}");
        }
    }

    #[test]
    fn each_base_path_names_its_own_cookies() {
        assert_eq!(base("/shop").cookie_suffix(), "shop");
        assert_eq!(base("/shop/admin").cookie_suffix(), "shop.admin");
        assert_eq!(base("/shop-admin").cookie_suffix(), "shop-admin");
        assert_ne!(base("/shop/admin").cookie_suffix(), base("/shop-admin").cookie_suffix());
        assert_ne!(base("/shop/admin").cookie_suffix(), base("/shop_admin").cookie_suffix());
    }

    #[test]
    fn a_cookie_path_is_below_the_base_path() {
        let shop = base("/shop");
        assert_eq!(shop.cookie_path("/"), "/shop");
        assert_eq!(shop.cookie_path("/orders"), "/shop/orders");
    }
}

//! The JavaScript client (#18), which the application serves itself at `/_bails/client-<hash>.js`, with a hash of its
//! content in the URL, so browsers and proxies keep it until it changes.
//!
//! Its TypeScript sources and tests are in the repository's `client/` folder. The built, minified file is committed as
//! `assets/client.js`, so building Bails needs no Node; the client's tests check that it is the build of the sources.

use std::sync::LazyLock;

use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH, X_CONTENT_TYPE_OPTIONS};
use http::request::Parts;
use http::{HeaderMap, HeaderValue, Method, Response, StatusCode};
use sha2::{Digest, Sha256};

use crate::Body;
use crate::ajax::RESOURCES_PATH;

/// The built client.
const SOURCE: &[u8] = include_bytes!("../../assets/client.js");

/// How long browsers and proxies keep the client: a year, as its URL changes with its content.
const CACHE_FOREVER: &str = "public, max-age=31536000, immutable";

/// The client's URL and entity tag, from a hash of its content.
struct Client {
    url: String,
    etag: String,
}

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    let digest = Sha256::digest(SOURCE);
    let hash: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    Client {
        url: format!("{RESOURCES_PATH}client-{hash}.js"),
        etag: format!("\"{hash}\""),
    }
});

/// The client's URL, `/_bails/client-<hash>.js`.
pub(crate) fn url() -> &'static str {
    &CLIENT.url
}

/// Answers a request under [`RESOURCES_PATH`]: the client at its URL, and "not found" for any other path, such as the
/// URL of another version of the client. It makes no session.
pub(crate) fn answer(parts: &Parts) -> Response<Body> {
    if parts.uri.path() != CLIENT.url {
        return plain(StatusCode::NOT_FOUND, "Not Found");
    }
    if parts.method != Method::GET && parts.method != Method::HEAD {
        let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
        response
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
        return response;
    }
    let mut response = if is_fresh(&parts.headers, &CLIENT.etag) {
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        response
    } else {
        Response::new(Body::from(Bytes::from_static(SOURCE)))
    };
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/javascript; charset=utf-8"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(CACHE_FOREVER));
    headers.insert(ETAG, HeaderValue::from_str(&CLIENT.etag).expect("a hash is ASCII"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// Whether the request's `If-None-Match` names `etag`, so the browser's copy is the current one.
fn is_fresh(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

fn plain(status: StatusCode, text: &'static str) -> Response<Body> {
    let mut response = Response::new(Body::from(text));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_url_holds_a_hash_of_the_content() {
        let url = url();
        let hash = url
            .strip_prefix("/_bails/client-")
            .and_then(|rest| rest.strip_suffix(".js"))
            .unwrap();

        assert_eq!(hash.len(), 16);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()), "{url}");
        assert_eq!(CLIENT.etag, format!("\"{hash}\""));
    }

    #[test]
    fn if_none_match_is_read_as_a_list_of_tags() {
        let fresh = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(IF_NONE_MATCH, HeaderValue::from_str(value).unwrap());
            is_fresh(&headers, "\"abc\"")
        };

        assert!(fresh("\"abc\""));
        assert!(fresh("\"x\", W/\"abc\""));
        assert!(fresh("*"));
        assert!(!fresh("\"abd\""));
        assert!(!is_fresh(&HeaderMap::new(), "\"abc\""));
    }
}

//! The JavaScript client (#18), which the application serves itself at `/_bails/client-<hash>.js`, with a hash of its
//! content in the URL, so browsers and proxies keep it until it changes.
//!
//! Its TypeScript sources and tests are in the repository's `client/` folder. The built, minified file is committed as
//! `assets/client.js`, so building Bails needs no Node; the client's tests check that it is the build of the sources.

use std::sync::LazyLock;

use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use sha2::{Digest, Sha256};

use super::resources::{allow, takes};
use crate::ajax::RESOURCES_PATH;
use crate::{Answer, Body};

/// The built client.
const SOURCE: &[u8] = include_bytes!("../../assets/client.js");

/// The client's URL and entity tag, from a hash of its content.
struct Client {
    url: String,
    hash: String,
}

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    let digest = Sha256::digest(SOURCE);
    let hash: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    Client {
        url: format!("{RESOURCES_PATH}client-{hash}.js"),
        hash,
    }
});

/// The client's URL, `/_bails/client-<hash>.js`.
pub(crate) fn url() -> &'static str {
    &CLIENT.url
}

/// Answers a request under [`RESOURCES_PATH`]: the client at its URL, as a resource whose URL changes with its content
/// (#26), and "not found" for any other path, such as the URL of another version of the client. It makes no session.
pub(crate) fn answer(parts: &Parts) -> Response<Body> {
    if parts.uri.path() != CLIENT.url {
        return plain(StatusCode::NOT_FOUND, "Not Found");
    }
    let methods = &[Method::GET];
    if !takes(methods, &parts.method) {
        let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
        let allow = HeaderValue::from_str(&allow(methods)).expect("the methods are ASCII");
        response.headers_mut().insert(ALLOW, allow);
        return response;
    }
    Answer::bytes("text/javascript; charset=utf-8", Bytes::from_static(SOURCE))
        .etag(CLIENT.hash.as_str())
        .cache_forever()
        .into_response(parts)
        .expect("the client's answer has valid headers")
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
        assert_eq!(CLIENT.hash, hash);
    }
}

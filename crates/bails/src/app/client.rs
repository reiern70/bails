//! The JavaScript client (#18), which the application serves itself at `/_bails/client-<hash>.js`, with a hash of its
//! content in the URL, so browsers and proxies keep it until it changes: an [`Asset`] every application serves.
//!
//! Its TypeScript sources and tests are in the repository's `client/` folder. The built, minified file is committed as
//! `assets/client.js`, so building Bails needs no Node; the client's tests check that it is the build of the sources.

use crate::asset::Asset;

/// The built client.
pub(crate) static CLIENT: Asset = Asset::new(
    "client.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../../assets/client.js"),
)
.minified_already();

/// The client's URL, `/_bails/client-<hash>.js`.
pub(crate) fn url() -> &'static str {
    CLIENT.url()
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
    }
}

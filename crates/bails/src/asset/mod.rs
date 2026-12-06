//! Assets: the scripts, style sheets, images and fonts of Bails and of the crates built on it, served by the
//! application under `/_bails/` ([`RESOURCES_PATH`]) at URLs with a hash of their content, so browsers and proxies keep
//! them for a year and fetch them again only when they change (#61).
//!
//! An [`Asset`] is a file compiled into the binary, a `static` of the crate it belongs to, and
//! [`AppBuilder::asset`](crate::AppBuilder::asset) adds it to an application. Its [`url`](Asset::url) is known
//! without the application, so a component writes it into the page, or into its head items, wherever it renders. The
//! JavaScript client is one: [`client_url`](crate::ajax::client_url).
//!
//! An asset is named by its path below `/_bails/`, such as `widgets/clipboard.js`, and served at that path with the
//! hash before its extension: `/_bails/widgets/clipboard-<hash>.js`. A file whose name already holds a hash of its
//! content, as the chunks a bundler such as esbuild writes, is served under its own name
//! ([`Asset::hashed`]), so the files that import it by a relative URL find it.
//!
//! Several style sheets can be served as one, and a file a bundler made can stand for the assets it holds: a
//! [`Bundle`], which [`AppBuilder::bundle`](crate::AppBuilder::bundle) adds (#182). A head item that asks for one of
//! its parts then gets the bundle, once.
//!
//! The answer has the asset's content type, `Cache-Control: public, max-age=31536000, immutable`, and an entity tag,
//! so a conditional `GET` is answered with `304 Not Modified`. A request for any other path under `/_bails/`, as the
//! URL of another version of an asset, is answered with `404 Not Found`. Asset requests make no session.
//!
//! ```
//! use bails::asset::Asset;
//!
//! /// The style sheet of a crate's components.
//! static STYLE: Asset = Asset::new("shop/cart.css", "text/css; charset=utf-8", b".cart { display: grid }");
//!
//! let url = STYLE.url();
//! assert!(url.starts_with("/_bails/shop/cart-") && url.ends_with(".css"), "{url}");
//!
//! let app = bails::App::builder().asset(&STYLE).build();
//! ```

mod bundle;
mod css;

use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use sha2::{Digest, Sha256, Sha384};

pub use bundle::Bundle;
pub(crate) use bundle::Bundles;

use crate::ajax::RESOURCES_PATH;
use crate::app::resources::{allow, takes};
use crate::{Answer, Body};

/// A file served by the application under `/_bails/`, at a URL with a hash of its content; see the
/// [module](self).
pub struct Asset {
    name: &'static str,
    content_type: &'static str,
    bytes: &'static [u8],
    /// Whether the name holds a hash of the content already.
    hashed: bool,
    /// The URL and the entity tag, made once, from a hash of the content.
    url: OnceLock<(String, String)>,
    /// The `integrity` of the asset's head items, made once.
    integrity: OnceLock<String>,
}

impl Asset {
    /// The file `bytes`, of `content_type` (`text/javascript; charset=utf-8`, `text/css; charset=utf-8`,
    /// `image/svg+xml`), named `name`: its path below `/_bails/`, as `widgets/clipboard.js`. It is served with the hash
    /// of its content before its extension: `/_bails/widgets/clipboard-<hash>.js`.
    ///
    /// The name is checked when the asset is added to an application: segments of ASCII letters, digits, `.`, `-` and
    /// `_`, the last with an extension.
    pub const fn new(name: &'static str, content_type: &'static str, bytes: &'static [u8]) -> Self {
        Self {
            name,
            content_type,
            bytes,
            hashed: false,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
        }
    }

    /// The file `bytes`, of `content_type`, whose `name` holds a hash of its content already, as a chunk a bundler
    /// wrote, `widgets/chunk-5XQ2KZ7P.js`: it is served under its own name, `/_bails/widgets/chunk-5XQ2KZ7P.js`, so
    /// the modules that import it by a relative URL find it. Browsers keep it for a year, so its name must change
    /// whenever its content does.
    pub const fn hashed(name: &'static str, content_type: &'static str, bytes: &'static [u8]) -> Self {
        Self {
            name,
            content_type,
            bytes,
            hashed: true,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
        }
    }

    /// The asset's name, its path below `/_bails/` without the hash: `widgets/clipboard.js`.
    pub fn name(&self) -> &str {
        self.name
    }

    /// The asset's content type.
    pub fn content_type(&self) -> &str {
        self.content_type
    }

    /// The asset's content.
    pub fn bytes(&self) -> &'static [u8] {
        self.bytes
    }

    /// The asset's URL, a path from the site's root with the hash of its content: `/_bails/widgets/clipboard-<hash>.js`.
    pub fn url(&self) -> &str {
        &self.made().0
    }

    /// The `integrity` of a head item that asks for the asset, for subresource integrity: `sha384-` and the base64 of
    /// the SHA-384 of its content. [`AppBuilder::asset_integrity`](crate::AppBuilder::asset_integrity) gives it to every
    /// head item of one of the application's assets that has none.
    pub fn integrity(&self) -> &str {
        self.integrity.get_or_init(|| integrity_of(self.bytes))
    }

    /// The entity tag of the asset's answers, a hash of its content.
    fn etag(&self) -> &str {
        &self.made().1
    }

    fn made(&self) -> &(String, String) {
        self.url.get_or_init(|| made(self.name, self.bytes, self.hashed))
    }
}

/// The URL of a file named `name` with the content `bytes`, with a hash of its content before its extension unless
/// its name is `hashed` already, and its entity tag.
fn made(name: &str, bytes: &[u8], hashed: bool) -> (String, String) {
    let digest = Sha256::digest(bytes);
    let hash: String = digest[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    let url = if hashed {
        format!("{RESOURCES_PATH}{name}")
    } else {
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        format!("{RESOURCES_PATH}{stem}-{hash}.{extension}")
    };
    (url, hash)
}

/// The subresource integrity of `bytes`: `sha384-` and the base64 of their SHA-384.
fn integrity_of(bytes: &[u8]) -> String {
    format!("sha384-{}", STANDARD.encode(Sha384::digest(bytes)))
}

impl fmt::Debug for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Asset")
            .field("name", &self.name)
            .field("content_type", &self.content_type)
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// The assets an application serves, by URL.
#[derive(Default)]
pub(crate) struct Assets {
    by_url: HashMap<String, Served>,
}

/// A file an application serves under `/_bails/`: an [`Asset`], or a bundle built at startup, whose content is made
/// once and shared by every answer.
struct Served {
    name: String,
    content_type: String,
    bytes: Bytes,
    etag: String,
}

impl Assets {
    /// The assets every application serves: the JavaScript client.
    pub(crate) fn new() -> Self {
        let mut assets = Self::default();
        assets.add(&crate::app::client::CLIENT);
        assets
    }

    /// Adds `asset`. The same asset, or one with the same URL and content, is added once.
    ///
    /// # Panics
    ///
    /// When its name is malformed, or another asset has its URL: mistakes of the code, found at startup.
    pub(crate) fn add(&mut self, asset: &'static Asset) {
        if let Err(problem) = check_name(asset.name) {
            panic!("the asset `{}` cannot be served: {problem}", asset.name);
        }
        self.serve(
            asset.url().to_owned(),
            Served {
                name: asset.name.to_owned(),
                content_type: asset.content_type.to_owned(),
                bytes: Bytes::from_static(asset.bytes),
                etag: asset.etag().to_owned(),
            },
        );
    }

    /// Adds a file built at startup, named `name`, with `content_type` and `bytes`, at a URL with a hash of its content,
    /// as an [`Asset`]'s; its URL.
    ///
    /// # Panics
    ///
    /// As [`add`](Self::add).
    pub(crate) fn add_built(&mut self, name: &str, content_type: &str, bytes: Vec<u8>) -> String {
        if let Err(problem) = check_name(name) {
            panic!("the bundle `{name}` cannot be served: {problem}");
        }
        let (url, etag) = made(name, &bytes, false);
        self.serve(
            url.clone(),
            Served {
                name: name.to_owned(),
                content_type: content_type.to_owned(),
                bytes: Bytes::from(bytes),
                etag,
            },
        );
        url
    }

    fn serve(&mut self, url: String, served: Served) {
        match self.by_url.get(&url) {
            Some(other) if other.bytes != served.bytes || other.content_type != served.content_type => {
                panic!(
                    "the assets `{}` and `{}` have the same URL, {url}",
                    other.name, served.name
                )
            }
            Some(_) => {}
            None => {
                self.by_url.insert(url, served);
            }
        }
    }

    /// The `integrity` of a head item of each file served, by its URL, for
    /// [`AppBuilder::asset_integrity`](crate::AppBuilder::asset_integrity).
    pub(crate) fn integrities(&self) -> HashMap<String, String> {
        self.by_url
            .iter()
            .map(|(url, served)| (url.clone(), integrity_of(&served.bytes)))
            .collect()
    }

    /// Answers a request under [`RESOURCES_PATH`]: the asset at its URL, kept by browsers for a year (#26), and "not
    /// found" for any other path, such as the URL of another version of an asset. It makes no session.
    pub(crate) fn answer(&self, parts: &Parts) -> Response<Body> {
        let Some(asset) = self.by_url.get(parts.uri.path()) else {
            return plain(StatusCode::NOT_FOUND, "Not Found");
        };
        let methods = &[Method::GET];
        if !takes(methods, &parts.method) {
            let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
            let allow = HeaderValue::from_str(&allow(methods)).expect("the methods are ASCII");
            response.headers_mut().insert(ALLOW, allow);
            return response;
        }
        Answer::bytes(&asset.content_type, asset.bytes.clone())
            .etag(asset.etag.as_str())
            .cache_forever()
            .into_response(parts)
            .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error"))
    }
}

impl fmt::Debug for Assets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.by_url.keys()).finish()
    }
}

/// Checks an asset's name: segments of ASCII letters, digits, `.`, `-` and `_`, none of them `.` or `..`, the last
/// with an extension.
fn check_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("its name is empty");
    }
    for segment in name.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err("its name has an empty segment, or `.` or `..`, or starts or ends with `/`");
        }
        if !segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        {
            return Err("its name has other characters than ASCII letters, digits, `.`, `-`, `_` and `/`");
        }
    }
    let file = name.rsplit('/').next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => Ok(()),
        _ => Err("its file has no extension"),
    }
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

    static STYLE: Asset = Asset::new("widgets/look.css", "text/css; charset=utf-8", b"html { color: red }");
    static CHUNK: Asset = Asset::hashed(
        "widgets/chunk-ABCD1234.js",
        "text/javascript; charset=utf-8",
        b"export {}",
    );

    #[test]
    fn the_url_holds_a_hash_of_the_content_before_the_extension() {
        let url = STYLE.url();
        let hash = url
            .strip_prefix("/_bails/widgets/look-")
            .and_then(|rest| rest.strip_suffix(".css"))
            .unwrap();

        assert_eq!(hash.len(), 16);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()), "{url}");
        assert_eq!(STYLE.etag(), hash);
    }

    #[test]
    fn the_integrity_is_the_base64_of_the_sha384_of_the_content() {
        assert_eq!(
            STYLE.integrity(),
            "sha384-MqG+qCwaIE++NFxkKWM6Eu5J9WZdyaPkxHda7rFjghLSR00JqK2aoVysLGEcWTLE"
        );
    }

    #[test]
    fn a_built_file_is_served_at_a_hashed_url_and_the_same_once() {
        let mut assets = Assets::new();
        let url = assets.add_built("site/all.css", "text/css", b"a {}".to_vec());
        assert_eq!(assets.add_built("site/all.css", "text/css", b"a {}".to_vec()), url);

        assert!(url.starts_with("/_bails/site/all-") && url.ends_with(".css"), "{url}");
        assert_eq!(assets.by_url.len(), 2, "{assets:?}");
        assert_eq!(assets.integrities()[&url], integrity_of(b"a {}"));
    }

    #[test]
    fn a_hashed_name_is_served_as_it_is() {
        assert_eq!(CHUNK.url(), "/_bails/widgets/chunk-ABCD1234.js");
        assert_eq!(CHUNK.etag().len(), 16);
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("client.js").is_ok());
        assert!(check_name("widgets/data-table_2.min.css").is_ok());

        for name in [
            "", "/a.js", "a.js/", "a//b.js", "../a.js", "a/./b.js", "a b.js", "é.js", "a", "a/.js", "a.",
        ] {
            assert!(check_name(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn the_same_asset_is_added_once() {
        static SAME: Asset = Asset::new("widgets/look.css", "text/css; charset=utf-8", b"html { color: red }");
        let mut assets = Assets::new();
        assets.add(&STYLE);
        assets.add(&STYLE);
        assets.add(&SAME);

        assert_eq!(assets.by_url.len(), 2, "{assets:?}");
    }

    #[test]
    #[should_panic(expected = "have the same URL")]
    fn two_assets_with_one_url_are_refused() {
        static ONE: Asset = Asset::hashed("widgets/chunk-X.js", "text/javascript", b"1");
        static OTHER: Asset = Asset::hashed("widgets/chunk-X.js", "text/javascript", b"2");
        let mut assets = Assets::new();
        assets.add(&ONE);
        assets.add(&OTHER);
    }

    #[test]
    #[should_panic(expected = "cannot be served")]
    fn a_malformed_name_is_refused() {
        static BAD: Asset = Asset::new("../secret.js", "text/javascript", b"");
        Assets::new().add(&BAD);
    }
}

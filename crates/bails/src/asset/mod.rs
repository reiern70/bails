//! Assets: the scripts, style sheets, images and fonts of Bails and of the crates built on it, served by the
//! application under `/_bails/` ([`RESOURCES_PATH`]) at URLs with a hash of their content, so browsers and proxies keep
//! them for a year and fetch them again only when they change (#61).
//!
//! An [`Asset`] is a file compiled into the binary, a `static` of the crate it belongs to, and
//! [`AppBuilder::asset`](crate::AppBuilder::asset) adds it to an application. [`asset!`](crate::asset!) makes one of a
//! file next to the code, as Wicket's package resources, named after the module it is in and read again in
//! [development](#in-development). A template's `<bails:head>` asks for one with
//! `<link rel="stylesheet" bails:asset="cart.css">` or `<script type="module" bails:asset="cart.js"></script>`, which
//! every application serves without being told: the `#[template]` macro registers it with `inventory` (#255), which
//! registers nothing on the platforms it does not support (see [`template`](crate::template)). Its [`url`](Asset::url) is known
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
//!
//! # In development
//!
//! An asset [`asset!`](crate::asset!) made in a build with debug assertions knows its file, and an application in
//! [`Mode::Development`](crate::Mode::Development) reads it again when it changes (#255), as it reads its templates:
//! its [`url`](Asset::url) then has the hash of the file's content as it is now, so the browser fetches the new copy,
//! and the answer is that content, kept as any asset's since its URL names it. The file is looked at at most once per
//! [`AppBuilder::poll_interval`](crate::AppBuilder::poll_interval), when a page asks for the URL or the browser for the
//! asset, and hashed only when its modification time or length changed. A request for the URL of another version of
//! the asset gets the file as it is now, with `Cache-Control: no-cache`; any other path under `/_bails/` is still not
//! found.
//! Only files under the crate's directory are read, up to 16 MiB each; a file outside it, through a symbolic link, is
//! served as compiled. [`Asset::bytes`] and the [bundles](Bundle) stay those compiled.
//!
//! A release build records no file and serves the compiled assets in every mode; `Mode::Production` never reads a
//! file, and serves each asset at the URL of its compiled content, kept by browsers for a year.

mod bundle;
mod css;
mod development;

use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use sha2::{Digest, Sha256, Sha384};

pub use bundle::Bundle;
pub(crate) use bundle::Bundles;
pub(crate) use development::{look_again, watched};

use crate::ajax::RESOURCES_PATH;
use crate::app::resources::{allow, takes};
use crate::{Answer, Body};

/// A file served by the application under `/_bails/`, at a URL with a hash of its content; see the
/// [module](self).
pub struct Asset {
    name: &'static str,
    /// The module of the [`asset!`](crate::asset!) that made it, `shop::cart`, below whose path its name is; or of the
    /// statics of the template whose `<bails:head>` asked for it, `shop::cart::__bails_template_cart`, below whose
    /// parent's path its name is.
    module: Option<&'static str>,
    /// Whether a template's `<bails:head>` asked for it, `bails:asset="…"`.
    template: bool,
    /// Its name below its module's path, made once.
    in_module: OnceLock<String>,
    /// Its file, read again in development, when `asset!` made it with debug assertions (#255).
    source: Option<&'static development::File>,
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
            module: None,
            template: false,
            in_module: OnceLock::new(),
            source: None,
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
            module: None,
            template: false,
            in_module: OnceLock::new(),
            source: None,
            content_type,
            bytes,
            hashed: true,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
        }
    }

    /// What [`asset!`](crate::asset!) writes: the file `file`, as the macro was given it, with `bytes`, of
    /// `content_type`, named below the path of `module`; read again from `source` in development.
    #[doc(hidden)]
    pub const fn __in_module(
        module: &'static str,
        file: &'static str,
        content_type: &'static str,
        bytes: &'static [u8],
        source: Option<&'static development::File>,
    ) -> Self {
        Self {
            name: file,
            module: Some(module),
            template: false,
            in_module: OnceLock::new(),
            source,
            content_type,
            bytes,
            hashed: false,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
        }
    }

    /// What the `#[template]` macro writes for a `bails:asset="…"` of a `<bails:head>` (#255): the file `file`, next to
    /// the template, with `bytes`, of `content_type`, named below the path of the module that holds the module of the
    /// template's statics, `module`; read again from `source` in development.
    #[doc(hidden)]
    pub const fn __in_template(
        module: &'static str,
        file: &'static str,
        content_type: &'static str,
        bytes: &'static [u8],
        source: Option<&'static development::File>,
    ) -> Self {
        let mut asset = Self::__in_module(module, file, content_type, bytes, source);
        asset.template = true;
        asset
    }

    /// The path of the file of an asset `asset!` or a template made, as written, relative to the folder of the code or
    /// the template.
    pub(crate) fn file(&self) -> &str {
        self.name
    }

    /// The asset's name, its path below `/_bails/` without the hash: `widgets/clipboard.js`. An asset
    /// [`asset!`](crate::asset!) made is named below the path of its module: `asset!("cart.css")` in the module
    /// `shop::cart` is `shop/cart/cart.css`.
    pub fn name(&self) -> &str {
        match self.module {
            None => self.name,
            Some(module) => self.in_module.get_or_init(|| {
                let module = match self.template {
                    true => module.rsplit_once("::").map_or(module, |(parent, _)| parent),
                    false => module,
                };
                below(module, self.name)
            }),
        }
    }

    /// The asset's content type.
    pub fn content_type(&self) -> &str {
        self.content_type
    }

    /// Whether the asset knows its file, to read it again in development: whether [`asset!`](crate::asset!) made it
    /// with debug assertions.
    #[doc(hidden)]
    pub fn __knows_its_file(&self) -> bool {
        self.source.is_some()
    }

    /// The asset's content, as compiled.
    pub fn bytes(&self) -> &'static [u8] {
        self.bytes
    }

    /// The asset's URL, a path from the site's root with the hash of its content: `/_bails/widgets/clipboard-<hash>.js`.
    /// Under a [base path](crate::AppBuilder::base_path) (#199), the page writes it with the base path in front for a
    /// head item, and a component writes [`RenderContext::url_of_asset`](crate::RenderContext::url_of_asset).
    /// For a request of an application in development, the hash of its file's content as it is now, when the file
    /// changed (see [In development](self#in-development)).
    pub fn url(&self) -> &str {
        match self.changed() {
            Some(changed) => changed.url,
            None => &self.made().0,
        }
    }

    /// The `integrity` of a head item that asks for the asset, for subresource integrity: `sha384-` and the base64 of
    /// the SHA-384 of its content. [`AppBuilder::asset_integrity`](crate::AppBuilder::asset_integrity) gives it to every
    /// head item of one of the application's assets that has none.
    pub fn integrity(&self) -> &str {
        match self.changed() {
            Some(changed) => changed.integrity,
            None => self.integrity.get_or_init(|| integrity_of(self.bytes)),
        }
    }

    /// The entity tag of the asset's answers, a hash of its content.
    fn etag(&self) -> &str {
        &self.made().1
    }

    fn made(&self) -> &(String, String) {
        self.url.get_or_init(|| made(self.name(), self.bytes, self.hashed))
    }

    /// The asset as its file is now, when it changed, for a request of an application in development.
    fn changed(&self) -> Option<development::Changed> {
        let source = self.source?;
        let poll = crate::current::development_poll()?;
        development::changed(self, source, poll)
    }
}

/// The name of the file `file` below the path of the module `module`: `shop/cart/cart.css` for `cart.css` in
/// `shop::cart`.
fn below(module: &str, file: &str) -> String {
    let mut name = String::with_capacity(module.len() + file.len() + 1);
    for segment in module.split("::") {
        name.push_str(segment.strip_prefix("r#").unwrap_or(segment));
        name.push('/');
    }
    name.push_str(file);
    name
}

#[doc(hidden)]
pub mod __private {
    pub use super::development::File;
    pub use inventory;

    /// An asset a template's `<bails:head>` asks for, `bails:asset="…"` (#255), which every application serves: the
    /// `#[template]` macro registers it.
    pub struct TemplateAsset(pub &'static super::Asset);

    inventory::collect!(TemplateAsset);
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
            .field("name", &self.name())
            .field("content_type", &self.content_type)
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// The assets an application serves, by URL.
#[derive(Default)]
pub(crate) struct Assets {
    by_url: HashMap<String, Served>,
    /// The assets that know their file, read again in development (#255), by their name without its extension and
    /// their extension: what their URLs are, whatever the hash between them.
    sourced: HashMap<(String, String), &'static Asset>,
    /// Whether an asset [`asset!`](crate::asset!) made knows no file, as in a release build.
    unsourced: bool,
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
    /// The assets every application serves: the JavaScript client, and the assets the templates' `<bails:head>`s ask
    /// for (#255).
    pub(crate) fn new() -> Self {
        let mut assets = Self::default();
        assets.add(&crate::app::client::CLIENT);
        for asset in inventory::iter::<__private::TemplateAsset> {
            assets.add(asset.0);
        }
        assets
    }

    /// Adds `asset`. The same asset, or one with the same URL and content, is added once.
    ///
    /// # Panics
    ///
    /// When its name is malformed, or another asset has its URL: mistakes of the code, found at startup.
    pub(crate) fn add(&mut self, asset: &'static Asset) {
        let name = asset.name();
        if let Err(problem) = check_name(name) {
            panic!("the asset `{name}` cannot be served: {problem}");
        }
        if asset.source.is_some() {
            let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
            self.sourced.insert((stem.to_owned(), extension.to_owned()), asset);
        } else if asset.module.is_some() {
            self.unsourced = true;
        }
        self.serve(
            asset.made().0.clone(),
            Served {
                name: name.to_owned(),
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

    /// Whether an asset [`asset!`](crate::asset!) made knows no file to read again in development, as in a release
    /// build.
    pub(crate) fn unsourced(&self) -> bool {
        self.unsourced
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
    ///
    /// In development, which looks at the files at most once per `development`, the URL of any version of an asset
    /// that knows its file is answered with the file as it is now (#255): kept for a year at the URL of its content, as
    /// any asset, and asked for again each time at the URL of another version.
    pub(crate) fn answer(&self, parts: &Parts, development: Option<Duration>) -> Response<Body> {
        if let Some(poll) = development
            && let Some((asset, hash)) = self.sourced(parts.uri.path())
        {
            let source = asset.source.expect("a sourced asset knows its file");
            let (bytes, etag) = match development::changed(asset, source, poll) {
                Some(changed) => (changed.bytes, changed.etag),
                None => (Bytes::from_static(asset.bytes), asset.etag()),
            };
            let answer = Answer::bytes(asset.content_type, bytes).etag(etag);
            let answer = match hash == etag {
                true => answer.cache_forever(),
                false => answer.cache_control("no-cache"),
            };
            return respond(parts, answer);
        }
        let Some(asset) = self.by_url.get(parts.uri.path()) else {
            return plain(StatusCode::NOT_FOUND, "Not Found");
        };
        respond(
            parts,
            Answer::bytes(&asset.content_type, asset.bytes.clone())
                .etag(asset.etag.as_str())
                .cache_forever(),
        )
    }

    /// The asset that knows its file whose URL, with any hash, is `path`, and the hash of that URL.
    fn sourced<'p>(&self, path: &'p str) -> Option<(&'static Asset, &'p str)> {
        let (rest, extension) = path.strip_prefix(RESOURCES_PATH)?.rsplit_once('.')?;
        let (stem, hash) = rest.rsplit_once('-')?;
        if hash.len() != 16 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let asset = self.sourced.get(&(stem.to_owned(), extension.to_owned())).copied()?;
        Some((asset, hash))
    }
}

/// The answer to a `GET` of an asset, or the refusal of another method.
fn respond(parts: &Parts, answer: Answer) -> Response<Body> {
    let methods = &[Method::GET];
    if !takes(methods, &parts.method) {
        let mut response = plain(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed");
        let allow = HeaderValue::from_str(&allow(methods)).expect("the methods are ASCII");
        response.headers_mut().insert(ALLOW, allow);
        return response;
    }
    answer
        .into_response(parts, &crate::app::sites::NONE)
        .unwrap_or_else(|_| plain(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error"))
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

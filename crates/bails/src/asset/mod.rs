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
//! registers nothing on the platforms it does not support (see [`template`](crate::template)). The markup names a picture
//! or another file next to the template with `<img alt="Shop" bails:asset="logo.png">` (#1814). An asset's [`url`](Asset::url) is known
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
//! # The files of a style sheet
//!
//! A style sheet of [`asset!`](crate::asset!), or of a template's `bails:asset`, names its pictures, its fonts and the
//! sheets it imports relative to itself, as `url(img/cart.svg)`, `url(../fonts/a.woff2)` and `@import "base.css"`
//! (#1813). They are compiled in and served with it, without being listed: each URL is written with the hash of its
//! file, so the hash of the sheet changes when a file does. It holds in its [minified](#minified) form too, and in a
//! [`Bundle`], which refuses an `@import`. A file that is not there, is outside the crate's directory or has an
//! extension without a content type does not compile, nor do sheets that import each other.
//!
//! A URL from the root, `/img/a.svg`, one with a scheme, as `https:` or `data:`, and a fragment alone, `url(#mask)`,
//! stay as they are written, and a query or a fragment after a file's name is kept. The sheet of an [`Asset::new`] is
//! served as it is given.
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
//! found. A [style sheet](#the-files-of-a-style-sheet) is written with the hashes of its files as they are then, so a
//! changed picture is seen at the next reload; a file it names that was not compiled in waits for the next build.
//! Only files under the crate's directory are read, up to 16 MiB each; a file outside it, through a symbolic link, is
//! served as compiled. [`Asset::bytes`] and the [bundles](Bundle) stay those compiled.
//!
//! A release build records no file and serves the compiled assets in every mode; `Mode::Production` never reads a
//! file, and serves each asset at the URL of its compiled content, kept by browsers for a year.
//!
//! # Minified
//!
//! An application in [`Mode::Production`](crate::Mode::Production) serves each of its assets that has a minified form
//! (#323) as that form, and in [`Mode::Development`](crate::Mode::Development) as written, read again from its file;
//! [`AppBuilder::minifying`](crate::AppBuilder::minifying) says otherwise. An asset's minified form is
//!
//! - its own: the file next to its own whose name says it is minified, `cart.min.js` for `cart.js` and
//!   `look.min.css` for `look.css`, which [`asset!`](crate::asset!) and a template's `bails:asset` compile in with it
//!   when it is there ([`Asset::minified`] for an asset made otherwise). Only that name, in that folder, is looked
//!   for, never one a request names; one that is not a file, or whose real path is outside the crate's directory, as
//!   through a symbolic link, does not compile. A minified file next to an asset is served in its place in
//!   production, whatever it holds: it is the application's to keep in step with its source, as its bundler's build
//!   does, since Bails does not compare them. Cargo compiles a crate again when a minified file it took changes, not
//!   when one is added next to an asset: build the crate again then.
//! - or else what the application's [`Minifier`] makes of it, as a JavaScript or CSS compressor, given with
//!   [`AppBuilder::minifier`](crate::AppBuilder::minifier): run once for each asset when the application is built,
//!   and kept for its life. Bails brings no minifier and depends on none. An error of the minifier stops the build,
//!   naming the asset: an application never serves a form other than its head items say. It is not run for an asset
//!   whose [name holds its hash](Asset::hashed), whose name is its URL, nor for Bails' client, minified already.
//!
//! Each form is served at the URL of its own content, in both modes, with its own entity tag and `integrity`, and the
//! asset's content type and headers: the URL of a minified form answers with that form and never with the file, even
//! in development, and the URL of the asset with the asset as written. The page writes the head items of an asset
//! with its minified form's URL, and with that form's `integrity` when it had the asset's own or the application
//! [gives them](crate::AppBuilder::asset_integrity); an item with another `integrity` keeps the asset as written,
//! which the browser checks it against. A [bundle](Bundle) of style sheets is joined of its parts' minified forms, and
//! a bundle a bundler made is written as its own minified form. [`Asset::url`], [`Asset::integrity`] and
//! [`Asset::bytes`] stay the asset's as written, as an asset's URL written into the markup does, as an `<img>`'s.
//!
//! ```
//! use bails::asset::Asset;
//! use bails::{App, Mode};
//!
//! /// A script and its minified form, as `asset!("cart.js")` makes it with `cart.min.js` next to `cart.js`.
//! static CART: Asset = Asset::new("shop/cart.js", "text/javascript; charset=utf-8", b"export const cart = 1;\n")
//!     .minified(b"export const cart=1;");
//!
//! // The head items that ask for `CART.url()` fetch the minified form in production.
//! let app = App::builder().mode(Mode::Production).asset(&CART).build();
//! ```

mod bundle;
mod development;
mod minify;
mod needs;

use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;
use std::time::Duration;

use bails_template::assets::{hash, with_hash};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{ALLOW, CACHE_CONTROL, CONTENT_TYPE};
use http::request::Parts;
use http::{HeaderValue, Method, Response, StatusCode};
use sha2::{Digest, Sha384};

pub use bundle::Bundle;
pub(crate) use bundle::Bundles;
pub(crate) use development::{look_again, watched};
pub use minify::Minifier;
pub(crate) use needs::AssetNeeds;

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
    /// Its minified form, served in its place by an application that minifies (#323).
    minified: Option<&'static [u8]>,
    /// Whether the application's [`Minifier`] may make its minified form: not when it is written minified already.
    minifiable: bool,
    /// Whether the name holds a hash of the content already.
    hashed: bool,
    /// The URL and the entity tag, made once, from a hash of the content.
    url: OnceLock<(String, String)>,
    /// The `integrity` of the asset's head items, made once.
    integrity: OnceLock<String>,
    /// Its forms in styles and languages (#245): the style and the tag, `""` for none, and the form.
    forms: &'static [(&'static str, &'static str, &'static Asset)],
    /// The assets it needs (#1578).
    needs: &'static [&'static Asset],
    /// The files a style sheet names with relative URLs, each with its path as the sheet writes it (#1813).
    files: &'static [(&'static str, &'static Asset)],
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
            minified: None,
            minifiable: true,
            hashed: false,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
            forms: &[],
            needs: &[],
            files: &[],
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
            minified: None,
            minifiable: false,
            hashed: true,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
            forms: &[],
            needs: &[],
            files: &[],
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
        assert!(
            climbs(file) <= segments(module),
            "a style sheet names a file too many folders above the module of its asset"
        );
        Self {
            name: file,
            module: Some(module),
            template: false,
            in_module: OnceLock::new(),
            source,
            content_type,
            bytes,
            minified: None,
            minifiable: true,
            hashed: false,
            url: OnceLock::new(),
            integrity: OnceLock::new(),
            forms: &[],
            needs: &[],
            files: &[],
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

    /// What the `#[template]` macro writes for a `bails:asset="…"` of the markup (#1814): the file `file`, its path in its
    /// package after the package's name, `shop/src/logo.png`, by which it is named; else as [`__in_module`](Self::__in_module).
    #[doc(hidden)]
    pub const fn __in_package(
        _module: &'static str,
        file: &'static str,
        content_type: &'static str,
        bytes: &'static [u8],
        source: Option<&'static development::File>,
    ) -> Self {
        let mut asset = Self::new(file, content_type, bytes);
        asset.source = source;
        asset
    }

    /// The asset with its content minified, `bytes`, as `cart.min.js` holds `cart.js` (#323): an application that
    /// [minifies](crate::AppBuilder::minifying), as in production, serves them at the URL of their own hash, and writes
    /// the asset's head items with that URL. [`url`](Self::url), [`integrity`](Self::integrity) and
    /// [`bytes`](Self::bytes) stay the asset's as written. [`asset!`](crate::asset!) and a template's `bails:asset` give
    /// it the file next to theirs named so. They are the code's to keep in step with the content: Bails does not compare
    /// them. See [Minified](self#minified).
    ///
    /// # Panics
    ///
    /// For an asset [`hashed`](Self::hashed), whose name is its URL, so that it has no other form: when the `static` is
    /// compiled.
    pub const fn minified(mut self, bytes: &'static [u8]) -> Self {
        assert!(
            !self.hashed,
            "an asset whose name holds a hash of its content has no minified form: its name is its URL"
        );
        self.minified = Some(bytes);
        self
    }

    /// The asset with its forms in styles and languages, `("", "es", &LOGO_ES)`, `""` for none (#245).
    pub const fn with_forms(mut self, forms: &'static [(&'static str, &'static str, &'static Asset)]) -> Self {
        self.forms = forms;
        self
    }

    /// The style sheet with the files it names, whose hashes its bytes have (#1813).
    #[doc(hidden)]
    pub const fn __with_files(mut self, files: &'static [(&'static str, &'static Asset)]) -> Self {
        self.files = files;
        self
    }

    /// The asset needs `assets`, style sheets and scripts, as a widget's style sheet the one it overrides, or a classic
    /// script the library it calls (#1578): a head item that asks for it brings them, and what they need, each once and
    /// before what needs it, on pages and in Ajax answers. An application that serves it serves them too, and its forms
    /// in styles and languages need them as well.
    ///
    /// A script is brought as the script that needs it is written, an ES module or a classic one, `defer` and where it
    /// goes included, but never `async`; a script that a style sheet needs is a module. The page writes it as the head
    /// item that asks for it says, when another does. An ES module needs no mention of those it imports: the browser
    /// fetches them.
    ///
    /// [`AppBuilder::build`](crate::AppBuilder::build) panics when assets need each other in a circle, also as their
    /// [bundles](Bundle) join them.
    ///
    /// ```
    /// use bails::asset::Asset;
    ///
    /// static BASE: Asset = Asset::new("shop/base.css", "text/css; charset=utf-8", b".box { padding: 1em }");
    /// static CART: Asset = Asset::new("shop/cart.css", "text/css; charset=utf-8", b".box.cart { padding: 0 }")
    ///     .needs(&[&BASE]);
    ///
    /// // A component asks for `CART.url()` alone, and the page writes `BASE` before it.
    /// let app = bails::App::builder().asset(&CART).build();
    /// ```
    pub const fn needs(mut self, assets: &'static [&'static Asset]) -> Self {
        self.needs = assets;
        self
    }

    /// The assets it [needs](Self::needs).
    pub fn needed(&self) -> &'static [&'static Asset] {
        self.needs
    }

    /// Its forms in styles and languages (#245): the style and the tag, `""` for none, and the form.
    pub fn forms(&self) -> impl Iterator<Item = (&'static str, &'static str, &'static Asset)> + use<> {
        self.forms.iter().copied()
    }

    /// The form of the asset a request in `language` takes (#245): `es-PA`, then `es`, else the asset itself.
    pub fn in_language(&self, language: &crate::Language) -> &Asset {
        self.in_form(None, language)
    }

    /// The form of the asset a page in `style` and `language` takes (#245): in the style and `es-PA`, `es`, in the
    /// style, then in `es-PA`, `es`, else the asset itself.
    pub fn in_form(&self, style: Option<&crate::Style>, language: &crate::Language) -> &Asset {
        if self.forms.is_empty() {
            return self;
        }
        let tag = language.form_tag();
        bails_template::forms::candidates(None, style.map(crate::Style::name), Some(&tag))
            .find_map(|(_, style, tag)| {
                let [style, tag] = [style, tag].map(Option::unwrap_or_default);
                self.forms.iter().find(|form| form.0 == style && form.1 == tag)
            })
            .map_or(self, |form| form.2)
    }

    /// The asset written minified already, as Bails' client: the application's [`Minifier`] leaves it as it is.
    pub(crate) const fn minified_already(mut self) -> Self {
        self.minifiable = false;
        self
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

    /// The asset's content, as compiled: a [style sheet's](self#the-files-of-a-style-sheet) with the hashes of the files
    /// it names.
    pub fn bytes(&self) -> &'static [u8] {
        self.bytes
    }

    /// The asset's URL, a path from the site's root with the hash of its content: `/_bails/widgets/clipboard-<hash>.js`.
    /// Under a [base path](crate::AppBuilder::base_path) (#199), the page writes it with the base path in front for a
    /// head item, and a component writes [`RenderContext::url_of_asset`](crate::RenderContext::url_of_asset).
    /// For a request of an application in development, the hash of its file's content as it is now, when the file
    /// changed (see [In development](self#in-development)). It is the URL of the asset as written: a head item that asks
    /// for it fetches the asset's minified form when the application minifies (see [Minified](self#minified)).
    pub fn url(&self) -> &str {
        match self.changed() {
            Some(changed) => changed.url,
            None => &self.made().0,
        }
    }

    /// The `integrity` of a head item that asks for the asset, for subresource integrity: `sha384-` and the base64 of
    /// the SHA-384 of its content. [`AppBuilder::asset_integrity`](crate::AppBuilder::asset_integrity) gives it to every
    /// head item of one of the application's assets that has none. It is of the asset as written: a head item that
    /// carries it takes the minified form's when the application minifies (see [Minified](self#minified)).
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

/// How many folders `file` climbs: the `../` it starts with.
const fn climbs(file: &str) -> usize {
    let bytes = file.as_bytes();
    let mut count = 0;
    while bytes.len() >= 3 * (count + 1)
        && bytes[3 * count] == b'.'
        && bytes[3 * count + 1] == b'.'
        && bytes[3 * count + 2] == b'/'
    {
        count += 1;
    }
    count
}

/// How many segments the path `module` has.
const fn segments(module: &str) -> usize {
    let bytes = module.as_bytes();
    let (mut at, mut count) = (0, 1);
    while at + 1 < bytes.len() {
        if bytes[at] == b':' && bytes[at + 1] == b':' {
            count += 1;
            at += 1;
        }
        at += 1;
    }
    count
}

/// The name of the file `file` below the path of the module `module`: `shop/cart/cart.css` for `cart.css` in
/// `shop::cart`, and `shop/cart.css` for `../cart.css`, as a browser resolves the URL in a style sheet (#1813).
fn below(module: &str, file: &str) -> String {
    let mut name = String::with_capacity(module.len() + file.len() + 1);
    let climbs = climbs(file);
    let file = &file[3 * climbs..];
    for segment in module.split("::").take(segments(module).saturating_sub(climbs)) {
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
    let hash = hash(bytes);
    let url = if hashed {
        format!("{RESOURCES_PATH}{name}")
    } else {
        format!("{RESOURCES_PATH}{}", with_hash(name, &hash))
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

/// The asset of `file` that a template named when the application was built, for one that is read again (#1814).
pub(crate) fn of_template(file: &std::path::Path) -> Option<&'static Asset> {
    let file = file.canonicalize().ok()?;
    let compiled = inventory::iter::<__private::TemplateAsset>
        .into_iter()
        .map(|asset| asset.0);
    // The crate's own tests register none, which every application of theirs would serve.
    #[cfg(test)]
    let compiled = compiled.chain([&crate::reread::tests::LOGO]);
    let mut compiled = compiled;
    compiled.find(|asset| asset.source.is_some_and(|source| source.is(&file)))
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
    /// The assets added, each once, in their order: those the application's minifier is run for (#323).
    added: Vec<&'static Asset>,
    /// The minified form of each asset that has one, by the URL of the asset as written (#323).
    minified: HashMap<String, Minified>,
    /// Whether the application minifies: whether its head items and bundles take the minified forms.
    minifying: bool,
}

/// A file an application serves under `/_bails/`: an [`Asset`], or a bundle built at startup, whose content is made
/// once and shared by every answer.
struct Served {
    name: String,
    content_type: String,
    bytes: Bytes,
    etag: String,
    /// Whether it is an asset's minified form (#323), which development mode serves as it is, as it is not the file.
    minified: bool,
}

/// The minified form of an asset (#323): its URL, with the hash of its own content, and the `integrity` of a head
/// item that asks for it; and the `integrity` of the asset as written, which a head item may carry already.
#[derive(Clone, Debug)]
pub(crate) struct Minified {
    pub(crate) url: String,
    pub(crate) integrity: String,
    pub(crate) written_integrity: String,
}

impl Assets {
    /// The assets every application serves: the JavaScript client, and the assets the templates' `<bails:head>`s ask
    /// for (#255).
    pub(crate) fn new() -> Self {
        let mut assets = Self::default();
        assets.add(&crate::app::client::CLIENT);
        assets.add(&crate::form::STYLE);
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
    ///
    /// Its minified form, when it has one of its own (#323), is served too, at the URL of its own content, whether the
    /// application minifies or not: so the URL of each form always answers with that form.
    pub(crate) fn add(&mut self, asset: &'static Asset) {
        let name = asset.name();
        if let Err(problem) = check_name(name) {
            panic!("the asset `{name}` cannot be served: {problem}");
        }
        // Its forms in styles and languages, assets of their own (#245).
        for (style, tag, form) in asset.forms() {
            let named = (style.is_empty() || bails_template::forms::is_name(style))
                && (tag.is_empty()
                    || bails_template::forms::read_segment(tag) == bails_template::forms::Segment::Language)
                && !(style.is_empty() && tag.is_empty());
            if !named {
                panic!(
                    "the asset `{name}` has a form in the style `{style}` and the language `{tag}`, which are not a \
                     style's name and a language as BCP 47 writes it, with a code of ISO 639"
                );
            }
            self.add(form);
        }
        for (_, file) in asset.files {
            self.add(file);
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
                minified: false,
            },
        );
        if !self.added.iter().any(|added| std::ptr::eq(*added, asset)) {
            self.added.push(asset);
            if let Some(minified) = asset.minified {
                self.add_minified(asset, Bytes::from_static(minified));
            }
            for needed in asset.needs {
                if !needed.is_style() && !needed.is_script() {
                    panic!(
                        "the asset `{name}` needs `{}`, which is `{}`, neither a style sheet nor a script",
                        needed.name(),
                        needed.content_type
                    );
                }
                self.add(needed);
            }
        }
    }

    /// Serves `bytes`, the minified form of `asset`, at the URL of their hash, and records it as the asset's.
    fn add_minified(&mut self, asset: &'static Asset, bytes: Bytes) {
        let name = asset.name();
        let (url, etag) = made(name, &bytes, false);
        let integrity = integrity_of(&bytes);
        self.serve(
            url.clone(),
            Served {
                name: name.to_owned(),
                content_type: asset.content_type.to_owned(),
                bytes,
                etag,
                minified: true,
            },
        );
        self.minified.insert(
            asset.made().0.clone(),
            Minified {
                url,
                integrity,
                written_integrity: integrity_of(asset.bytes),
            },
        );
    }

    /// Runs `minifier`, if any, once the application is built (#323): once for each asset added that has no minified
    /// form of its own, is not [hashed](Asset::hashed) and was not written minified already, as Bails' client; and
    /// serves what it gives at the URL of its content, in both modes, as the forms of their own are. Then sets whether
    /// the application `minifying`: whether its head items and bundles take the minified forms.
    ///
    /// # Panics
    ///
    /// When the minifier fails on an asset: the panic names the asset and the error, and holds nothing of its content,
    /// so the application is not built with an asset served otherwise than its head items say.
    pub(crate) fn minify(&mut self, minifying: bool, minifier: Option<&dyn Minifier>) {
        self.minifying = minifying;
        let Some(minifier) = minifier else {
            return;
        };
        for asset in self.added.clone() {
            if asset.hashed || !asset.minifiable || self.minified.contains_key(&asset.made().0) {
                continue;
            }
            match minifier.minify(asset.name(), asset.content_type, asset.bytes) {
                Ok(Some(bytes)) => self.add_minified(asset, Bytes::from(bytes)),
                Ok(None) => {}
                Err(error) => panic!(
                    "the application's minifier failed on the asset `{}`: {error}",
                    asset.name()
                ),
            }
        }
    }

    /// Whether the application minifies (#323).
    pub(crate) fn minifying(&self) -> bool {
        self.minifying
    }

    /// The minified form of `asset`, when it has one (#323), whether the application minifies or not.
    pub(crate) fn minified_form(&self, asset: &Asset) -> Option<&Minified> {
        self.minified.get(&asset.made().0)
    }

    /// The minified form's content of `asset` when it has one (#323), and the asset as written otherwise.
    pub(crate) fn minified_bytes(&self, asset: &Asset) -> Bytes {
        self.minified_form(asset)
            .and_then(|minified| self.by_url.get(&minified.url))
            .map_or_else(|| Bytes::from_static(asset.bytes), |served| served.bytes.clone())
    }

    /// The minified forms of the assets, by the URL of each as written, when the application minifies (#323): what
    /// its head items take.
    pub(crate) fn minified_forms(&self) -> HashMap<String, Minified> {
        match self.minifying {
            true => self.minified.clone(),
            false => HashMap::new(),
        }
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
                minified: false,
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
    ///
    /// The URL of an asset's minified form (#323) is answered with that form in both modes, never with the file, so
    /// that what it serves is always what its hash and its `integrity` are of.
    pub(crate) fn answer(&self, parts: &Parts, development: Option<Duration>) -> Response<Body> {
        let path = parts.uri.path();
        if let Some(poll) = development
            && !self.by_url.get(path).is_some_and(|served| served.minified)
            && let Some((asset, hash)) = self.sourced(path)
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
        let Some(asset) = self.by_url.get(path) else {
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
        let (name, hash) = name_and_hash(path)?;
        Some((self.sourced.get(&name).copied()?, hash))
    }
}

/// The name, without its extension, and the extension of the asset whose URL is `path`, and the hash between them.
fn name_and_hash(path: &str) -> Option<((String, String), &str)> {
    let (rest, extension) = path.strip_prefix(RESOURCES_PATH)?.rsplit_once('.')?;
    let (stem, hash) = rest.rsplit_once('-')?;
    let hashed = hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit());
    hashed.then(|| ((stem.to_owned(), extension.to_owned()), hash))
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
        assert_eq!(assets.by_url.len(), 3, "{assets:?}");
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

        assert_eq!(assets.by_url.len(), 3, "{assets:?}");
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

    static CART: Asset = Asset::new(
        "shop/cart.js",
        "text/javascript; charset=utf-8",
        b"export const cart = 1;\n",
    )
    .minified(b"export const cart=1;");
    static MORE: Asset = Asset::new(
        "shop/more.js",
        "text/javascript; charset=utf-8",
        b"export const more = 2;\n",
    );
    static LOGO: Asset = Asset::new("shop/logo.svg", "image/svg+xml", b"<svg />");

    /// Each URL served answers with the bytes its hash, its entity tag and its `integrity` are of.
    fn each_url_is_of_its_bytes(assets: &Assets) {
        let integrities = assets.integrities();
        for (url, served) in &assets.by_url {
            let (stem, _) = url.rsplit_once('.').unwrap();
            assert!(
                served.etag.len() == 16 && (stem.ends_with(&served.etag) || url.contains("chunk-")),
                "{url}"
            );
            assert_eq!(made(&served.name, &served.bytes, false).1, served.etag, "{url}");
            assert_eq!(integrities[url], integrity_of(&served.bytes), "{url}");
        }
    }

    #[test]
    fn an_assets_own_minified_form_is_served_at_the_url_of_its_content() {
        let mut assets = Assets::new();
        assets.add(&CART);
        assets.add(&CART);
        assets.minify(false, None);

        let written = CART.made().0.clone();
        let minified = made("shop/cart.js", b"export const cart=1;", false).0;
        assert_eq!(&assets.by_url[&written].bytes[..], CART.bytes());
        assert_eq!(&assets.by_url[&minified].bytes[..], b"export const cart=1;");
        assert!(assets.by_url[&minified].minified && !assets.by_url[&written].minified);
        assert_eq!(assets.by_url.len(), 4, "{assets:?}");
        each_url_is_of_its_bytes(&assets);

        // Not minifying: the head items keep the asset as written.
        assert!(!assets.minifying());
        assert!(assets.minified_forms().is_empty());

        assets.minify(true, None);
        assert!(assets.minifying());
        let form = &assets.minified_forms()[&written];
        assert_eq!(form.url, minified);
        assert_eq!(form.integrity, integrity_of(b"export const cart=1;"));
        assert_eq!(form.written_integrity, CART.integrity());
        assert_eq!(&assets.minified_bytes(&CART)[..], b"export const cart=1;");
        assert_eq!(&assets.minified_bytes(&MORE)[..], MORE.bytes());
        // The asset itself stays as written.
        assert_eq!(CART.url(), written);
        assert_eq!(CART.bytes(), b"export const cart = 1;\n");
    }

    /// A minifier that counts its runs, minifies scripts and leaves the rest.
    fn counting(runs: &'static std::sync::atomic::AtomicUsize) -> impl Minifier {
        move |name: &str, content_type: &str, bytes: &[u8]| -> Result<Option<Vec<u8>>, crate::BoxError> {
            runs.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            assert_ne!(name, "client.js", "Bails' client is minified already");
            if !content_type.starts_with("text/javascript") {
                return Ok(None);
            }
            Ok(Some(
                bytes
                    .iter()
                    .copied()
                    .filter(|byte| !byte.is_ascii_whitespace())
                    .collect(),
            ))
        }
    }

    #[test]
    fn the_minifier_runs_once_for_each_asset_without_a_minified_form() {
        static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        static SAME_MORE: Asset = Asset::new(
            "shop/more.js",
            "text/javascript; charset=utf-8",
            b"export const more = 2;\n",
        );
        let mut assets = Assets::new();
        for asset in [&CART, &MORE, &MORE, &SAME_MORE, &LOGO, &CHUNK] {
            assets.add(asset);
        }
        let minifier = counting(&RUNS);
        assets.minify(true, Some(&minifier));

        // `MORE` once, though added twice and once more as another static of its URL, and `LOGO`, which it leaves;
        // not `CART`, which has its own, nor the chunk, nor Bails' client.
        assert_eq!(RUNS.load(std::sync::atomic::Ordering::Relaxed), 2);
        let form = assets.minified_form(&MORE).unwrap();
        assert_eq!(&assets.by_url[&form.url].bytes[..], b"exportconstmore=2;");
        assert_eq!(form.url, made("shop/more.js", b"exportconstmore=2;", false).0);
        assert_eq!(
            assets.minified_form(&CART).unwrap().url,
            made("shop/cart.js", b"export const cart=1;", false).0,
            "its own minified form, not the minifier's"
        );
        assert!(assets.minified_form(&LOGO).is_none());
        assert!(assets.minified_form(&CHUNK).is_none());
        assert!(assets.minified_form(&crate::app::client::CLIENT).is_none());
        each_url_is_of_its_bytes(&assets);
    }

    #[test]
    fn the_minifiers_forms_are_served_when_the_application_does_not_minify() {
        static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut assets = Assets::new();
        assets.add(&MORE);
        let minifier = counting(&RUNS);
        assets.minify(false, Some(&minifier));

        assert_eq!(RUNS.load(std::sync::atomic::Ordering::Relaxed), 1);
        let form = assets.minified_form(&MORE).unwrap();
        assert_eq!(&assets.by_url[&form.url].bytes[..], b"exportconstmore=2;");
        assert!(
            assets.minified_forms().is_empty(),
            "the head items keep the assets as written"
        );
        each_url_is_of_its_bytes(&assets);
    }

    #[test]
    fn a_failing_minifier_names_the_asset_and_its_error_and_no_content() {
        static SECRET: Asset = Asset::new("shop/secret.js", "text/javascript", b"const token = 'tok-5ec7e7';");
        let failing = |_: &str, _: &str, _: &[u8]| -> Result<Option<Vec<u8>>, crate::BoxError> {
            Err("unexpected end of input at 1:27".into())
        };
        let mut assets = Assets::new();
        assets.add(&SECRET);
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assets.minify(true, Some(&failing));
        }))
        .unwrap_err();
        let message = panic.downcast_ref::<String>().unwrap();
        assert_eq!(
            message,
            "the application's minifier failed on the asset `shop/secret.js`: unexpected end of input at 1:27"
        );
        assert!(!message.contains("tok-5ec7e7"), "{message}");
    }
}

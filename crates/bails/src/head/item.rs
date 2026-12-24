//! The items of a page's `<head>`: what each is, how it is written, and the checks every item passes before it is
//! written (#60, #182).

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::data::escape_json;
use crate::HtmlWriter;
use crate::ajax::HEAD_ATTRIBUTE;
use crate::app::base::{self, BasePath};

/// An item of a page's `<head>`, and of an Ajax answer's `head`: a script, a style sheet, a `<meta>`, a `<link>` or a
/// data block.
///
/// An item is always an element with a URL, a typed value or data, never code: no item holds an inline script or style, so a
/// page keeps a strict Content Security Policy (#183) whatever its components, the application's items
/// ([`AppBuilder::head`](crate::AppBuilder::head)) and its decorators ([`HeadDecorator`](crate::head::HeadDecorator))
/// ask for. The nonce of the page's policy is no part of an item: the page sets it when it writes the item.
///
/// ```
/// use bails::head::{CrossOrigin, HeadItem, Preload};
///
/// let chart = HeadItem::script("/assets/chart-9e107d9d.js");
/// let analytics = HeadItem::script("https://cdn.example.com/stats.js")
///     .classic()
///     .asynchronous()
///     .integrity("sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC")
///     .crossorigin(CrossOrigin::Anonymous);
/// let font = HeadItem::preload(Preload::Font, "/assets/inter-5d41402a.woff2");
/// let color = HeadItem::meta("theme-color", "#1f2a5c");
///
/// assert_eq!(chart.key(), "/assets/chart-9e107d9d.js");
/// assert_eq!(font.key(), "preload /assets/inter-5d41402a.woff2");
/// assert_eq!(color.key(), "name theme-color");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeadItem {
    /// What the item is.
    pub kind: HeadKind,
    /// The script's, the style sheet's or the link's URL; empty for a `<meta>` and a data block. A decorator may change it: the page
    /// checks it again before it writes it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rel: Option<LinkRel>,
    /// What a preload link fetches: its `as`.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    preload: Option<Preload>,
    /// A `<meta>`'s, a data block's or a [named](Self::named) style sheet's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    property: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) content: Option<String>,
    /// A classic script, not an ES module.
    #[serde(default, skip_serializing_if = "is_false")]
    classic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    defer: bool,
    #[serde(default, rename = "async", skip_serializing_if = "is_false")]
    asynchronous: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) media: Option<String>,
    /// The language of what a link leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hreflang: Option<Box<str>>,
    /// The content type of what a link leads to, or of a JSON block.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub(super) content_type: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sizes: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) integrity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) crossorigin: Option<CrossOrigin>,
    /// Written at the end of the `<body>`, not in the `<head>`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(super) body: bool,
    /// The place of the page it is written at (#1579); no part of an Ajax answer, whose client knows no places.
    #[serde(skip)]
    place: Option<Box<str>>,
    /// Its URL is a path within the application (#331), which the page has yet to write the base path in front of.
    #[serde(default, skip_serializing_if = "is_false")]
    in_app: bool,
    /// What is written before it (#1578); no part of an Ajax answer, which brings them as items of their own.
    #[serde(skip)]
    pub(super) needs: Vec<HeadItem>,
    /// In an Ajax answer: only for a page that lacks it (#1606), see [`is_kept`](Self::is_kept).
    #[serde(default, rename = "keep", skip_serializing_if = "is_false")]
    pub(super) kept: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl HeadItem {
    pub(super) fn new(kind: HeadKind, url: String) -> Self {
        Self {
            kind,
            url,
            rel: None,
            preload: None,
            name: None,
            property: None,
            content: None,
            classic: false,
            defer: false,
            asynchronous: false,
            media: None,
            hreflang: None,
            content_type: None,
            title: None,
            sizes: None,
            integrity: None,
            crossorigin: None,
            body: false,
            place: None,
            in_app: false,
            needs: Vec::new(),
            kept: false,
        }
    }

    /// The ES module at `url`: `<script type="module" src="<url>">`.
    pub fn script(url: impl Into<String>) -> Self {
        Self::new(HeadKind::Script, url.into())
    }

    /// The style sheet at `url`: `<link rel="stylesheet" href="<url>">`.
    pub fn style(url: impl Into<String>) -> Self {
        Self::new(HeadKind::Style, url.into())
    }

    /// The style sheet with a name, which a page has once whatever its URL (#1606): an Ajax answer's sheet of the same
    /// name and another URL takes the place of the page's, once it has loaded, as when the visitor picks another theme.
    /// One that does not load leaves the page's where it is.
    ///
    /// A page that asks for two sheets of one name fails in development; production writes the application's, or else
    /// the first, and warns. A named sheet loads on its own, never as a part of a [`Bundle`](crate::asset::Bundle). An
    /// item that is no style sheet stays as it is.
    ///
    /// ```
    /// use bails::HeadItem;
    ///
    /// let dark = HeadItem::style("/assets/dark.css").named("theme");
    ///
    /// assert_eq!(dark.key(), "style theme");
    /// ```
    pub fn named(mut self, name: impl Into<String>) -> Self {
        if self.kind == HeadKind::Style {
            self.name = Some(name.into());
        }
        self
    }

    /// A `<link rel="<rel>" href="<url>">`: an icon, a manifest, a connection to open early. A preload link needs to
    /// say what it fetches: [`preload`](Self::preload) makes one.
    pub fn link(rel: LinkRel, url: impl Into<String>) -> Self {
        let mut item = Self::new(HeadKind::Related, url.into());
        item.rel = Some(rel);
        item
    }

    /// A `<link rel="preload" as="<what>" href="<url>">`, which fetches `url` early. A font is always fetched with
    /// CORS, so a font's link gets `crossorigin="anonymous"`, without which the browser fetches it twice.
    pub fn preload(what: Preload, url: impl Into<String>) -> Self {
        let mut item = Self::link(LinkRel::Preload, url);
        item.preload = Some(what);
        if what == Preload::Font {
            item.crossorigin = Some(CrossOrigin::Anonymous);
        }
        item
    }

    /// The item with its URL a path within the application (#331), as `/site.css` or `/favicon.svg`, which the page
    /// writes with the [base path](crate::AppBuilder::base_path) in front: `/shop/site.css`. The path starts with one
    /// `/` and has no `.` or `..` segment. A `<meta>` or a data block, which has no URL, stays as it is.
    pub fn in_app(mut self) -> Self {
        self.in_app = self.kind != HeadKind::Meta && !self.is_data();
        self
    }

    /// Whether its URL is a path within the application, still without the base path (#331): see
    /// [`in_app`](Self::in_app).
    pub fn is_in_app(&self) -> bool {
        self.in_app
    }

    /// Writes `base` in front of the URL of an item [`in_app`](Self::in_app), once; what is wrong with its path.
    pub(crate) fn settle_path(&mut self, base: Option<&BasePath>) -> Result<(), String> {
        if std::mem::take(&mut self.in_app) {
            self.url = base::join_path(base, &self.url)?;
        }
        Ok(())
    }

    /// A `<meta name="<name>" content="<content>">`, as `viewport`, `description` or `theme-color`. A `<meta>` with
    /// `http-equiv` or `charset` has no item: the first would change what the answer's headers say, and the page writes
    /// the second.
    ///
    /// When a component an Ajax answer updates asks for the `<meta>` of a name the page has, with another content, the
    /// page's gets that content (#1606). So one component of the page asks for each: of several, the first has its
    /// say on the page, and the one updated last in the browser. The client never changes a `<meta>` whose name starts
    /// with `bails-`, as Bails' own do.
    pub fn meta(name: impl Into<String>, content: impl Into<String>) -> Self {
        let mut item = Self::new(HeadKind::Meta, String::new());
        item.name = Some(name.into());
        item.content = Some(content.into());
        item
    }

    /// A `<meta property="<property>" content="<content>">`, as Open Graph's `og:title`.
    pub fn meta_property(property: impl Into<String>, content: impl Into<String>) -> Self {
        let mut item = Self::new(HeadKind::Meta, String::new());
        item.property = Some(property.into());
        item.content = Some(content.into());
        item
    }

    /// A classic script instead of an ES module: `<script src="<url>">`, as an analytics library that is no module.
    pub fn classic(mut self) -> Self {
        self.classic = true;
        self
    }

    /// With `defer`: a classic script runs once the page is read, in order. A module is deferred already.
    pub fn defer(mut self) -> Self {
        self.set_defer(true);
        self
    }

    /// With `async`: the script runs as soon as it has loaded, in no given order.
    pub fn asynchronous(mut self) -> Self {
        self.set_async(true);
        self
    }

    /// With `media="<media>"`: the style sheet, or the link, applies to that media only.
    pub fn media(mut self, media: impl Into<String>) -> Self {
        self.media = Some(media.into());
        self
    }

    /// With `hreflang="<language>"`: the language of what the link leads to, as of the page's
    /// [other languages](LinkRel::Alternate): `es`, `pt-BR`, or `x-default` for the page that lets the visitor choose.
    /// It is part of the link's [key](Self::key), so one URL may be the page of two languages.
    pub fn hreflang(mut self, language: impl Into<String>) -> Self {
        self.hreflang = Some(language.into().into_boxed_str());
        self
    }

    /// With `type="<content type>"`: what the link leads to, as a feed's `application/rss+xml`.
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into().into_boxed_str());
        self
    }

    /// With `title="<title>"`: the name of what the link leads to, as a feed's.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into().into_boxed_str());
        self
    }

    /// With `sizes="<sizes>"`: an icon's, `32x32`, several separated by spaces, or `any`.
    pub fn sizes(mut self, sizes: impl Into<String>) -> Self {
        self.sizes = Some(sizes.into().into_boxed_str());
        self
    }

    /// With `integrity="<hashes>"`, Subresource Integrity: the browser runs or applies what `url` serves only when it
    /// has one of these hashes, one or more `sha256-`, `sha384-` or `sha512-` and the hash in base64, separated by
    /// spaces. Best for an item of another origin, a CDN's, with [`crossorigin`](Self::crossorigin).
    pub fn integrity(mut self, hashes: impl Into<String>) -> Self {
        self.integrity = Some(hashes.into());
        self
    }

    /// With `crossorigin`, or without it for `None`: how the browser fetches `url` from another origin.
    pub fn crossorigin(mut self, crossorigin: impl Into<Option<CrossOrigin>>) -> Self {
        self.crossorigin = crossorigin.into();
        self
    }

    /// Written at the end of the page's `<body>`, before `</body>`, instead of in its `<head>`. An Ajax answer's item
    /// goes there too.
    pub fn at_body_end(mut self) -> Self {
        self.set_body_end(true);
        self
    }

    /// Written where the page's template, or its layout, has `<bails:head-items place="…"/>` with this name (#1579),
    /// after the items sent there before it. A page without the place fails in development; production writes the item
    /// where it would go without one, and warns. An Ajax answer brings its items as those without a place, and an import
    /// map always goes before the page's first module.
    ///
    /// ```
    /// use bails::HeadItem;
    ///
    /// let stats = HeadItem::script("/assets/stats.js").at_place("scripts");
    ///
    /// assert_eq!(stats.place(), Some("scripts"));
    /// ```
    pub fn at_place(mut self, place: impl Into<String>) -> Self {
        self.set_place(Some(place.into()));
        self
    }

    /// The item needs `item`, as a classic script the library it calls (#1578): whoever asks for it asks for `item` too,
    /// and for what `item` needs, each written once and before what needs it, on pages and in Ajax answers. An item of
    /// an [asset](mod@crate::asset) brings what [`Asset::needs`](crate::asset::Asset::needs) names without this.
    ///
    /// `item` is written where it says, but never after what needs it: one that would come later in the page, as
    /// [at the end of the `<body>`](Self::at_body_end), moves to the place of the item that needs it. An
    /// [`async`](Self::asynchronous) script runs as soon as it has loaded, whatever was written before it.
    ///
    /// Items that need each other in a circle fail in development, and when the application is built if they are its
    /// own ([`AppBuilder::head`](crate::AppBuilder::head)); production writes them, and warns. An import map needs
    /// nothing.
    ///
    /// ```
    /// use bails::HeadItem;
    ///
    /// let library = HeadItem::script("/lib/charts.js").classic();
    /// let theme = HeadItem::script("/lib/charts-theme.js").classic().needs(library.clone());
    ///
    /// assert_eq!(theme.needed(), [library]);
    /// ```
    pub fn needs(mut self, item: HeadItem) -> Self {
        self.needs.push(item);
        self
    }

    /// The items it [needs](Self::needs).
    pub fn needed(&self) -> &[HeadItem] {
        &self.needs
    }

    /// Gives a script `defer`, or takes it away.
    pub fn set_defer(&mut self, defer: bool) {
        self.defer = defer;
    }

    /// Gives a script `async`, or takes it away.
    pub fn set_async(&mut self, asynchronous: bool) {
        self.asynchronous = asynchronous;
    }

    /// Moves the item to the end of the page's `<body>`, or back to its `<head>`.
    pub fn set_body_end(&mut self, body: bool) {
        self.body = body;
    }

    /// Moves the item to the place of the page with this name (#1579), or, with `None`, back to where it would go
    /// without one.
    pub fn set_place(&mut self, place: Option<String>) {
        self.place = place.map(String::into_boxed_str);
    }

    /// The name of the place of the page it is written at (#1579).
    pub fn place(&self) -> Option<&str> {
        self.place.as_deref()
    }

    /// A link's `rel`.
    pub fn rel(&self) -> Option<LinkRel> {
        self.rel
    }

    /// What a preload link fetches.
    pub fn preloads(&self) -> Option<Preload> {
        self.preload
    }

    /// A `<meta>`'s, a data block's or a [named](Self::named) style sheet's name.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// A `<meta>`'s property.
    pub fn property(&self) -> Option<&str> {
        self.property.as_deref()
    }

    /// A `<meta>`'s content, or a data block's JSON.
    pub fn content(&self) -> Option<&str> {
        self.content.as_deref()
    }

    /// Whether it is a classic script, not an ES module.
    pub fn is_classic(&self) -> bool {
        self.classic
    }

    /// Whether the script has `defer`.
    pub fn is_deferred(&self) -> bool {
        self.defer
    }

    /// Whether the script has `async`.
    pub fn is_async(&self) -> bool {
        self.asynchronous
    }

    /// The `media` of a style sheet or a link.
    pub fn media_query(&self) -> Option<&str> {
        self.media.as_deref()
    }

    /// The hashes of its `integrity`.
    pub fn integrity_hashes(&self) -> Option<&str> {
        self.integrity.as_deref()
    }

    /// Its `crossorigin`.
    pub fn cross_origin(&self) -> Option<CrossOrigin> {
        self.crossorigin
    }

    /// Whether it is written at the end of the `<body>`.
    pub fn is_at_body_end(&self) -> bool {
        self.body
    }

    /// Whether it is a script.
    pub fn is_script(&self) -> bool {
        self.kind == HeadKind::Script
    }

    /// Whether this item of an Ajax answer is only for a page that lacks its key, and changes none the page has
    /// (#1606): a `<meta>` or a [named](Self::named) style sheet that the application or a decorator brings to every
    /// answer, and no component the answer updates asked for.
    pub fn is_kept(&self) -> bool {
        self.kept
    }

    /// Whether an Ajax answer's item may change the one of its key the page has (#1606).
    pub(super) fn is_changeable(&self) -> bool {
        self.kind == HeadKind::Meta || (self.kind == HeadKind::Style && self.name.is_some())
    }

    /// The item's key, which a page has once, the value of its element's `data-bails-head` ([`HEAD_ATTRIBUTE`]): the
    /// URL of a script or a style sheet, `style <name>` for a [named](Self::named) one, `<rel> <url>` for a link, with
    /// ` <hreflang>` after it when it has one, `name <name>` or `property <property>` for a `<meta>`, `<type> <name>`
    /// for a data block and `type importmap` for the import map. A URL holds no space, so the keys of the kinds never
    /// meet.
    pub fn key(&self) -> Cow<'_, str> {
        match self.key_parts() {
            (None, value, _) => Cow::Borrowed(value),
            (Some(prefix), value, None) => Cow::Owned(format!("{prefix} {value}")),
            (Some(prefix), value, Some(language)) => Cow::Owned(format!("{prefix} {value} {language}")),
        }
    }

    /// The key in its parts, without making it.
    fn key_parts(&self) -> (Option<&str>, &str, Option<&str>) {
        match self.kind {
            HeadKind::Style => match &self.name {
                Some(name) => (Some("style"), name, None),
                None => (None, &self.url, None),
            },
            HeadKind::Script => (None, &self.url, None),
            HeadKind::Related => (
                Some(self.rel.map_or("link", LinkRel::as_str)),
                &self.url,
                self.hreflang.as_deref(),
            ),
            HeadKind::Meta => match (&self.name, &self.property) {
                (Some(name), _) => (Some("name"), name, None),
                (None, Some(property)) => (Some("property"), property, None),
                (None, None) => (Some("name"), "", None),
            },
            HeadKind::ImportMap => (Some("type"), "importmap", None),
            HeadKind::Json | HeadKind::SpeculationRules => {
                (Some(self.data_type()), self.name.as_deref().unwrap_or_default(), None)
            }
        }
    }

    /// Whether `other` has the item's key, and a URL relative to the same path (#331).
    pub(crate) fn same_key(&self, other: &Self) -> bool {
        self.in_app == other.in_app && self.key_parts() == other.key_parts()
    }

    /// Whether `other`, of the same key, differs in what keeps the page safe or the item working: its kind, its
    /// integrity, its `crossorigin`, module against classic, a named style sheet's URL, or a data block's data. Neither
    /// may silently take the other's place (#182).
    pub(crate) fn conflicts(&self, other: &Self) -> bool {
        self.kind != other.kind
            || self.integrity != other.integrity
            || self.crossorigin != other.crossorigin
            || self.classic != other.classic
            || (self.kind == HeadKind::Style && self.url != other.url)
            || (self.is_data() && self.content != other.content)
    }

    /// The item without its URL, its integrity and its place: what a bundle's part's item must agree on with the
    /// bundle's to be written as the bundle (#182).
    pub(crate) fn shape(&self) -> HeadItem {
        HeadItem {
            url: String::new(),
            integrity: None,
            body: false,
            place: None,
            in_app: false,
            needs: Vec::new(),
            ..self.clone()
        }
    }

    /// Gives the item `integrity`, in place of any it had.
    pub(crate) fn set_integrity(&mut self, integrity: String) {
        self.integrity = Some(integrity);
    }

    /// Checks what the page writes of the item: its URL, of no scheme or `http` and `https` only, without user name,
    /// backslash, space or control character; its integrity's form; a preload link's `as`; a `<meta>`'s name. Gives
    /// what is wrong.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.in_app
            && let Some(problem) = bails_template::template::app_path_problem(&self.url)
        {
            return Err(problem);
        }
        if let Some(place) = &self.place {
            check_name("place", place)?;
        }
        if self.kind == HeadKind::ImportMap && !self.needs.is_empty() {
            return Err("an import map goes before the page's modules, so it needs no other item".into());
        }
        for needed in &self.needs {
            needed.check()?;
        }
        if self.kind == HeadKind::Style
            && let Some(name) = &self.name
        {
            check_name("style sheet", name)?;
        }
        match self.kind {
            HeadKind::Script | HeadKind::Style | HeadKind::Related => check_url(&self.url)?,
            HeadKind::Meta => {
                let named = match (&self.name, &self.property) {
                    (Some(name), None) | (None, Some(name)) => name,
                    _ => return Err("a <meta> has a name or a property, not both".into()),
                };
                check_name("<meta>", named)?;
                if named.eq_ignore_ascii_case("http-equiv") || named.eq_ignore_ascii_case("charset") {
                    return Err(format!("a <meta> named `{named}` is not a head item"));
                }
            }
            HeadKind::Json | HeadKind::ImportMap | HeadKind::SpeculationRules => return self.check_data(),
        }
        if self.kind == HeadKind::Related {
            match self.rel {
                Some(LinkRel::Preload) if self.preload.is_none() => {
                    return Err("a preload link says what it fetches: make it with `HeadItem::preload`".into());
                }
                None => return Err("a link has a `rel`".into()),
                _ => {}
            }
        }
        if let Some(integrity) = &self.integrity {
            check_integrity(integrity)?;
        }
        let described = [&self.hreflang, &self.content_type, &self.title, &self.sizes];
        if self.kind != HeadKind::Related && described.iter().any(|text| text.is_some()) {
            return Err("`hreflang`, `type`, `title` and `sizes` are a link's".into());
        }
        let allowed: [(&Option<Box<str>>, &str); 3] =
            [(&self.hreflang, "-"), (&self.content_type, "/+-._"), (&self.sizes, " ")];
        for (text, others) in allowed {
            if let Some(text) = text
                && (text.is_empty() || !text.chars().all(|c| c.is_ascii_alphanumeric() || others.contains(c)))
            {
                return Err(format!(
                    "`{}` is no language, content type or sizes of a link",
                    text.escape_debug()
                ));
            }
        }
        let texts = [self.media.as_deref(), self.content.as_deref(), self.title.as_deref()];
        for text in texts.into_iter().flatten() {
            if text.chars().any(char::is_control) {
                return Err(format!("`{}` holds a control character", text.escape_debug()));
            }
        }
        Ok(())
    }

    /// The item's element, as the page writes it, without the nonce: for a test that adds the items of an Ajax answer to
    /// its copy of the page, as the client does.
    pub fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        self.write(&mut out, None);
        out.into_string()
    }

    /// Writes the item's element, as the page has it: its attributes, then its key, `data-bails-head="<key>"`, then
    /// `nonce`, the answer's, on a script, a style sheet or a preload link when the page renders under a Content
    /// Security Policy (#183).
    pub(crate) fn write(&self, out: &mut HtmlWriter, nonce: Option<&str>) {
        if self.is_data() {
            out.markup("<script");
            out.attribute("type", self.data_type());
            out.attribute(HEAD_ATTRIBUTE, &self.key());
            // The policy governs the import map and the speculation rules, not data the browser does not read (#1386).
            if self.kind != HeadKind::Json
                && let Some(nonce) = nonce
            {
                out.attribute("nonce", nonce);
            }
            out.markup(">");
            out.push_raw(&escape_json(self.content.as_deref().unwrap_or_default()));
            out.markup("</script>");
            return;
        }
        let fetches = match self.kind {
            HeadKind::Script => {
                out.markup(if self.classic {
                    "<script"
                } else {
                    "<script type=\"module\""
                });
                out.attribute("src", &self.url);
                if self.defer {
                    out.markup(" defer");
                }
                if self.asynchronous {
                    out.markup(" async");
                }
                true
            }
            HeadKind::Style => {
                out.markup("<link rel=\"stylesheet\"");
                out.attribute("href", &self.url);
                true
            }
            HeadKind::Related => {
                let rel = self.rel.unwrap_or(LinkRel::Preload);
                out.markup("<link");
                out.attribute("rel", rel.as_str());
                out.attribute("href", &self.url);
                if let Some(what) = self.preload {
                    out.attribute("as", what.as_str());
                }
                for (name, value) in [
                    ("hreflang", &self.hreflang),
                    ("type", &self.content_type),
                    ("title", &self.title),
                    ("sizes", &self.sizes),
                ] {
                    if let Some(value) = value {
                        out.attribute(name, value);
                    }
                }
                matches!(rel, LinkRel::Preload | LinkRel::ModulePreload)
            }
            HeadKind::Meta => {
                out.markup("<meta");
                match (&self.name, &self.property) {
                    (Some(name), _) => out.attribute("name", name),
                    (None, Some(property)) => out.attribute("property", property),
                    (None, None) => {}
                }
                out.attribute("content", self.content.as_deref().unwrap_or_default());
                false
            }
            HeadKind::Json | HeadKind::ImportMap | HeadKind::SpeculationRules => unreachable!("written above"),
        };
        if let Some(media) = &self.media {
            out.attribute("media", media);
        }
        if let Some(integrity) = &self.integrity {
            out.attribute("integrity", integrity);
        }
        if let Some(crossorigin) = self.crossorigin {
            out.attribute("crossorigin", crossorigin.as_str());
        }
        out.attribute(HEAD_ATTRIBUTE, &self.key());
        if fetches && let Some(nonce) = nonce {
            out.attribute("nonce", nonce);
        }
        out.markup(match self.kind {
            HeadKind::Script => "></script>",
            _ => ">",
        });
    }
}

/// What a [`HeadItem`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum HeadKind {
    /// A script: `<script type="module" src="<url>">`, or `<script src="<url>">` for a classic one.
    Script,
    /// A style sheet: `<link rel="stylesheet" href="<url>">`.
    Style,
    /// A `<link rel="<rel>" href="<url>">` to a related resource, other than a style sheet: `"link"` in an Ajax
    /// answer.
    #[serde(rename = "link")]
    Related,
    /// A `<meta name="<name>" content="<content>">`, or with `property`.
    Meta,
    /// JSON data: `<script type="application/ld+json">`.
    Json,
    /// The page's import map: `<script type="importmap">`.
    ImportMap,
    /// Speculation rules: `<script type="speculationrules">`.
    SpeculationRules,
}

/// The `rel` of a [`HeadItem::link`]. A style sheet is a [`HeadItem::style`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum LinkRel {
    /// `icon`: the page's icon.
    Icon,
    /// `apple-touch-icon`: the icon of the page on a phone's home screen.
    #[serde(rename = "apple-touch-icon")]
    AppleTouchIcon,
    /// `manifest`: the web application's manifest.
    Manifest,
    /// `preconnect`: opens the connection to an origin early.
    Preconnect,
    /// `dns-prefetch`: looks an origin's name up early.
    #[serde(rename = "dns-prefetch")]
    DnsPrefetch,
    /// `preload`: fetches what the page needs soon; made with [`HeadItem::preload`].
    Preload,
    /// `modulepreload`: fetches an ES module, and those it imports, early.
    #[serde(rename = "modulepreload")]
    ModulePreload,
    /// `canonical`: the page's URL to index.
    Canonical,
    /// `alternate`: the page in another [language](HeadItem::hreflang), or as another
    /// [type](HeadItem::content_type), as a feed.
    Alternate,
    /// `next`: the next page of a series.
    Next,
    /// `prev`: the page before in a series.
    Prev,
    /// `search`: the description of the site's search, of type `application/opensearchdescription+xml`.
    Search,
    /// `license`: the license of the page's content.
    License,
    /// `author`: who wrote the page.
    Author,
    /// `help`: the page's help.
    Help,
}

impl LinkRel {
    /// The value of `rel`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Icon => "icon",
            Self::AppleTouchIcon => "apple-touch-icon",
            Self::Manifest => "manifest",
            Self::Preconnect => "preconnect",
            Self::DnsPrefetch => "dns-prefetch",
            Self::Preload => "preload",
            Self::ModulePreload => "modulepreload",
            Self::Canonical => "canonical",
            Self::Alternate => "alternate",
            Self::Next => "next",
            Self::Prev => "prev",
            Self::Search => "search",
            Self::License => "license",
            Self::Author => "author",
            Self::Help => "help",
        }
    }

    /// The `rel` of this value; `None` for another one, as `stylesheet`.
    pub fn parse(rel: &str) -> Option<Self> {
        [
            Self::Icon,
            Self::AppleTouchIcon,
            Self::Manifest,
            Self::Preconnect,
            Self::DnsPrefetch,
            Self::Preload,
            Self::ModulePreload,
            Self::Canonical,
            Self::Alternate,
            Self::Next,
            Self::Prev,
            Self::Search,
            Self::License,
            Self::Author,
            Self::Help,
        ]
        .into_iter()
        .find(|known| known.as_str().eq_ignore_ascii_case(rel))
    }
}

/// What a preload link fetches: its `as`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Preload {
    /// A classic script.
    Script,
    /// A style sheet.
    Style,
    /// A font, which the browser fetches with CORS.
    Font,
    /// An image.
    Image,
    /// What a script fetches.
    Fetch,
}

impl Preload {
    /// The value of `as`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Script => "script",
            Self::Style => "style",
            Self::Font => "font",
            Self::Image => "image",
            Self::Fetch => "fetch",
        }
    }

    /// The `as` of this value; `None` for another one.
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Script, Self::Style, Self::Font, Self::Image, Self::Fetch]
            .into_iter()
            .find(|known| known.as_str().eq_ignore_ascii_case(value))
    }
}

/// The `crossorigin` of an item: how the browser fetches its URL from another origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CrossOrigin {
    /// `anonymous`: with CORS, without cookies.
    Anonymous,
    /// `use-credentials`: with CORS and cookies.
    UseCredentials,
}

impl CrossOrigin {
    /// The value of `crossorigin`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anonymous => "anonymous",
            Self::UseCredentials => "use-credentials",
        }
    }

    /// The `crossorigin` of this value: an empty one, as the browser reads it, is `anonymous`; `None` for another one.
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty() || value.eq_ignore_ascii_case("anonymous") {
            Some(Self::Anonymous)
        } else if value.eq_ignore_ascii_case("use-credentials") {
            Some(Self::UseCredentials)
        } else {
            None
        }
    }
}

/// Checks an item's URL: no space, control character or backslash anywhere, which browsers drop or read as `/`; a
/// scheme, read with its `%`-escapes decoded, of `http` or `https` only, followed by `//`; and a host, without a user
/// name, after `//`, as in `//cdn.example.com/a.js`. So no `data:`, `blob:` or `javascript:` URL turns an item into
/// inline code.
pub(crate) fn check_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("an item's URL is empty".into());
    }
    if url.bytes().any(|byte| byte <= b' ' || byte == 0x7f || byte == b'\\') {
        return Err(format!(
            "the URL `{}` holds a space, a control character or a backslash",
            url.escape_debug()
        ));
    }
    let end = url.find(['/', '?', '#']).unwrap_or(url.len());
    let start = decode(&url[..end]);
    if let Some(colon) = start.iter().position(|byte| *byte == b':') {
        let scheme = &start[..colon];
        let web = scheme.eq_ignore_ascii_case(b"http") || scheme.eq_ignore_ascii_case(b"https");
        if !web || url[..end].len() != colon + 1 || !url[end..].starts_with("//") {
            return Err(format!(
                "the URL `{url}` has another scheme than `http://` or `https://`: an item is never inline code"
            ));
        }
        check_authority(url, &url[end + 2..])
    } else if let Some(rest) = url.strip_prefix("//") {
        check_authority(url, rest)
    } else {
        Ok(())
    }
}

/// Checks a URL a component listener writes into an attribute (#181), by the rules of [`check_url`]: no space, control
/// character or backslash anywhere; a scheme, read with its `%`-escapes decoded, of `http` or `https` followed by `//`
/// and a host without a user name, of `mailto` or `tel`, or none; and `data:` only of an `image/` type, for an image.
/// Gives what is wrong, without the URL, which is never logged.
pub(crate) fn check_attribute_url(url: &str, image: bool) -> Result<(), &'static str> {
    if url.bytes().any(|byte| byte <= b' ' || byte == 0x7f || byte == b'\\') {
        return Err("its URL holds a space, a control character or a backslash");
    }
    let end = url.find(['/', '?', '#']).unwrap_or(url.len());
    let start = decode(&url[..end]);
    let Some(colon) = start.iter().position(|byte| *byte == b':') else {
        return url.strip_prefix("//").map_or(Ok(()), check_link_host);
    };
    let (scheme, after) = (&start[..colon], &start[colon + 1..]);
    if scheme.eq_ignore_ascii_case(b"http") || scheme.eq_ignore_ascii_case(b"https") {
        if url[..end].len() != colon + 1 || !url[end..].starts_with("//") {
            return Err("its URL has a web scheme without `//` and a host");
        }
        check_link_host(&url[end + 2..])
    } else if scheme.eq_ignore_ascii_case(b"mailto") || scheme.eq_ignore_ascii_case(b"tel") {
        Ok(())
    } else if scheme.eq_ignore_ascii_case(b"data") {
        if image && after.eq_ignore_ascii_case(b"image") && url[end..].starts_with('/') {
            Ok(())
        } else {
            Err("a `data:` URL is only an image's, of an `image/` type")
        }
    } else {
        Err("its URL's scheme is none of `http`, `https`, `mailto` and `tel`")
    }
}

/// Checks the host at the start of `rest`, after a URL's `//`: there is one, without a user name.
fn check_link_host(rest: &str) -> Result<(), &'static str> {
    let host = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if host.is_empty() {
        Err("its URL has no host")
    } else if host.contains('@') {
        Err("its URL has a user name")
    } else {
        Ok(())
    }
}

/// Checks the host of `url`, at the start of `rest`: there is one, without a user name.
fn check_authority(url: &str, rest: &str) -> Result<(), String> {
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.is_empty() {
        return Err(format!("the URL `{url}` has no host"));
    }
    if authority.contains('@') {
        return Err(format!("the URL `{url}` has a user name"));
    }
    Ok(())
}

/// Checks the name of a `<meta>`, of a data block or of a place.
pub(super) fn check_name(what: &str, name: &str) -> Result<(), String> {
    let known = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'-');
    if name.is_empty() || !name.bytes().all(known) {
        return Err(format!(
            "the {what}'s name `{}` holds other characters than ASCII letters, digits, `:`, `.`, `_` and `-`",
            name.escape_debug()
        ));
    }
    Ok(())
}

/// `text` with its `%`-escapes decoded, as bytes.
fn decode(text: &str) -> Cow<'_, [u8]> {
    if text.contains('%') {
        Cow::Owned(percent_encoding::percent_decode_str(text).collect())
    } else {
        Cow::Borrowed(text.as_bytes())
    }
}

/// Checks the form of an `integrity`: one or more `sha256-`, `sha384-` or `sha512-` and a hash in base64, separated by
/// spaces.
pub(super) fn check_integrity(integrity: &str) -> Result<(), String> {
    let wrong = || {
        format!(
            "the integrity `{}` is not one or more `sha256-`, `sha384-` or `sha512-` and a hash in base64, separated \
             by spaces",
            integrity.escape_debug()
        )
    };
    let mut hashes = integrity.split(' ').filter(|hash| !hash.is_empty()).peekable();
    if hashes.peek().is_none() {
        return Err(wrong());
    }
    for hash in hashes {
        let digest = ["sha256-", "sha384-", "sha512-"]
            .iter()
            .find_map(|prefix| hash.strip_prefix(prefix))
            .ok_or_else(wrong)?;
        let bare = digest.trim_end_matches('=');
        if bare.is_empty()
            || digest.len() - bare.len() > 2
            || !bare
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_'))
        {
            return Err(wrong());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRI: &str = "sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC";

    fn written(item: &HeadItem, nonce: Option<&str>) -> String {
        let mut out = HtmlWriter::new();
        item.write(&mut out, nonce);
        out.into_string()
    }

    #[test]
    fn a_link_says_the_language_the_type_the_title_and_the_sizes_of_what_it_leads_to() {
        let spanish = HeadItem::link(LinkRel::Alternate, "https://example.com/es").hreflang("es");
        assert_eq!(
            written(&spanish, Some("n")),
            "<link rel=\"alternate\" href=\"https://example.com/es\" hreflang=\"es\" \
             data-bails-head=\"alternate https://example.com/es es\">"
        );
        let default = HeadItem::link(LinkRel::Alternate, "https://example.com/es").hreflang("x-default");
        assert!(!spanish.same_key(&default));
        assert!(spanish.same_key(&spanish.clone().title("Inicio")));

        let feed = HeadItem::link(LinkRel::Alternate, "/news.xml")
            .content_type("application/rss+xml")
            .title("News & \"offers\"");
        assert_eq!(feed.check(), Ok(()));
        assert_eq!(
            written(&feed, None),
            "<link rel=\"alternate\" href=\"/news.xml\" type=\"application/rss+xml\" \
             title=\"News &amp; &quot;offers&quot;\" data-bails-head=\"alternate /news.xml\">"
        );
        let icon = HeadItem::link(LinkRel::Icon, "/icon.png").sizes("16x16 32x32");
        assert_eq!(icon.check(), Ok(()));
        assert_eq!(
            serde_json::from_str::<HeadItem>(&serde_json::to_string(&feed).unwrap()).unwrap(),
            feed
        );

        for wrong in [
            icon.clone().hreflang("es es"),
            icon.clone().hreflang(""),
            icon.clone().content_type("text/html; x"),
            icon.clone().sizes("32,32"),
            icon.title("a\nb"),
            HeadItem::style("/a.css").title("Dark"),
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_elements_of_the_items_carry_their_keys() {
        assert_eq!(
            written(&HeadItem::style("/a.css?v=1&b=2"), None),
            "<link rel=\"stylesheet\" href=\"/a.css?v=1&amp;b=2\" data-bails-head=\"/a.css?v=1&amp;b=2\">"
        );
        assert_eq!(
            written(&HeadItem::script("/a.js"), Some("n0+/=")),
            "<script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\" nonce=\"n0+/=\"></script>"
        );
    }

    #[test]
    fn each_kind_is_written_with_its_attributes() {
        let script = HeadItem::script("https://cdn.example.com/a.js")
            .classic()
            .defer()
            .asynchronous()
            .integrity(SRI)
            .crossorigin(CrossOrigin::Anonymous);
        assert_eq!(
            written(&script, Some("n")),
            format!(
                "<script src=\"https://cdn.example.com/a.js\" defer async integrity=\"{SRI}\" \
                 crossorigin=\"anonymous\" data-bails-head=\"https://cdn.example.com/a.js\" nonce=\"n\"></script>"
            )
        );
        assert_eq!(
            written(&HeadItem::style("/print.css").media("print"), Some("n")),
            "<link rel=\"stylesheet\" href=\"/print.css\" media=\"print\" data-bails-head=\"/print.css\" nonce=\"n\">"
        );
        assert_eq!(
            written(&HeadItem::preload(Preload::Font, "/a.woff2"), Some("n")),
            "<link rel=\"preload\" href=\"/a.woff2\" as=\"font\" crossorigin=\"anonymous\" \
             data-bails-head=\"preload /a.woff2\" nonce=\"n\">"
        );
        assert_eq!(
            written(&HeadItem::link(LinkRel::Icon, "/favicon.svg"), Some("n")),
            "<link rel=\"icon\" href=\"/favicon.svg\" data-bails-head=\"icon /favicon.svg\">",
            "an icon fetches nothing a nonce allows"
        );
        assert_eq!(
            written(&HeadItem::meta("description", "Fish & \"chips\""), Some("n")),
            "<meta name=\"description\" content=\"Fish &amp; &quot;chips&quot;\" data-bails-head=\"name description\">"
        );
        assert_eq!(
            written(&HeadItem::meta_property("og:title", "<b>"), None),
            "<meta property=\"og:title\" content=\"&lt;b&gt;\" data-bails-head=\"property og:title\">"
        );
    }

    #[test]
    fn an_item_is_written_as_the_protocol_says() {
        assert_eq!(
            serde_json::to_value([HeadItem::script("/a.js"), HeadItem::style("/a.css")]).unwrap(),
            serde_json::json!([{ "kind": "script", "url": "/a.js" }, { "kind": "style", "url": "/a.css" }])
        );
        let items = [
            HeadItem::script("/b.js").classic().asynchronous().at_body_end(),
            HeadItem::preload(Preload::Font, "/a.woff2"),
            HeadItem::meta("theme-color", "#fff"),
        ];
        let json = serde_json::to_value(&items).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                { "kind": "script", "url": "/b.js", "classic": true, "async": true, "body": true },
                { "kind": "link", "url": "/a.woff2", "rel": "preload", "as": "font", "crossorigin": "anonymous" },
                { "kind": "meta", "name": "theme-color", "content": "#fff" }
            ])
        );
        assert_eq!(serde_json::from_value::<Vec<HeadItem>>(json).unwrap(), items);
    }

    #[test]
    fn the_kinds_keys_never_meet() {
        assert!(HeadItem::script("/a").same_key(&HeadItem::style("/a")));
        assert!(!HeadItem::style("/a").same_key(&HeadItem::preload(Preload::Style, "/a")));
        assert!(!HeadItem::meta("a", "1").same_key(&HeadItem::meta_property("a", "1")));
        assert!(HeadItem::meta("a", "1").same_key(&HeadItem::meta("a", "2")));
    }

    #[test]
    fn what_keeps_the_page_safe_conflicts() {
        let plain = HeadItem::script("/a.js");
        assert!(!plain.conflicts(&plain.clone().defer().at_body_end()));
        assert!(plain.conflicts(&plain.clone().integrity(SRI)));
        assert!(plain.conflicts(&plain.clone().crossorigin(CrossOrigin::Anonymous)));
        assert!(plain.conflicts(&plain.clone().classic()));
        assert!(plain.conflicts(&HeadItem::style("/a.js")));
        assert!(!HeadItem::meta("a", "1").conflicts(&HeadItem::meta("a", "2")));
    }

    #[test]
    fn web_and_relative_urls_pass() {
        for url in [
            "/a.js",
            "a.js",
            "./a.js",
            "../a/b.js?x=1#y",
            "https://cdn.example.com/a.js",
            "HTTP://cdn.example.com:8080/a.js",
            "//cdn.example.com/a.js",
            "/a:b.js",
            "?a:b",
        ] {
            assert_eq!(check_url(url), Ok(()), "{url}");
        }
    }

    #[test]
    fn urls_that_could_be_code_or_elsewhere_are_refused() {
        for url in [
            "",
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "java%73cript:alert(1)",
            "%6Aavascript:alert(1)",
            "data:text/javascript,alert(1)",
            "blob:https://example.com/x",
            "vbscript:x",
            " /a.js",
            "/a.js\n",
            "java\tscript:alert(1)",
            "/\\evil.com/a.js",
            "\\\\evil.com/a.js",
            "https://user@evil.com/a.js",
            "//user:pw@evil.com/a.js",
            "https:/evil.com/a.js",
            "https:evil.com/a.js",
            "ht%74ps://evil.com/a.js",
            "https:///a.js",
            "//",
            "a:b",
        ] {
            assert!(check_url(url).is_err(), "{url:?}");
        }
    }

    #[test]
    fn a_listener_writes_links_of_the_web_mail_and_phone_and_images_as_data() {
        for url in [
            "",
            "/a",
            "a?b#c",
            "#top",
            "https://example.com/a",
            "HTTP://example.com:8080/",
            "//example.com/a",
            "mailto:a@example.com",
            "tel:+50760000000",
            "/a:b",
        ] {
            assert_eq!(check_attribute_url(url, false), Ok(()), "{url}");
        }
        assert_eq!(check_attribute_url("data:image/png;base64,AAAA", true), Ok(()));
        assert_eq!(check_attribute_url("DATA:Image/webp;base64,AAAA", true), Ok(()));
    }

    #[test]
    fn a_listener_writes_no_link_that_could_be_code() {
        for (url, image) in [
            ("javascript:alert(1)", false),
            ("JavaScript:alert(1)", true),
            ("java%73cript:alert(1)", false),
            ("java\tscript:alert(1)", false),
            ("vbscript:x", false),
            ("blob:https://example.com/x", true),
            ("data:image/png;base64,AAAA", false),
            ("data:text/html,x", true),
            ("data:image", true),
            ("/\\evil.com", false),
            (" /a", false),
            ("/a\n", false),
            ("https://user@evil.com/", false),
            ("//user:pw@evil.com/", false),
            ("https:evil.com", false),
            ("https:///a", false),
            ("//", false),
        ] {
            assert!(check_attribute_url(url, image).is_err(), "{url:?}");
        }
    }

    #[test]
    fn integrity_has_its_form() {
        for good in [
            SRI,
            "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=",
            "sha512-z4PhNX7vuL3xVChQ1m2AB9Yg5AULVxXcg/SpIdNs6c5H0NE8XYXysP+DGNKHfuwvY7kxvUdBeoGlODJ6+SfaPg== sha384-abc",
        ] {
            assert_eq!(check_integrity(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            " ",
            "md5-abc",
            "sha384-",
            "sha384-abc===",
            "sha384-a\"b",
            "sha384-abc?ct=application/javascript",
            "sha384-abc\tsha256-def",
        ] {
            assert!(check_integrity(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn items_are_checked() {
        assert_eq!(HeadItem::preload(Preload::Script, "/a.js").check(), Ok(()));
        assert!(HeadItem::link(LinkRel::Preload, "/a.js").check().is_err(), "no `as`");
        assert!(HeadItem::meta("http-equiv", "refresh").check().is_err());
        assert!(HeadItem::meta("Charset", "utf-8").check().is_err());
        assert!(HeadItem::meta("a b", "x").check().is_err());
        assert!(HeadItem::meta("", "x").check().is_err());
        assert!(HeadItem::meta("a", "x\u{0}").check().is_err());
        assert!(HeadItem::style("/a.css").media("print\n").check().is_err());
        assert!(HeadItem::script("/a.js").integrity("sha1-abc").check().is_err());
        assert!(HeadItem::script("data:,x").check().is_err());
        assert_eq!(HeadItem::meta("og:a.b_c-d", "x").check(), Ok(()));
    }

    #[test]
    fn rels_and_preloads_and_crossorigins_read_their_values() {
        assert_eq!(LinkRel::parse("ModulePreload"), Some(LinkRel::ModulePreload));
        assert_eq!(LinkRel::parse("stylesheet"), None);
        assert_eq!(Preload::parse("font"), Some(Preload::Font));
        assert_eq!(CrossOrigin::parse(""), Some(CrossOrigin::Anonymous));
        assert_eq!(CrossOrigin::parse("use-credentials"), Some(CrossOrigin::UseCredentials));
        assert_eq!(CrossOrigin::parse("x"), None);
    }
}

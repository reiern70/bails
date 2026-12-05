//! The scripts and style sheets the components of a page need in its `<head>` (#60), after Wicket's `renderHead`.
//!
//! A component names them in [`Component::head`](crate::Component::head), called for each component the page renders:
//! [`Head::script`] for an ES module, [`Head::style`] for a style sheet. Each item's key is its URL: the page writes
//! each one once, in the order first asked, wherever the component is and however many times it appears, before
//! `</head>` and after the JavaScript client, with the attribute `data-bails-head="<url>"` ([`HEAD_ATTRIBUTE`]) so the
//! client knows what the page has. An Ajax answer brings the items of the components it updates
//! ([`AjaxResponse::head`](crate::AjaxResponse::head)); the client adds those the page lacks and waits for them to load
//! before it applies the updates and the calls.
//!
//! Items are URLs, never inline code, so pages keep a strict Content Security Policy (#183). Each element carries the
//! answer's nonce, `nonce="…"`, so an item of another origin, a CDN's, loads under the policy too; the client sets the
//! page's nonce on the elements of the items an Ajax answer brings. A mounted resource (#26) gives the URL
//! ([`Head::url_of_resource`]), best with a hash of its content in it, so browsers keep it for long.
//!
//! A template adds to the head too, with `<bails:head>` (#36): its style sheets and modules are items as these, and the
//! rest, such as the page's `<title>`, is markup the page writes among the items, in the order first asked, once per
//! template however many times it renders. An Ajax answer brings only the items.
//!
//! ```
//! use bails::{Component, Head, Markup, RenderContext, Result};
//!
//! /// A chart, drawn by its own script in the browser.
//! struct Chart;
//!
//! impl<S> Component<S> for Chart {
//!     fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
//!         cx.open_tag(markup);
//!         cx.close_tag(markup);
//!         Ok(())
//!     }
//!
//!     fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
//!         head.style("/assets/chart-5d41402a.css");
//!         head.script("/assets/chart-9e107d9d.js");
//!         Ok(())
//!     }
//! }
//!
//! let mut head = Head::new();
//! Component::<()>::head(&Chart, &(), &mut head).unwrap();
//! Component::<()>::head(&Chart, &(), &mut head).unwrap();
//! assert_eq!(head.items().len(), 2);
//! ```

use serde::{Deserialize, Serialize};

use crate::ajax::HEAD_ATTRIBUTE;
use crate::app::routes::Routes;
use crate::{Error, ErrorKind, HtmlWriter, Resource, Result};

/// The scripts and style sheets the components of a page, or of an Ajax answer, asked for: each URL once, in the order
/// first asked. See the [module](self).
#[derive(Clone, Default)]
pub struct Head<'r> {
    items: Vec<HeadItem>,
    /// The markup of the templates' `<bails:head>`s (#36): each with its key, and how many items were asked for before
    /// it, so the page writes it among them in the order first asked.
    markup: Vec<HeadMarkup>,
    /// Where the application's resources are mounted; none outside an application.
    routes: Option<&'r Routes>,
}

/// Markup of a template's `<bails:head>` (#36).
#[derive(Clone, Debug)]
struct HeadMarkup {
    /// Where it is in its template, `layout.html:4:1`: the page writes it once.
    key: &'static str,
    html: String,
    /// How many items come before it.
    after: usize,
}

impl<'r> Head<'r> {
    /// An empty head, outside an application, as for a test of a component alone.
    pub fn new() -> Self {
        Self::default()
    }

    /// Knows from now on where the application's resources are mounted.
    pub(crate) fn set_routes(&mut self, routes: &'r Routes) {
        self.routes = Some(routes);
    }

    /// Asks for the ES module at `url`: `<script type="module" src="<url>">`. Nothing changes when the head has an
    /// item with that URL already.
    pub fn script(&mut self, url: impl Into<String>) -> &mut Self {
        self.add(HeadItem::script(url))
    }

    /// Asks for the style sheet at `url`: `<link rel="stylesheet" href="<url>">`. Nothing changes when the head has an
    /// item with that URL already.
    pub fn style(&mut self, url: impl Into<String>) -> &mut Self {
        self.add(HeadItem::style(url))
    }

    /// Asks for `item`, unless the head has an item with its key, its URL, already: the first one asked stays where it
    /// is.
    pub fn add(&mut self, item: HeadItem) -> &mut Self {
        if !self.items.iter().any(|other| other.key() == item.key()) {
            self.items.push(item);
        }
        self
    }

    /// The URL of resource `R` with `params` (#26), for an item: a module or a style sheet the application mounted.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when `R` is not mounted, when `params` do not fit its path,
    /// or outside an application, as in a test of a component alone.
    pub fn url_of_resource<R: Resource>(&self, params: &R::Params) -> Result<String> {
        let routes = self.routes.ok_or_else(|| {
            Error::new(
                ErrorKind::Internal,
                "the URLs of resources are known only in an application's pages",
            )
        })?;
        routes.url_of_resource::<R>(params)
    }

    /// Whether the head has the markup of the `<bails:head>` at `key`, `layout.html:4:1` (#36).
    pub(crate) fn has_markup(&self, key: &str) -> bool {
        self.markup.iter().any(|markup| markup.key == key)
    }

    /// Adds `html`, the markup of the `<bails:head>` at `key` rendered, after the items asked for so far; nothing
    /// changes when the head has that markup already (#36).
    pub(crate) fn add_markup(&mut self, key: &'static str, html: String) {
        if !self.has_markup(key) {
            let after = self.items.len();
            self.markup.push(HeadMarkup { key, html, after });
        }
    }

    /// Writes the items and the templates' markup, in the order first asked, as the page's `<head>` has them; the
    /// items with `nonce`, the answer's (#183), when the page renders under a Content Security Policy.
    pub(crate) fn write(&self, out: &mut HtmlWriter, nonce: Option<&str>) {
        let mut markup = self.markup.iter().peekable();
        for (index, item) in self.items.iter().enumerate() {
            while let Some(part) = markup.next_if(|part| part.after == index) {
                out.push_raw(&part.html);
            }
            item.write(out, nonce);
        }
        for part in markup {
            out.push_raw(&part.html);
        }
    }

    /// The items, each URL once, in the order first asked.
    pub fn items(&self) -> &[HeadItem] {
        &self.items
    }

    /// Whether no item was asked for.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, each URL once, in the order first asked.
    pub fn into_items(self) -> Vec<HeadItem> {
        self.items
    }
}

impl std::fmt::Debug for Head<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Head")
            .field("items", &self.items)
            .field("markup", &self.markup)
            .finish_non_exhaustive()
    }
}

/// A script or a style sheet of a page's `<head>`, and of an Ajax answer's `head`:
/// `{ "kind": "script" | "style", "url" }`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HeadItem {
    /// What the URL is.
    pub kind: HeadKind,
    /// Where it is: the item's key.
    pub url: String,
}

impl HeadItem {
    /// The ES module at `url`.
    pub fn script(url: impl Into<String>) -> Self {
        Self {
            kind: HeadKind::Script,
            url: url.into(),
        }
    }

    /// The style sheet at `url`.
    pub fn style(url: impl Into<String>) -> Self {
        Self {
            kind: HeadKind::Style,
            url: url.into(),
        }
    }

    /// The item's key, its URL: the value of its element's `data-bails-head`, which a page has once.
    pub fn key(&self) -> &str {
        &self.url
    }

    /// Writes the item's element, as the page's `<head>` has it: `<link rel="stylesheet" href="<url>"
    /// data-bails-head="<url>">` or `<script type="module" src="<url>" data-bails-head="<url>"></script>`, with
    /// `nonce="…"` after its key when the page renders under a Content Security Policy (#183).
    pub(crate) fn write(&self, out: &mut HtmlWriter, nonce: Option<&str>) {
        match self.kind {
            HeadKind::Script => {
                out.markup("<script type=\"module\"");
                out.attribute("src", &self.url);
            }
            HeadKind::Style => {
                out.markup("<link rel=\"stylesheet\"");
                out.attribute("href", &self.url);
            }
        }
        out.attribute(HEAD_ATTRIBUTE, self.key());
        if let Some(nonce) = nonce {
            out.attribute("nonce", nonce);
        }
        out.markup(match self.kind {
            HeadKind::Script => "></script>",
            HeadKind::Style => ">",
        });
    }
}

/// What a [`HeadItem`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeadKind {
    /// An ES module: `<script type="module" src="<url>">`.
    Script,
    /// A style sheet: `<link rel="stylesheet" href="<url>">`.
    Style,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_url_once_in_the_order_first_asked() {
        let mut head = Head::new();
        head.script("/a.js").style("/a.css").script("/b.js");
        head.style("/a.js").script("/a.css").script("/b.js");

        assert_eq!(
            head.items(),
            [
                HeadItem::script("/a.js"),
                HeadItem::style("/a.css"),
                HeadItem::script("/b.js")
            ]
        );
    }

    #[test]
    fn the_templates_markup_is_written_among_the_items_once_each() {
        let mut head = Head::new();
        head.add_markup("layout.html:3:1", "<title>Orders</title>".to_owned());
        head.style("/a.css");
        head.add_markup("panel.html:1:1", "<meta name=\"x\" content=\"1\">".to_owned());
        head.add_markup("layout.html:3:1", "<title>Again</title>".to_owned());
        head.script("/a.js");
        head.add_markup("panel.html:9:1", "<!-- last -->".to_owned());

        let mut out = HtmlWriter::new();
        head.write(&mut out, None);

        assert_eq!(
            out.as_str(),
            "<title>Orders</title><link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\">\
             <meta name=\"x\" content=\"1\"><script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\"></script>\
             <!-- last -->"
        );
        assert_eq!(head.items().len(), 2, "the markup is not an item");
    }

    #[test]
    fn outside_an_application_no_resource_has_a_url() {
        struct Sheet;
        impl Resource for Sheet {
            type Params = ();
            async fn respond(_: (), _: &crate::ResourceContext<'_>) -> Result<crate::Answer> {
                Ok(crate::Answer::text("a {}"))
            }
        }

        let error = Head::new().url_of_resource::<Sheet>(&()).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
    }

    #[test]
    fn the_elements_of_the_items_carry_their_keys() {
        let mut out = HtmlWriter::new();
        HeadItem::style("/a.css?v=1&b=2").write(&mut out, None);
        HeadItem::script("/a.js").write(&mut out, Some("n0+/="));

        assert_eq!(
            out.as_str(),
            "<link rel=\"stylesheet\" href=\"/a.css?v=1&amp;b=2\" data-bails-head=\"/a.css?v=1&amp;b=2\">\
             <script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\" nonce=\"n0+/=\"></script>"
        );
    }

    #[test]
    fn an_item_is_written_as_the_protocol_says() {
        assert_eq!(
            serde_json::to_value([HeadItem::script("/a.js"), HeadItem::style("/a.css")]).unwrap(),
            serde_json::json!([{ "kind": "script", "url": "/a.js" }, { "kind": "style", "url": "/a.css" }])
        );
    }
}

//! The items of a page's `<head>`: the scripts and style sheets its components need (#60), after Wicket's
//! `renderHead`, and those the application adds to every page, with the decorators that see and change them all before
//! they are written (#182), after Wicket's header contributor listeners and header response decorators.
//!
//! A component names them in [`Component::head`](crate::Component::head), called for each component the page renders:
//! [`Head::script`] for an ES module, [`Head::style`] for a style sheet, [`Head::add`] for any [`HeadItem`]. Each item
//! has a key, the URL of a script or a style sheet ([`HeadItem::key`]): the page writes each one once, in the order
//! first asked, wherever the component is and however many times it appears, before `</head>` and after the JavaScript
//! client, with the attribute `data-bails-head="<key>"` ([`HEAD_ATTRIBUTE`]) so the client knows what the page has. An
//! Ajax answer brings the items of the components it updates ([`AjaxResponse::head`](crate::AjaxResponse::head)); the
//! client adds those the page lacks, and waits for the scripts and style sheets to load before it applies the updates
//! and the calls. Of what the page has it changes two things alone (#1606): the content of a `<meta>`, and the style
//! sheet of a name ([`HeadItem::named`]), for another one of that name. What the application and the decorators bring
//! to every answer changes neither ([`HeadItem::is_kept`]).
//!
//! The application adds items to every page, or to the pages of a type or mounted under a path, with
//! [`AppBuilder::head`](crate::AppBuilder::head) ([`GlobalHeadItem`]): a style sheet, an analytics script, an icon,
//! a `<meta>`, before the components' items or after them, and into the Ajax answers too. A [`HeadDecorator`]
//! ([`AppBuilder::head_decorator`](crate::AppBuilder::head_decorator)) then sees all the items of each page and of each
//! Ajax answer, the application's, the components' and the templates', and may reorder them, drop, replace or add
//! items, give scripts `defer` or `async`, or move them to the end of the `<body>`. The pages of the application's
//! [`ErrorPages`](crate::ErrorPages) are its own HTML, and get none of these.
//!
//! Items are URLs and typed values, never inline code, so pages keep a strict Content Security Policy (#183): a script
//! or a style sheet of a `data:`, `blob:` or `javascript:` URL, or of another scheme than `http` and `https`, is refused
//! when the page is written, whoever asked for it. Each script, style sheet and preload link carries the answer's
//! nonce, `nonce="…"`, which the page sets as it writes it and no item or decorator sees, so an item of another origin,
//! a CDN's, loads under the policy too; such an item best carries its hash, `integrity`, and `crossorigin`
//! ([`HeadItem::integrity`]). The client sets the page's nonce on the elements of the items an Ajax answer brings. A
//! mounted resource (#26) gives the URL ([`Head::url_of_resource`]), best with a hash of its content in it, so browsers
//! keep it for long.
//!
//! Data is an item too, never code: JSON such as a product's JSON-LD ([`HeadItem::json`]), the page's import map
//! ([`HeadItem::import_map`]) and speculation rules ([`HeadItem::speculation_rules`]).
//!
//! Two items with one key whose kind, integrity, `crossorigin`, module against classic, data, or, for a named style
//! sheet, URL differ are never written both, nor the weaker in silence: the page fails in development, and production
//! writes the application's item, or else the first, and logs a warning once for the key (for the first 256 keys: a URL
//! can come from a component's state, so the keys remembered are capped).
//!
//! After the decorators, so that they see the same items in development and in production, the item of an asset that
//! is a part of a [`Bundle`](crate::asset::Bundle) becomes the bundle's, with its `integrity`, when the application
//! bundles (#182): once, where the first part was asked for, on pages and in Ajax answers alike.
//!
//! A template adds to the head too, with `<bails:head>` (#36): its style sheets and modules are items as these, and the
//! rest, such as the page's `<title>`, is markup the page writes among the items, in the order first asked, once per
//! template however many times it renders. An Ajax answer brings only the items.
//!
//! The page's template, or its layout, can say where the items are written (#1579): `<bails:head-items/>`, in its
//! `<head>`, is where they go instead of before `</head>`, the client's script before them, so the page keeps markup of
//! its own, such as a style sheet that overrides the components', after them. `<bails:head-items place="scripts"/>`,
//! anywhere in the page, names a place, where an item goes that names it ([`HeadItem::at_place`]) or that a decorator
//! sends there ([`HeadItem::set_place`]).
//!
//! An item can name those it needs ([`HeadItem::needs`]), and an asset the assets it needs
//! ([`Asset::needs`](crate::asset::Asset::needs)) (#1578): asking for it brings them, each once and before what needs
//! it, whatever the bundles, the places and the decorators do. A decorator sees them, and one that drops or replaces
//! one has the last word.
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

mod data;
mod decorate;
mod item;
mod needs;
mod place;

pub use data::{Eagerness, ImportMap, LinkCondition, SpeculationRule, SpeculationRules};
pub use decorate::{GlobalHeadItem, HeadContext, HeadDecorator, HeadItems};
pub(crate) use decorate::{PageHead, WrittenHead};
pub(crate) use item::check_attribute_url;
pub use item::{CrossOrigin, HeadItem, HeadKind, LinkRel, Preload};
pub(crate) use place::{place_shown, write_place};

#[cfg(doc)]
use crate::ajax::HEAD_ATTRIBUTE;
use crate::app::routes::Routes;
use crate::{Error, ErrorKind, Resource, Result};

/// The items the components of a page, or of an Ajax answer, asked for: each key once, in the order first asked. See
/// the [module](self).
#[derive(Clone, Default)]
pub struct Head<'r> {
    items: Vec<HeadItem>,
    /// The markup of the templates' `<bails:head>`s (#36): each with its key, and how many items were asked for before
    /// it, so the page writes it among them in the order first asked.
    markup: Vec<HeadMarkup>,
    /// The places the page's templates have for its items, in order (#1579); `None` for that of the items without one.
    places: Vec<Option<&'static str>>,
    /// Where the application's resources are mounted; none outside an application.
    routes: Option<&'r Routes>,
    /// The locale of the page or Ajax answer being rendered (#245).
    locale: Option<crate::Language>,
    /// The style of the page or Ajax answer being rendered (#245).
    style: Option<crate::Style>,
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

    /// Sets the locale and the style of the page or Ajax answer being rendered (#245).
    pub(crate) fn set_locale(&mut self, locale: crate::Language, style: Option<crate::Style>) {
        self.locale = Some(locale);
        self.style = style;
    }

    /// The locale of the page or Ajax answer the items are asked for (#245); `None` outside a render.
    pub fn locale(&self) -> Option<&crate::Language> {
        self.locale.as_ref()
    }

    /// The style of the page or Ajax answer the items are asked for (#245).
    pub fn page_style(&self) -> Option<&crate::Style> {
        self.style.as_ref()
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

    /// Asks for `item`, unless the head has an item with its key already: the first one asked stays where it is.
    ///
    /// An item whose kind, integrity, `crossorigin`, module against classic, or data differ from those of the item of
    /// its key is kept too, once, so that the page refuses the pair in development, and in production writes one and warns
    /// (see the [module](self)). What `item` [needs](HeadItem::needs) is asked for whichever stays.
    pub fn add(&mut self, item: HeadItem) -> &mut Self {
        if !item.needs.is_empty()
            && let Some(first) = self.items.iter_mut().find(|other| other.same_key(&item))
        {
            for needed in &item.needs {
                if !first.needs.contains(needed) {
                    first.needs.push(needed.clone());
                }
            }
        }
        let mut same = self.items.iter().filter(|other| other.same_key(&item));
        match same.next() {
            None => self.items.push(item),
            Some(first) if first.conflicts(&item) && !same.chain([first]).any(|other| *other == item) => {
                self.items.push(item);
            }
            Some(_) => {}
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

    /// Knows from now on that the page has the place `name` for its items (#1579); `false` when it knew.
    pub(crate) fn add_place(&mut self, name: Option<&'static str>) -> bool {
        let new = !self.places.contains(&name);
        if new {
            self.places.push(name);
        }
        new
    }

    /// The items, each key once, in the order first asked; but for those that conflict (see [`add`](Self::add)).
    pub fn items(&self) -> &[HeadItem] {
        &self.items
    }

    /// Whether no item was asked for.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, as [`items`](Self::items) has them.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_url_once_in_the_order_first_asked() {
        let mut head = Head::new();
        head.script("/a.js").style("/a.css").script("/b.js");
        head.add(HeadItem::script("/a.js").defer()).script("/b.js");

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
    fn an_item_that_conflicts_is_kept_once_for_the_page_to_refuse() {
        let sri = "sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC";
        let mut head = Head::new();
        head.script("/a.js").style("/a.js").style("/a.js");
        head.add(HeadItem::script("/a.js").integrity(sri));
        head.add(HeadItem::script("/a.js").integrity(sri));

        assert_eq!(
            head.items(),
            [
                HeadItem::script("/a.js"),
                HeadItem::style("/a.js"),
                HeadItem::script("/a.js").integrity(sri)
            ]
        );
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
}

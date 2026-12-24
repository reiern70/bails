//! Components rendered to text outside a page (#1124): the body of an email, or a document a background job writes.

use std::fmt;
use std::sync::{Arc, OnceLock};

use super::base::BasePath;
use super::prefix::UrlPrefix;
use super::routes::Routes;
use super::{App, Inner};
use crate::component::EventUrls;
use crate::html_attributes::HtmlAttributes;
use crate::{Component, ComponentPath, Error, ErrorKind, Language, Mode, RenderContext, Result, Style, Texts};

/// Renders components to HTML outside a page, in one language; [`App::document`] makes one.
pub struct Document<'a> {
    inner: &'a Arc<Inner>,
    locale: Language,
    style: Option<Style>,
}

impl App {
    /// Renders components to HTML outside a page, in `language` (#1124), as Wicket's `ComponentRenderer`: the body of
    /// an email, from a handler or a background job.
    ///
    /// The texts are the application's in `language`, or in its default language when it does not speak it; numbers and
    /// dates are written in `language`. The URLs of pages, resources, assets and `bails:href` paths begin with the
    /// application's [public origin](crate::AppBuilder::public_origin), and stay paths without one.
    ///
    /// The current request, when there is one, is out of reach, its session and its user included: a component that
    /// [needs](crate::ComponentExt::needs) a right is hidden. The components' [head items](crate::Component::head) are
    /// left out, and so are the template's `bails:` attributes in every mode.
    ///
    /// ```
    /// # use bails::{App, Label, Language, Result};
    /// # fn mail(app: &App) -> Result<String> {
    /// let html = app
    ///     .document(&Language::parse("es").unwrap())
    ///     .render(&Label::new(|name: &String| format!("Hola, {name}")), &"Ana".to_owned())?;
    /// # Ok(html)
    /// # }
    /// ```
    ///
    /// [`AppBuilder::public_origin`]: crate::AppBuilder::public_origin
    pub fn document(&self, language: &Language) -> Document<'_> {
        Document {
            inner: &self.inner,
            locale: language.clone(),
            style: None,
        }
    }
}

impl Document<'_> {
    /// Renders the templates and assets in their forms of `style` (#245).
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    /// The HTML of `component` over `state`.
    ///
    /// An error when the component fails to render, and one of kind [`Internal`](ErrorKind::Internal) when it writes
    /// the URL of an event or of a resource of its own, as a [`Link`](crate::Link) or a [`Form`](crate::Form) does: no
    /// page is there to answer it.
    pub fn render<S>(&self, component: &dyn Component<S>, state: &S) -> Result<String> {
        let texts = self.inner.texts.texts();
        let language = self.language(&texts);
        let (html, attributes) = self.outside(&language).render(
            component,
            state,
            (&texts, &language),
            &self.inner.routes,
            self.style.clone(),
            false,
        )?;
        let html = super::pages::with_html_attributes(html, &attributes);
        Ok(match texts.default_language() {
            Some(_) => super::pages::with_language(html, &language),
            None => html,
        })
    }

    /// The XML of `component` over `state` (#1591), such as a site map a background job writes: from templates of XML
    /// alone, `#[template("sitemap.xml")]`, whose components, lists and texts are those of a page. A resource answers
    /// with it by [`ResourceContext::xml`](crate::ResourceContext::xml).
    ///
    /// What the components write is escaped, with U+FFFD in the place of a character XML cannot hold. They write no
    /// markup ids, and a hidden one writes nothing.
    ///
    /// An error as [`render`](Self::render) gives, and one of kind [`Internal`](ErrorKind::Internal) when a component
    /// writes elements that are not its template's, as a [`TrustedLabel`](crate::TrustedLabel) does, or renders a
    /// template of HTML.
    pub fn render_xml<S>(&self, component: &dyn Component<S>, state: &S) -> Result<String> {
        let texts = self.inner.texts.texts();
        let language = self.language(&texts);
        self.outside(&language)
            .render(
                component,
                state,
                (&texts, &language),
                &self.inner.routes,
                self.style.clone(),
                true,
            )
            .map(|(xml, _)| xml)
    }

    /// The language of `texts` it writes in.
    fn language(&self, texts: &Texts) -> Language {
        texts
            .speaks(&self.locale)
            .or_else(|| texts.default_language().cloned())
            .unwrap_or_else(|| self.locale.clone())
    }

    fn outside(&self, language: &Language) -> Outside<'_> {
        Outside::new(
            self.inner.public_origin.as_deref(),
            self.inner.base.as_ref(),
            self.inner.language_prefix.then_some(language),
            self.locale.clone(),
        )
    }
}

impl fmt::Debug for Document<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("locale", &self.locale)
            .field("style", &self.style)
            .finish_non_exhaustive()
    }
}

/// How a render outside a page writes its URLs, and the locale it writes numbers and dates in.
pub(crate) struct Outside<'a> {
    origin: Option<&'a str>,
    base: Option<&'a BasePath>,
    prefix: Option<UrlPrefix>,
    pub(crate) locale: Language,
}

impl<'a> Outside<'a> {
    /// URLs with `origin` in front, below `base`, those of pages and resources beginning with the language `prefix`.
    pub(crate) fn new(
        origin: Option<&'a str>,
        base: Option<&'a BasePath>,
        prefix: Option<&Language>,
        locale: Language,
    ) -> Self {
        Self {
            origin,
            base,
            prefix: prefix.map(|language| UrlPrefix::new(language.clone())),
            locale,
        }
    }

    /// Renders `component` over `state`, as HTML or as XML, out of reach of the current request: what it wrote, and the
    /// attributes it gives the `<html>`.
    pub(crate) fn render<S>(
        &self,
        component: &dyn Component<S>,
        state: &S,
        (texts, language): (&Texts, &Language),
        routes: &Routes,
        style: Option<Style>,
        xml: bool,
    ) -> Result<(String, HtmlAttributes)> {
        let urls = NoEvents::default();
        let rendered = crate::current::outside(|| {
            let mut cx = RenderContext::new(ComponentPath::root(), Mode::Production, &urls)
                .with_texts(texts, language.clone())
                .with_routes(routes)
                .with_outside(self, style)
                .whole_page();
            if xml {
                cx = cx.in_xml();
            }
            cx.render_root(component, state)?;
            let attributes = cx.take_html_attributes();
            Ok((cx.finish(), attributes))
        });
        if let Some(asked) = urls.0.into_inner() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{asked}, but a document outside a page has nothing to answer it"),
            ));
        }
        rendered
    }

    /// `url`, a path below the base path, with the origin in front; another site's as it is.
    pub(crate) fn full(&self, url: String) -> String {
        match self.origin {
            Some(origin) if url.starts_with('/') && !super::base::is_protocol_relative(&url) => {
                format!("{origin}{url}")
            }
            _ => url,
        }
    }

    /// [`full`](Self::full) for the URL of a page or a mounted resource, which begins with the language when the
    /// application's URLs do (#184).
    pub(crate) fn mounted(&self, url: String) -> String {
        let base = self.base.map_or("", BasePath::as_str);
        match (&self.prefix, url.strip_prefix(base)) {
            (Some(prefix), Some(path)) => self.full(super::base::join(self.base, &prefix.add(path))),
            _ => self.full(url),
        }
    }
}

/// Keeps what was first asked of the events and resources of the components, which have no URL.
#[derive(Default)]
pub(super) struct NoEvents(pub(super) OnceLock<String>);

impl EventUrls for NoEvents {
    fn takes_events(&self) -> bool {
        false
    }

    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        self.0
            .get_or_init(|| format!("the component `{path}` writes the URL of its event `{event}`"));
        String::new()
    }

    fn resource_url(&self, path: &ComponentPath, name: &str) -> String {
        self.0
            .get_or_init(|| format!("the component `{path}` writes the URL of its resource `{name}`"));
        String::new()
    }
}

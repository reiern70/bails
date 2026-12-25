//! The bar the examples' site puts on top of every example it serves (#222), and the look a visitor chose for all of
//! them. It is not an example of its own.
//!
//! The site serves each example at a host of its own, `people.bails.<domain>`, and the showcase, which links them, at
//! `bails.<domain>` (#175, #505). A visitor chooses a theme and a look in the showcase or in any example's bar. The
//! choice is kept in one cookie, [`COOKIE`], on `bails.<domain>` and the hosts under it, so it follows the visitor from
//! host to host. The cookie's value is a [`SiteLook`]: a theme and a look, each from a fixed list. It holds nothing
//! about the visitor, and a value that is not one of those is read as the default.
//!
//! The site gives each example a [`SiteIndex`], the domain it was configured with, never one a request brings.
//!
//! An example puts the [`SiteBar`] on top of its page: one element in its template, `<div bails:id="site_bar">`, and
//! one component in its `build`, `site_bar: SiteBar::new()`; its application serves the bar with
//! [`SiteBarExt::site_bar`]. The bar writes the theme and the look on the page's `<html>` (#262), so the whole page is
//! in them without its `<body>` being a component, and asks for their style sheets. A choice in the bar keeps the
//! cookie and loads the page anew. A page that has its own choice of a theme or a look, kept in its state, keeps it
//! ([`SiteBar::keeps`]): the bar shows the page's, and a choice in the bar changes the page's too.
//!
//! The bar's last choice is the language (#224), one of [`LANGUAGES`], which the application keeps with
//! [`EventContext::set_language`](bails::EventContext::set_language). On the site it is kept in a cookie of its own,
//! [`LANGUAGE_COOKIE`], with the same domain and rules as the look's ([`SiteIndex::language_cookie`]), so the language
//! chosen in the showcase or in any example follows the visitor too. The bar's texts are in `texts/`, in the four
//! languages, which an application adds to its own with [`SiteBarTextsExt::site_bar_texts`].

use std::sync::Arc;
use std::time::Duration;

use antilia_widgets::look::LOOK_ATTRIBUTE;
use antilia_widgets::theme::BOOTSTRAP_MODE_ATTRIBUTE;
use antilia_widgets::{Look, Theme, WidgetsExt, bootstrap_mode};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::cookie::Cookie;
use bails::cookie::LanguageCookie;
use bails::head::{HeadContext, HeadItem, HeadItems};
use bails::model::Lens;
use bails::{
    AppBuilder, Child, Children, Component, ComponentExt, EventContext, Head, Language, Markup, PageContext,
    RenderContext, Result, Template, TextsBuilder,
};
use frameworks::{BOOTSTRAP, DAISYUI, Frameworks, FrameworksExt};
use serde::{Deserialize, Serialize};

/// The cookie that keeps the theme and the look a visitor chose, across the site's hosts.
pub const COOKIE: &str = "bails-look";

/// How long the cookie keeps a choice: 180 days.
pub const MAX_AGE: Duration = Duration::from_secs(180 * 24 * 60 * 60);

/// The cookie that keeps the language a visitor chose, across the site's hosts (#224).
pub const LANGUAGE_COOKIE: &str = "bails-lang";

/// The languages a visitor chooses from, each with its name in itself: every example speaks them (#224).
pub const LANGUAGES: [(&str, &str); 4] = [
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
];

/// The language of [`LANGUAGES`] whose code is exactly `value`, as a form or a cookie brings it; `None` for anything
/// else, `ES` and `es-PA` among them.
pub fn language_named(value: &str) -> Option<&'static str> {
    LANGUAGES.iter().map(|(code, _)| *code).find(|code| *code == value)
}

/// The bar's texts, by language.
const TEXTS: [(&str, &str); 4] = [
    ("en", include_str!("../texts/en.ftl")),
    ("es", include_str!("../texts/es.ftl")),
    ("fr", include_str!("../texts/fr.ftl")),
    ("de", include_str!("../texts/de.ftl")),
];

/// Adds the bar's texts to an application's.
pub trait SiteBarTextsExt {
    /// Adds the bar's texts in each of `languages` that they are written in, of [`LANGUAGES`], to the application's
    /// texts in that language. Without them the bar is in English, and offers no language.
    fn site_bar_texts(self, languages: &[&str]) -> Self;
}

impl SiteBarTextsExt for TextsBuilder {
    fn site_bar_texts(mut self, languages: &[&str]) -> Self {
        for (language, ftl) in TEXTS {
            if languages.contains(&language) {
                self = self.add(language, ftl);
            }
        }
        self
    }
}

/// The theme and the look a visitor chose for every example, which the cookie keeps as `<theme>.<look>`:
/// `dark.bootstrap`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteLook {
    /// One of [`SiteLook::themes`].
    pub theme: Theme,
    /// One of [`SiteLook::looks`].
    pub look: Look,
}

impl Default for SiteLook {
    /// The browser's theme, light by day and dark by night, in Antilia's look.
    fn default() -> Self {
        Self {
            theme: Theme::BROWSER,
            look: Look::ANTILIA,
        }
    }
}

impl SiteLook {
    /// The themes a visitor chooses from: the browser's, then Advanced Widgets' twelve.
    pub fn themes() -> Vec<Theme> {
        Theme::all()
    }

    /// The looks a visitor chooses from: Antilia's, Bootstrap's and daisyUI's.
    pub fn looks() -> Vec<Look> {
        Look::all()
    }

    /// The look a cookie's value names: `<theme>.<look>`, each the exact name of one of [`themes`](Self::themes) and
    /// [`looks`](Self::looks). `None` for anything else.
    pub fn parse(value: &str) -> Option<SiteLook> {
        let (theme, look) = value.split_once('.')?;
        Some(SiteLook {
            theme: Self::themes().into_iter().find(|known| known.name() == theme)?,
            look: Self::looks().into_iter().find(|known| known.name() == look)?,
        })
    }

    /// The look the cookie's `value` names, if a request brings one, and the [default](SiteLook::default) otherwise,
    /// or when it names none.
    pub fn read(value: Option<&str>) -> SiteLook {
        value.and_then(Self::parse).unwrap_or_default()
    }

    /// The cookie's value: `dark.bootstrap`.
    pub fn value(&self) -> String {
        format!("{}.{}", self.theme.name(), self.look.name())
    }

    /// The look the request of `page` chose, from its cookie: for a page that keeps a theme or a look of its own
    /// ([`SiteBar::keeps`]) to start in it, in its `init`.
    pub fn of(page: &PageContext<'_>) -> SiteLook {
        SiteLook::read(page.cookie(COOKIE))
    }
}

/// Where the examples' index is, as the site is configured: the host that answers with the showcase, such as
/// `bails.example.com`, or `localhost:3000` on a developer's computer. Each example is at a host under it. The site
/// puts it into every request of its examples ([`AppBuilder::extension`](bails::AppBuilder::extension)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteIndex {
    domain: String,
}

impl SiteIndex {
    /// The index at `domain`, a host name with an optional port: lowercase ASCII letters, digits, dots and hyphens,
    /// with neither a dot nor a hyphen first. `None` for anything else.
    pub fn new(domain: &str) -> Option<SiteIndex> {
        let (host, port) = match domain.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (domain, None),
        };
        let host_is = !host.is_empty()
            && host.len() <= 253
            && !host.starts_with(['.', '-'])
            && !host.ends_with(['.', '-'])
            && !host.contains("..")
            && host
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-'));
        let port_is = port
            .is_none_or(|port| !port.is_empty() && port.len() <= 5 && port.bytes().all(|byte| byte.is_ascii_digit()));
        (host_is && port_is).then(|| SiteIndex {
            domain: domain.to_owned(),
        })
    }

    /// The host of the index, with its port if any.
    pub fn domain(&self) -> &str {
        &self.domain
    }

    /// The index's URL, in the scheme of the page that links it: `//bails.example.com/`.
    pub fn url(&self) -> String {
        format!("//{}/", self.domain)
    }

    /// The URL of the example `name`, a host's first label, in the scheme of the page that links it:
    /// `//people.bails.example.com/`.
    pub fn example_url(&self, name: &str) -> String {
        format!("//{name}.{}/", self.domain)
    }

    /// The domain of the cookie: the index's host without its port, when it has a dot. A browser keeps no cookie for
    /// a domain without one, such as `localhost`, where the cookie is each host's own.
    pub fn cookie_domain(&self) -> Option<&str> {
        let host = self
            .domain
            .split_once(':')
            .map_or(self.domain.as_str(), |(host, _)| host);
        host.contains('.').then_some(host)
    }

    /// The cookie that keeps `look` on the index's host and the hosts under it: for 180 days, never read by a script
    /// (`HttpOnly`), sent over HTTPS alone, and not sent from another site (`SameSite=Lax`).
    pub fn cookie(&self, look: &SiteLook) -> Cookie {
        let cookie = Cookie::new(COOKIE, look.value()).max_age(MAX_AGE);
        match self.cookie_domain() {
            Some(domain) => cookie.domain(domain),
            None => cookie,
        }
    }

    /// The `Set-Cookie` header of [`cookie`](Self::cookie), as Bails writes it, for a page served without Bails, as the
    /// index.
    pub fn set_cookie(&self, look: &SiteLook) -> String {
        self.header(COOKIE, &look.value())
    }

    /// The cookie that keeps the language a visitor chose, for
    /// [`AppBuilder::language_cookie`](bails::AppBuilder::language_cookie): [`LANGUAGE_COOKIE`], on the same domain and
    /// with the same rules as the look's, [`cookie`](Self::cookie).
    pub fn language_cookie(&self) -> LanguageCookie {
        let cookie = LanguageCookie::new(LANGUAGE_COOKIE).max_age(MAX_AGE);
        match self.cookie_domain() {
            Some(domain) => cookie.domain(domain),
            None => cookie,
        }
    }

    /// The `Set-Cookie` header of the [`language_cookie`](Self::language_cookie) that keeps `language`, one of
    /// [`LANGUAGES`], for the index; `None` for any other value.
    pub fn set_language_cookie(&self, language: &str) -> Option<String> {
        language_named(language).map(|language| self.header(LANGUAGE_COOKIE, language))
    }

    /// The `Set-Cookie` header of the cookie `name` that keeps `value`, a value of a fixed list.
    fn header(&self, name: &str, value: &str) -> String {
        let domain = self
            .cookie_domain()
            .map(|domain| format!("; Domain={domain}"))
            .unwrap_or_default();
        format!(
            "{name}={value}; Path=/{domain}; Max-Age={}; Secure; HttpOnly; SameSite=Lax",
            MAX_AGE.as_secs()
        )
    }
}

/// The site's other examples, by their hosts' first labels, which the showcase links from its home at their hosts
/// under the [`SiteIndex`] (#505). The site puts it into every request of the showcase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteExamples(pub &'static [&'static str]);

/// The bar's style sheet.
pub static BAR_CSS: Asset = Asset::new("site-bar/bar.css", "text/css; charset=utf-8", include_bytes!("bar.css"));

/// Serves what the [`SiteBar`] needs, with [`site_bar`](SiteBarExt::site_bar).
pub trait SiteBarExt {
    /// The application, serving the bar's style sheet, the widgets' (the themes' and the looks') and the frameworks'
    /// ([`FrameworksExt::frameworks`]), and writing the frameworks' sheets first in every page's `<head>`, so the
    /// widgets' and the page's win over them, whatever asked for them first. The widgets' parts the server writes take
    /// the look of the cookie ([`WidgetsExt::default_look`]), as those the browser draws take it from the `<html>` the
    /// bar writes it on (#301): only one of [`SiteLook::looks`], through [`SiteLook::parse`], and Antilia's for any
    /// other value.
    fn site_bar(self) -> Self;
}

impl SiteBarExt for AppBuilder {
    fn site_bar(self) -> Self {
        self.widgets()
            .default_look(|page| SiteLook::of(page).look)
            .frameworks()
            .asset(&BAR_CSS)
            .head_decorator(frameworks_first)
    }
}

/// Moves the frameworks' style sheets before every other item of the head, Bootstrap's first.
fn frameworks_first(_cx: &HeadContext<'_>, head: &mut HeadItems) {
    for sheet in [&DAISYUI, &BOOTSTRAP] {
        let key = HeadItem::style(sheet.url()).key().into_owned();
        if let Some(item) = head.remove(&key) {
            head.insert_first(item);
        }
    }
}

#[bails::template("bar.html")]
struct BarView;

/// The id of the bar's own element, inside the example's.
const BAR: &str = "bar";

/// The id of what asks for the style sheets of the theme and the look chosen, which writes nothing.
const SHEETS: &str = "sheets";

/// The markup of `id` in `bar.html`.
fn markup_of(id: &str) -> &'static Markup {
    BarView::<(), ()>::markup()
        .find(id)
        .expect("bar.html has the bar and its sheets")
}

/// The bar's parts: the link to the index, the choices of a theme and a look with their labels, and the language's
/// place.
type Parts<S> = bar_view::Bar<
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
    Box<dyn Component<S>>,
>;

/// The bar on top of every example of the site (#222): a link back to the index, the theme and the look of every
/// example, and the choice of a language, a [`LanguageChoice`] unless [`language`](Self::language) puts another
/// component in its place.
///
/// It writes the theme and the look the visitor chose ([`COOKIE`]) on the page's `<html>`: the theme's classes, the
/// look's classes and [`LOOK_ATTRIBUTE`], and Bootstrap's color mode ([`BOOTSTRAP_MODE_ATTRIBUTE`]); and it asks for
/// their style sheets, the frameworks' among them. A choice keeps the cookie, on the index's domain when the site gave
/// the application its [`SiteIndex`], and loads the page anew: a page's `<html>` changes only when the whole page is
/// written. Outside the site, as `cargo run -p people`, the bar has no link to the index, and the cookie is the host's.
///
/// Its texts are those of the application, `site-bar-index`, `site-bar-theme`, `site-bar-look` and `site-bar-language`
/// ([`SiteBarTextsExt::site_bar_texts`]), and the widgets' labels of the themes and the looks; without them, English.
pub struct SiteBar<S> {
    keeps: Arc<Keeps<S>>,
    parts: Parts<S>,
}

impl<S: Send + Sync + 'static> Default for SiteBar<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Send + Sync + 'static> SiteBar<S> {
    /// The bar of a page that keeps no theme nor look of its own.
    pub fn new() -> Self {
        Self::with(Keeps::default(), Box::new(LanguageChoice::new()))
    }

    /// The bar of a page that keeps its own theme and look, at `theme` and `look` of its state: the bar shows them in
    /// place of the cookie's, a choice in the bar sets them too, and the page writes them itself, on its own element.
    pub fn keeps<T, L>(self, theme: T, look: L) -> Self
    where
        T: Lens<S, Target = Theme> + 'static,
        L: Lens<S, Target = Look> + 'static,
    {
        self.keeps_theme(theme).keeps_look(look)
    }

    /// The bar of a page that keeps its own theme, at `theme` of its state: see [`keeps`](Self::keeps).
    pub fn keeps_theme<T: Lens<S, Target = Theme> + 'static>(self, theme: T) -> Self {
        let keeps = Keeps {
            theme: Some(Arc::new(Place::of(theme))),
            look: self.keeps.look.clone(),
        };
        Self::with(keeps, self.parts.language)
    }

    /// The bar of a page that keeps its own look, at `look` of its state: see [`keeps`](Self::keeps).
    pub fn keeps_look<L: Lens<S, Target = Look> + 'static>(self, look: L) -> Self {
        let keeps = Keeps {
            theme: self.keeps.theme.clone(),
            look: Some(Arc::new(Place::of(look))),
        };
        Self::with(keeps, self.parts.language)
    }

    /// The bar, with `component` in the place of the choice of a language, an element of its own at the bar's end.
    pub fn language(mut self, component: impl Component<S> + 'static) -> Self {
        self.parts.language = Box::new(component);
        self
    }

    fn with(keeps: Keeps<S>, language: Box<dyn Component<S>>) -> Self {
        let keeps = Arc::new(keeps);
        SiteBar {
            parts: bar_view::Bar {
                index: Box::new(IndexLink),
                theme_label: Box::new(Text("site-bar-theme", "Theme")),
                theme: Box::new(choices(Aspect::Theme, Arc::clone(&keeps))),
                look_label: Box::new(Text("site-bar-look", "Look")),
                look: Box::new(choices(Aspect::Look, Arc::clone(&keeps))),
                language,
            },
            keeps,
        }
    }
}

impl<S: Send + Sync + 'static> Component<S> for SiteBar<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen = self.keeps.chosen(state, cookie(cx));
        // The page writes what it keeps on its own element.
        let (own_theme, own_look) = (self.keeps.theme.is_none(), self.keeps.look.is_none());
        if own_theme {
            cx.append_html_attribute("class", &chosen.theme.classes(), " ")?;
        }
        if own_look {
            cx.append_html_attribute("class", &chosen.look.element_classes(), " ")?;
            cx.html_attribute(LOOK_ATTRIBUTE, &chosen.look.name())?;
        }
        if (own_theme || own_look)
            && let Some(mode) = bootstrap_mode(Some(&chosen.theme), Some(&chosen.look))
        {
            cx.html_attribute(BOOTSTRAP_MODE_ATTRIBUTE, mode)?;
        }
        let mut sheets = Frameworks::styles(Some(&chosen.theme), Some(&chosen.look));
        sheets.extend(chosen.look.styles());
        cx.render_child(SHEETS, &Sheets(sheets), markup_of(SHEETS), state)?;

        cx.append_attribute("class", "site-bar", " ");
        cx.open_tag(markup);
        cx.render_child(BAR, &Holder(&self.parts), markup_of(BAR), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == BAR).then(|| Child::owned(Box::new(Holder(&self.parts)), markup_of(BAR)))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit(BAR, Child::owned(Box::new(Holder(&self.parts)), markup_of(BAR)))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec![BAR])
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in Theme::styles() {
            head.style(style.url());
        }
        head.style(BAR_CSS.url());
        Ok(())
    }
}

/// The cookie the page's request brought, if any.
fn cookie<'r>(cx: &RenderContext<'r>) -> Option<&'r str> {
    cx.page_context().and_then(|page| page.cookie(COOKIE))
}

/// The text `key` of the application, else `default`.
fn label(cx: &RenderContext<'_>, key: &str, default: &str) -> String {
    cx.text(key).unwrap_or_else(|_| default.to_owned())
}

/// Where a page keeps its own theme and look, if it does.
struct Keeps<S> {
    theme: Option<Arc<Place<S, Theme>>>,
    look: Option<Arc<Place<S, Look>>>,
}

impl<S> Default for Keeps<S> {
    fn default() -> Self {
        Keeps {
            theme: None,
            look: None,
        }
    }
}

impl<S> Keeps<S> {
    /// What the page shows: what it keeps, and the cookie's choice of the rest.
    fn chosen(&self, state: &S, cookie: Option<&str>) -> SiteLook {
        let mut chosen = SiteLook::read(cookie);
        if let Some(theme) = self.theme.as_ref().and_then(|place| (place.get)(state)) {
            chosen.theme = theme;
        }
        if let Some(look) = self.look.as_ref().and_then(|place| (place.get)(state)) {
            chosen.look = look;
        }
        chosen
    }

    /// Writes `chosen` where the page keeps its theme and its look.
    fn keep(&self, state: &mut S, chosen: &SiteLook) {
        if let Some(place) = &self.theme {
            (place.set)(state, chosen.theme.clone());
        }
        if let Some(place) = &self.look {
            (place.set)(state, chosen.look);
        }
    }
}

/// A place of the page's state, read and written through a lens.
struct Place<S, V> {
    get: Getter<S, V>,
    set: Setter<S, V>,
}

/// What reads a [`Place`].
type Getter<S, V> = Box<dyn Fn(&S) -> Option<V> + Send + Sync>;

/// What writes a [`Place`].
type Setter<S, V> = Box<dyn Fn(&mut S, V) + Send + Sync>;

impl<S: 'static, V: Clone + 'static> Place<S, V> {
    fn of<L: Lens<S, Target = V> + 'static>(lens: L) -> Self {
        let lens = Arc::new(lens);
        let read = Arc::clone(&lens);
        Place {
            get: Box::new(move |state| read.get(state).cloned()),
            set: Box::new(move |state, value| {
                lens.set(state, value);
            }),
        }
    }
}

/// The bar's own element and its parts, borrowed from the bar.
struct Holder<'a, S>(&'a Parts<S>);

impl<S> Component<S> for Holder<'_, S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, self.0, state)
    }

    fn child<'b>(&'b self, markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        child_of(markup, self.0 as &dyn Children<S>, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}

/// Asks for the style sheets of the theme and the look chosen, which only a render knows from the request's cookie,
/// and writes nothing.
struct Sheets(Vec<&'static Asset>);

impl<S> Component<S> for Sheets {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        for sheet in &self.0 {
            head.style(sheet.url());
        }
        Ok(())
    }
}

/// The link back to the index, when the site gave the application its [`SiteIndex`]; nothing otherwise.
struct IndexLink;

impl<S> Component<S> for IndexLink {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(index) = cx.page_context().and_then(|page| page.extension::<SiteIndex>()) else {
            return Ok(());
        };
        let text = label(cx, "site-bar-index", "Bails examples");
        cx.set_attribute("href", &index.url());
        cx.open_tag(markup);
        cx.out().markup("&larr; ");
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// A label: the application's text `.0`, else `.1`.
struct Text(&'static str, &'static str);

impl<S> Component<S> for Text {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let text = label(cx, self.0, self.1);
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }
}

/// What a choice of the bar chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aspect {
    Theme,
    Look,
}

impl Aspect {
    /// The name of its `<select>`, which its `change` brings.
    fn name(self) -> &'static str {
        match self {
            Aspect::Theme => "theme",
            Aspect::Look => "look",
        }
    }
}

/// The options of a choice of the bar, the one the page shows selected.
struct Choices<S> {
    aspect: Aspect,
    keeps: Arc<Keeps<S>>,
}

impl<S> Component<S> for Choices<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let chosen = self.keeps.chosen(state, cookie(cx));
        let options: Vec<(String, String, bool)> = match self.aspect {
            Aspect::Theme => SiteLook::themes()
                .into_iter()
                .map(|theme| {
                    let text = label(cx, &theme.label_key(), theme.name());
                    (theme.name().to_owned(), text, theme == chosen.theme)
                })
                .collect(),
            Aspect::Look => SiteLook::looks()
                .into_iter()
                .map(|look| {
                    (
                        look.name(),
                        label(cx, &look.label_key(), &look.name()),
                        look == chosen.look,
                    )
                })
                .collect(),
        };
        cx.open_tag(markup);
        let out = cx.out();
        for (value, text, selected) in options {
            out.markup("<option");
            out.attribute("value", &value);
            if selected {
                out.markup(" selected");
            }
            out.markup(">");
            out.text(&text);
            out.markup("</option>");
        }
        cx.close_tag(markup);
        Ok(())
    }
}

/// The choice of `aspect`, which keeps what the visitor chose and loads the page anew.
fn choices<S: Send + Sync + 'static>(aspect: Aspect, keeps: Arc<Keeps<S>>) -> impl Component<S> {
    let handler = Arc::clone(&keeps);
    Choices { aspect, keeps }.on("change", move |state: &mut S, cx: &mut EventContext<'_>| {
        chose(aspect, &handler, state, cx);
    })
}

/// Keeps the choice of `aspect` the event brought, when it is one of those offered, in the cookie and where the page
/// keeps its own, and loads the page anew. Anything else changes nothing.
fn chose<S>(aspect: Aspect, keeps: &Keeps<S>, state: &mut S, cx: &mut EventContext<'_>) {
    let value = match cx.param::<String>(aspect.name()) {
        Ok(Some(value)) => value,
        Ok(None) => return,
        Err(error) => return cx.fail(error),
    };
    let mut chosen = keeps.chosen(state, cx.cookie(COOKIE));
    let known = match aspect {
        Aspect::Theme => SiteLook::themes()
            .into_iter()
            .find(|theme| theme.name() == value)
            .map(|theme| chosen.theme = theme),
        Aspect::Look => SiteLook::looks()
            .into_iter()
            .find(|look| look.name() == value)
            .map(|look| chosen.look = look),
    };
    if known.is_none() {
        return;
    }
    let cookie = match cx.extension::<SiteIndex>() {
        Some(index) => index.cookie(&chosen),
        None => Cookie::new(COOKIE, chosen.value()).max_age(MAX_AGE),
    };
    if let Err(error) = cx.set_cookie(cookie) {
        return cx.fail(error);
    }
    keeps.keep(state, &chosen);
    cx.add_page();
}

/// The choice of a language, in the bar's place for it: a `<select name="lang">` of [`LANGUAGES`], each by its name in
/// itself, the page's language selected. A choice keeps the language with
/// [`EventContext::set_language`](bails::EventContext::set_language), in the session and, on the site, in the
/// [language's cookie](SiteIndex::language_cookie), and loads the page anew; a value that is not one of
/// [`LANGUAGES`] changes nothing.
///
/// It shows only in an application that has the bar's texts ([`SiteBarTextsExt::site_bar_texts`]): one without them
/// speaks one language, and has none to offer.
pub struct LanguageChoice;

impl LanguageChoice {
    /// The choice, which takes its `change`.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<S: Send + Sync + 'static>() -> impl Component<S> {
        Languages.on("change", |_state: &mut S, cx: &mut EventContext<'_>| chose_language(cx))
    }
}

/// The `<select>` of the languages, in its label.
struct Languages;

impl<S> Component<S> for Languages {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let label = cx.text("site-bar-language").ok();
        let current = cx.language().to_string();
        cx.open_tag(markup);
        if let Some(label) = label {
            let out = cx.out();
            out.markup("<label class=\"site-bar-setting\"><span>");
            out.text(&label);
            out.markup("</span> <select name=\"lang\">");
            for (code, name) in LANGUAGES {
                out.markup("<option");
                out.attribute("value", code);
                out.attribute("lang", code);
                if code == current {
                    out.markup(" selected");
                }
                out.markup(">");
                out.text(name);
                out.markup("</option>");
            }
            out.markup("</select></label>");
        }
        cx.close_tag(markup);
        Ok(())
    }
}

/// Keeps the language the event brought, when it is one of [`LANGUAGES`], and loads the page anew. Anything else
/// changes nothing.
fn chose_language(cx: &mut EventContext<'_>) {
    let value = match cx.param::<String>("lang") {
        Ok(Some(value)) => value,
        Ok(None) => return,
        Err(error) => return cx.fail(error),
    };
    let Some(language) = language_named(&value) else {
        return;
    };
    cx.set_language(Language::parse(language));
    cx.add_page();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_names_one_of_the_themes_and_one_of_the_looks_or_nothing() {
        let chosen = SiteLook {
            theme: Theme::DARK,
            look: Look::BOOTSTRAP,
        };
        assert_eq!(chosen.value(), "dark.bootstrap");
        assert_eq!(SiteLook::parse("dark.bootstrap"), Some(chosen.clone()));
        assert_eq!(
            SiteLook::parse("bootstrap-dark.daisyui").unwrap().theme,
            Theme::BOOTSTRAP_DARK
        );
        for theme in SiteLook::themes() {
            for look in SiteLook::looks() {
                let both = SiteLook {
                    theme: theme.clone(),
                    look,
                };
                assert_eq!(SiteLook::parse(&both.value()), Some(both));
            }
        }
        for value in [
            "",
            "dark",
            "dark.",
            ".bootstrap",
            "Dark.bootstrap",
            "dark.Bootstrap",
            "dark.bootstrap.x",
            "dark.bootstrap color:antilia",
            "x.antilia",
            "dark.x",
            "dark%2Ebootstrap",
            "\"><script>.antilia",
        ] {
            assert_eq!(SiteLook::parse(value), None, "{value}");
            assert_eq!(SiteLook::read(Some(value)), SiteLook::default());
        }
        assert_eq!(SiteLook::read(None), SiteLook::default());
        assert_eq!(SiteLook::read(Some("navy.daisyui")).theme, Theme::NAVY);
    }

    #[test]
    fn the_index_is_where_the_site_was_configured() {
        let index = SiteIndex::new("bails.example.com").unwrap();
        assert_eq!(index.url(), "//bails.example.com/");
        assert_eq!(index.example_url("people"), "//people.bails.example.com/");
        assert_eq!(index.cookie_domain(), Some("bails.example.com"));

        let local = SiteIndex::new("localhost:3000").unwrap();
        assert_eq!(local.url(), "//localhost:3000/");
        assert_eq!(local.example_url("counter"), "//counter.localhost:3000/");
        assert_eq!(local.cookie_domain(), None, "no cookie for a domain without a dot");
        assert_eq!(
            SiteIndex::new("bails.localhost:3000").unwrap().cookie_domain(),
            Some("bails.localhost")
        );

        for domain in [
            "",
            "Bails.example.com",
            "bails.example.com/",
            "bails.example.com:",
            "bails.example.com:x",
            "bails.example.com:123456",
            ".bails.example.com",
            "bails..example.com",
            "bails.example.com.",
            "-bails.example.com",
            "bails example.com",
            "bails.example.com\"><script>",
            "user@bails.example.com",
        ] {
            assert_eq!(SiteIndex::new(domain), None, "{domain}");
        }
    }

    #[test]
    fn the_cookie_is_the_sites_and_kept_half_a_year() {
        let look = SiteLook {
            theme: Theme::NAVY,
            look: Look::DAISYUI,
        };
        let index = SiteIndex::new("bails.example.com").unwrap();
        assert_eq!(
            index.set_cookie(&look),
            "bails-look=navy.daisyui; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; \
             SameSite=Lax"
        );
        assert_eq!(
            SiteIndex::new("localhost:3000").unwrap().set_cookie(&look),
            "bails-look=navy.daisyui; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax"
        );
        let cookie = index.cookie(&look);
        assert_eq!((cookie.name(), cookie.value()), (COOKIE, "navy.daisyui"));
    }

    #[test]
    fn the_language_is_one_of_the_list_and_its_cookie_the_looks_kind() {
        for (code, _) in LANGUAGES {
            assert_eq!(language_named(code), Some(code));
        }
        for value in ["", "EN", "es-PA", "es ", "pt", "de;", "\"><script>"] {
            assert_eq!(language_named(value), None, "{value}");
        }
        let index = SiteIndex::new("bails.example.com").unwrap();
        assert_eq!(
            index.set_language_cookie("fr").as_deref(),
            Some("bails-lang=fr; Path=/; Domain=bails.example.com; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax")
        );
        assert_eq!(index.set_language_cookie("fr-FR"), None);
        assert_eq!(
            SiteIndex::new("localhost:3000")
                .unwrap()
                .set_language_cookie("de")
                .as_deref(),
            Some("bails-lang=de; Path=/; Max-Age=15552000; Secure; HttpOnly; SameSite=Lax")
        );
        let cookie = index.language_cookie().cookie(&Language::parse("es").unwrap());
        assert_eq!((cookie.name(), cookie.value()), (LANGUAGE_COOKIE, "es"));
    }

    #[test]
    fn the_bars_texts_have_the_same_keys_in_every_language() {
        let keys = |ftl: &str| -> Vec<String> {
            ftl.lines()
                .filter(|line| line.starts_with("site-bar-"))
                .map(|line| line.split('=').next().unwrap().trim().to_owned())
                .collect()
        };
        let english = keys(TEXTS[0].1);
        assert_eq!(english.len(), 4);
        for (language, ftl) in TEXTS {
            assert_eq!(keys(ftl), english, "{language}");
        }
        assert_eq!(TEXTS.map(|(language, _)| language), LANGUAGES.map(|(code, _)| code));
    }

    #[test]
    fn a_look_is_kept_in_a_pages_state() {
        let look = SiteLook {
            theme: Theme::ROSE,
            look: Look::BOOTSTRAP,
        };
        let bytes = postcard::to_allocvec(&look).expect("written");
        assert_eq!(postcard::from_bytes::<SiteLook>(&bytes).expect("read"), look);
    }
}

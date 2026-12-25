//! The coupons: discount codes, each with a button that copies it, the first widget of Advanced Widgets in Bails
//! (#61). The buttons are drawn in the browser by `@antilia/core`: the server writes each one's element with the
//! widget's name and its options, the text to copy, and the page loads the widget's script and style sheets once,
//! however many buttons it has.
//!
//! The page's first button, which copies the order's number, starts when the page loads. A new code comes by Ajax,
//! and its button starts as the client puts it into the page; a code removed by Ajax takes its button with it, which
//! stops. The page's theme, light, dark or the browser's, is kept in its state and written on its `<body>`, whose
//! style sheet, an asset of this crate, reads the theme's colors.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own, such as what screen readers
//! read once a button copied its text, in the request's language, chosen by the browser's `Accept-Language`.
//!
//! `main.rs` serves the application on Axum, and `tests/coupons.rs` drives it with the tester.

use antilia_widgets::{Clipboard, Theme, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::{
    App, AppBuilder, Child, Children, Component, ComponentExt, Container, Handle, Head, Label, Link, ListView, Markup,
    Mode, Page, PageContext, RenderContext, Result, Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt, SiteLook};

const CODES: Handle = Handle::new();
const PAGE: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Coupons {
    /// The page's theme.
    pub theme: Theme,
    /// The numbers of the codes, in the order they came.
    pub codes: Vec<u32>,
    /// The number of the next code.
    pub next: u32,
}

/// The code of number `n`: `SAVE-1`.
pub fn code(n: u32) -> String {
    format!("SAVE-{n}")
}

/// The order whose number the page's first button copies.
pub const ORDER: &str = "A-1001";

/// The page, at `/`.
pub struct CouponsPage;

impl Page for CouponsPage {
    type Params = ();
    type State = Coupons;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Coupons> {
        Ok(Coupons {
            // The theme the visitor chose on the examples' site, else the browser's.
            theme: SiteLook::of(cx).theme,
            codes: vec![1],
            next: 2,
        })
    }

    fn build(_coupons: &Coupons) -> Box<dyn Component<Coupons>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                // The page keeps its own theme, which the bar shows and changes too.
                site_bar: SiteBar::new().keeps_theme(lens!(Coupons => theme)),
                light: theme(Theme::DEFAULT),
                dark: theme(Theme::DARK),
                browser: theme(Theme::BROWSER),
                order: Label::new(|_: &Coupons| ORDER),
                copy: Clipboard::copying(|_: &Coupons| ORDER.to_owned()),
                codes: Container::new(page_view::page::Codes {
                    empty: Container::empty().visible_when(|coupons: &Coupons| coupons.codes.is_empty()),
                    rows: ListView::new(
                        |coupons: &Coupons| coupons.codes.clone(),
                        |n: u32| page_view::page::codes::Rows {
                            code: Label::new(move |_: &Coupons| code(n)),
                            copy: Clipboard::copying(move |_: &Coupons| code(n)),
                            remove: Link::new(move |coupons: &mut Coupons, cx| {
                                coupons.codes.retain(|&other| other != n);
                                cx.add(&CODES);
                            }),
                        },
                    ),
                })
                .handle(CODES),
                add: Link::new(|coupons: &mut Coupons, cx| {
                    coupons.codes.push(coupons.next);
                    coupons.next += 1;
                    cx.add(&CODES);
                }),
            })
            .handle(PAGE),
        })
    }
}

/// The link that gives the page `chosen` theme, disabled while it has it. The answer updates the whole `<body>`: the
/// client morphs it, and leaves the buttons alone, since their versions stay the same; they go on in the new theme.
fn theme(chosen: Theme) -> impl Component<Coupons> {
    let current = chosen.clone();
    Link::new(move |coupons: &mut Coupons, cx| {
        coupons.theme = chosen.clone();
        cx.add(&PAGE);
    })
    .enabled_when(move |coupons: &Coupons| coupons.theme != current)
}

/// The page's `<body>`, in the page's theme, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Coupons>> Component<Coupons> for Body<C> {
    fn render(&self, markup: &Markup, coupons: &Coupons, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_attribute("class", &coupons.theme.classes(), " ");
        cx.render_element(markup, &self.0, coupons)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _coupons: &Coupons, id: &str) -> Option<Child<'a, Coupons>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _coupons: &Coupons,
        visit: &mut dyn FnMut(&str, Child<'_, Coupons>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _coupons: &Coupons, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application's texts, in English, Spanish, French and German, English being the default: the page's, and the
/// widgets'.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the coupons' texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<CouponsPage>("/")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode)
        .texts(texts())
}

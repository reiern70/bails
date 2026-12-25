//! The theme editor of `antilia-widgets` (#231): a theme made from a built-in one, light or dark, by changing its
//! colors, each with a color picker and its value as text, which the server reads through a strict grammar of colors;
//! the widgets of a preview in it, the tabs, a drop-down, buttons, a table and notices, rendered on the server; the
//! text whose contrast is too low, as warnings; and the theme's style sheet and the Rust of its `Theme::custom`, to read
//! and to download.
//!
//! The theme being edited is a style sheet the editor serves itself, with the page's nonce, never an inline style; the
//! page's state keeps it, never a cookie. «Use it on the whole page» puts the page's `<body>` under it too, with the
//! class of the editor's own (`theme_editor::draft_theme`), whose colors the same style sheet sets: each edit changes
//! the page, with nothing else rendered again.
//!
//! The editor starts from the theme the visitor chose on the examples' site, when it is one of those it starts from.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own, the editor's among them,
//! in the request's language, chosen by the browser's `Accept-Language`.
//!
//! `main.rs` serves the application on Axum, and `tests/themes.rs` drives it with the tester.

use antilia_widgets::theme_editor::{EditedTheme, ThemeEditor, draft_theme};
use antilia_widgets::{Dropdown, Tabs, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::FormTextsExt;
use bails::{
    App, AppBuilder, Child, Children, Component, ComponentExt, ComponentPath, Container, Form, Handle, Head, Link,
    Markup, Mode, Page, PageContext, RenderContext, Result, TextField, Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt, SiteLook};

const PAGE: Handle = Handle::new();

#[template("page.html")]
struct PageView;

#[template("preview.html")]
struct PreviewView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

/// The path of the editor in the page.
pub const EDITOR: &str = "page:editor";

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Studio {
    /// The theme being edited.
    pub theme: EditedTheme,
    /// Whether the whole page is under the theme being edited, not only the preview.
    pub whole: bool,
    /// The tab of the preview chosen.
    pub tab: String,
    /// The fruit of the preview's drop-down.
    pub fruit: String,
    /// The note of the preview's text field.
    pub note: String,
}

/// The fruits of the preview's drop-down.
pub const FRUITS: [&str; 5] = ["Apple", "Banana", "Cherry", "Mango", "Pear"];

/// The page, at `/`.
pub struct ThemesPage;

impl Page for ThemesPage {
    type Params = ();
    type State = Studio;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Studio> {
        // The theme the visitor chose on the examples' site, when the editor starts from it.
        let chosen = SiteLook::of(cx).theme;
        Ok(Studio {
            theme: EditedTheme::starting(&chosen),
            fruit: FRUITS[0].to_owned(),
            ..Studio::default()
        })
    }

    fn build(_studio: &Studio) -> Box<dyn Component<Studio>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                site_bar: SiteBar::new(),
                whole: Link::new(|studio: &mut Studio, cx| {
                    studio.whole = true;
                    cx.add(&PAGE);
                })
                .visible_when(|studio: &Studio| !studio.whole),
                preview_only: Link::new(|studio: &mut Studio, cx| {
                    studio.whole = false;
                    cx.add(&PAGE);
                })
                .visible_when(|studio: &Studio| studio.whole),
                editor: ThemeEditor::new(lens!(Studio => theme)).preview(preview()),
            })
            .handle(PAGE),
        })
    }
}

/// The preview: widgets in the theme being edited.
fn preview() -> impl Component<Studio> {
    PreviewView {
        tabs: Tabs::new("tab", lens!(Studio => tab)).with_children(preview_view::Tabs {
            controls: Container::new(preview_view::tabs::Controls {
                form: Form::new(preview_view::tabs::controls::Form {
                    fruit: Dropdown::new(lens!(Studio => fruit), |_: &Studio| FRUITS.map(str::to_owned).to_vec()),
                    note: TextField::new(lens!(Studio => note)),
                }),
            }),
            table: Container::empty(),
            notices: Container::empty(),
        }),
    }
}

/// The page's `<body>`, under the theme being edited when the whole page is, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Studio>> Component<Studio> for Body<C> {
    fn render(&self, markup: &Markup, studio: &Studio, cx: &mut RenderContext<'_>) -> Result<()> {
        if studio.whole {
            let editor = ComponentPath::parse(EDITOR).expect("the editor's path is one");
            cx.append_attribute("class", &draft_theme(&editor, &studio.theme).classes(), " ");
        }
        cx.render_element(markup, &self.0, studio)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _studio: &Studio, id: &str) -> Option<Child<'a, Studio>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _studio: &Studio,
        visit: &mut dyn FnMut(&str, Child<'_, Studio>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _studio: &Studio, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application's texts, in English, Spanish, French and German, English being the default: the page's, the
/// preview's, and the widgets'.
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
        .add_template("preview", "en", include_str!("../texts/en/preview.ftl"))
        .add_template("preview", "es", include_str!("../texts/es/preview.ftl"))
        .add_template("preview", "fr", include_str!("../texts/fr/preview.ftl"))
        .add_template("preview", "de", include_str!("../texts/de/preview.ftl"))
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the themes' texts read")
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
        .mount::<ThemesPage>("/")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode)
        .texts(texts())
}

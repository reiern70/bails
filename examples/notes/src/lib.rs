//! A notebook with the menu of Advanced Widgets (#113): a menu bar along the top, whose drop-downs and submenus hold
//! the note's commands, each with its icon, and a menu down the side, whose notebooks open in place.
//!
//! The items are links to pages, or events whose handlers change the page's state and update what they changed by Ajax,
//! the menu too when its items change: «Save» is enabled while the note has changes, «Delete» while it has a text, the
//! theme chosen in «View» is the current one, and the «Administration» drop-down shows once the user signed in as an
//! administrator, instead of the item that signs in. Without JavaScript the bar's links and events still work, each a
//! link to the page.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own, in the language the
//! browser's `Accept-Language` chooses: the menus' items, the page's, and what each command says it did, which its
//! handler keeps in the page's state as a `Text`, in no language, and the page shows in the language of each render
//! (#243). The notes themselves are the user's, and stay as they were written.
//!
//! `main.rs` serves the application on Axum, and `tests/notes.rs` drives it with the tester.

use antilia_widgets::menu::{Design, Orientation};
use antilia_widgets::{Menu, MenuIcon, MenuItem, Theme, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::{
    App, AppBuilder, Child, Children, Component, ComponentExt, Container, EventContext, Handle, Head, Label, Markup,
    Mode, Page, PageContext, RenderContext, Result, Text, Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt, SiteLook};

const PAGE: Handle = Handle::new();
const MENU: Handle = Handle::new();
const NOTEBOOKS_MENU: Handle = Handle::new();
const TITLE: Handle = Handle::new();
const TEXT: Handle = Handle::new();
const SAVED: Handle = Handle::new();
const LAST: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's style sheet, served by the application with a hash of its content in its URL.
pub static STYLE: Asset = Asset::new("notes/page.css", "text/css; charset=utf-8", include_bytes!("page.css"));

/// The notebooks, each its key and its note's title and text.
pub const NOTEBOOKS: &[(&str, &str, &str)] = &[
    ("work", "Groceries", "Bread, milk and apples."),
    ("personal", "Birthdays", "Ana in March, Luis in June."),
    ("ideas", "A garden", "Tomatoes along the fence."),
];

/// The page's state.
#[derive(Serialize, Deserialize)]
pub struct Notes {
    /// The page's theme, chosen in «View».
    pub theme: Theme,
    /// The key of the notebook shown.
    pub notebook: String,
    /// The note's title.
    pub title: String,
    /// The note's text.
    pub text: String,
    /// Whether the note has no changes since it was saved.
    pub saved: bool,
    /// Whether the user signed in as an administrator.
    pub admin: bool,
    /// What the last command did: a text in no language, which the page shows in the language of each render (#243).
    pub last: Text,
}

/// The notebook, at `/`.
pub struct NotesPage;

impl Page for NotesPage {
    type Params = ();
    type State = Notes;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Notes> {
        let (notebook, title, text) = NOTEBOOKS[0];
        Ok(Notes {
            // The theme the visitor chose on the examples' site, else the browser's.
            theme: SiteLook::of(cx).theme,
            notebook: notebook.into(),
            title: title.into(),
            text: text.into(),
            saved: true,
            admin: false,
            last: Text::new("last-none"),
        })
    }

    fn build(_notes: &Notes) -> Box<dyn Component<Notes>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                // The page keeps its own theme, which the bar shows and changes too.
                site_bar: SiteBar::new().keeps_theme(lens!(Notes => theme)),
                menu: bar().handle(MENU),
                notebooks: notebooks().handle(NOTEBOOKS_MENU),
                title: Label::new(|notes: &Notes| notes.title.clone()).handle(TITLE),
                text: Label::new(|notes: &Notes| notes.text.clone()).handle(TEXT),
                saved: Container::new(page_view::page::Saved {
                    yes: Container::empty().visible_when(|notes: &Notes| notes.saved),
                    no: Container::empty().visible_when(|notes: &Notes| !notes.saved),
                })
                .handle(SAVED),
                last: Label::new(|notes: &Notes| notes.last.clone()).handle(LAST),
            })
            .handle(PAGE),
        })
    }
}

/// Updates the components that carry the handles `shown`, and says what was done: the text `key`.
fn done(notes: &mut Notes, cx: &mut EventContext<'_>, key: &'static str, shown: &[&Handle]) {
    said(notes, cx, Text::new(key), shown);
}

/// Updates the components that carry the handles `shown`, and says `last` was done.
fn said(notes: &mut Notes, cx: &mut EventContext<'_>, last: Text, shown: &[&Handle]) {
    notes.last = last;
    cx.add(&LAST);
    for shown in shown {
        cx.add(*shown);
    }
}

/// The menu bar: the note's commands, the theme, the administration and the help.
fn bar() -> Menu<Notes> {
    Menu::new()
        .item(MenuItem::link("home", "/").icon(MenuIcon::svg_trusted(icons::HOME)))
        .item(
            MenuItem::submenu(
                "file",
                [
                    MenuItem::event("new", |notes: &mut Notes, cx| {
                        notes.title = cx.text("untitled").unwrap_or_else(|_| "untitled".into());
                        notes.text.clear();
                        notes.saved = false;
                        done(notes, cx, "last-new", &[&TITLE, &TEXT, &SAVED, &MENU]);
                    })
                    .icon(MenuIcon::svg_trusted(icons::PLUS)),
                    MenuItem::event("save", |notes: &mut Notes, cx| {
                        notes.saved = true;
                        done(notes, cx, "last-saved", &[&SAVED, &MENU]);
                    })
                    .icon(MenuIcon::svg_trusted(icons::SAVE))
                    .enabled_when(|notes: &Notes| !notes.saved),
                    MenuItem::separator(),
                    MenuItem::submenu(
                        "export",
                        [
                            export("pdf", "PDF"),
                            export("markdown", "Markdown"),
                            export("html", "HTML"),
                        ],
                    )
                    .icon(MenuIcon::svg_trusted(icons::DOWNLOAD)),
                    MenuItem::separator(),
                    MenuItem::event("delete", |notes: &mut Notes, cx| {
                        notes.text.clear();
                        notes.saved = false;
                        done(notes, cx, "last-deleted", &[&TEXT, &SAVED, &MENU]);
                    })
                    .icon(MenuIcon::svg_trusted(icons::TRASH))
                    .enabled_when(|notes: &Notes| !notes.text.is_empty()),
                ],
            )
            .icon(MenuIcon::svg_trusted(icons::FILE)),
        )
        .item(
            MenuItem::submenu(
                "view",
                [
                    theme("light", Theme::DEFAULT),
                    theme("dark", Theme::DARK),
                    theme("browser", Theme::BROWSER),
                ],
            )
            .icon(MenuIcon::svg_trusted(icons::EYE)),
        )
        .item(
            MenuItem::submenu(
                "admin",
                [
                    MenuItem::event("audit", |notes: &mut Notes, cx| {
                        done(notes, cx, "last-audit", &[]);
                    }),
                    MenuItem::event("resign", |notes: &mut Notes, cx| {
                        notes.admin = false;
                        done(notes, cx, "last-resigned", &[&MENU]);
                    }),
                ],
            )
            .icon(MenuIcon::svg_trusted(icons::SHIELD))
            .visible_when(|notes: &Notes| notes.admin),
        )
        .item(
            MenuItem::event("sign-in", |notes: &mut Notes, cx| {
                notes.admin = true;
                done(notes, cx, "last-signed-in", &[&MENU]);
            })
            .icon(MenuIcon::svg_trusted(icons::USER))
            .visible_when(|notes: &Notes| !notes.admin),
        )
        .item(MenuItem::link("help", "https://github.com/reiern70/bails").icon(MenuIcon::svg_trusted(icons::HELP)))
}

/// The item that exports the note as `format`.
fn export(key: &'static str, format: &'static str) -> MenuItem<Notes> {
    MenuItem::event(key, move |notes: &mut Notes, cx| {
        let last = Text::new("last-exported")
            .with("title", notes.title.clone())
            .with("format", format);
        said(notes, cx, last, &[]);
    })
}

/// The item that gives the page `chosen` theme, current while it has it. The answer updates the whole `<body>`, the
/// menus with it, whose current item changed.
fn theme(key: &'static str, chosen: Theme) -> MenuItem<Notes> {
    let current = chosen.clone();
    MenuItem::event(key, move |notes: &mut Notes, cx| {
        notes.theme = chosen.clone();
        notes.last = Text::new("last-theme");
        cx.add(&PAGE);
    })
    .current_when(move |notes: &Notes| notes.theme == current)
}

/// The menu down the side: the notebooks, which open in place, the one shown current.
fn notebooks() -> Menu<Notes> {
    Menu::new()
        .orientation(Orientation::Vertical)
        .design(Design::Sidebar)
        .inline()
        .item(
            MenuItem::submenu(
                "notebooks",
                NOTEBOOKS.iter().map(|&(key, title, text)| {
                    MenuItem::event(key, move |notes: &mut Notes, cx| {
                        key.clone_into(&mut notes.notebook);
                        title.clone_into(&mut notes.title);
                        text.clone_into(&mut notes.text);
                        notes.saved = true;
                        done(
                            notes,
                            cx,
                            "last-notebook",
                            &[&TITLE, &TEXT, &SAVED, &MENU, &NOTEBOOKS_MENU],
                        );
                    })
                    .current_when(move |notes: &Notes| notes.notebook == key)
                }),
            )
            .icon(MenuIcon::svg_trusted(icons::BOOK)),
        )
        .item(
            MenuItem::event("starred", |notes: &mut Notes, cx| {
                done(notes, cx, "last-starred", &[]);
            })
            .icon(MenuIcon::svg_trusted(icons::STAR)),
        )
}

/// The page's `<body>`, in the page's theme, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Notes>> Component<Notes> for Body<C> {
    fn render(&self, markup: &Markup, notes: &Notes, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_attribute("class", &notes.theme.classes(), " ");
        cx.render_element(markup, &self.0, notes)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _notes: &Notes, id: &str) -> Option<Child<'a, Notes>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _notes: &Notes,
        visit: &mut dyn FnMut(&str, Child<'_, Notes>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _notes: &Notes, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The icons of the items: SVGs of the code's own, drawn with the text's color.
mod icons {
    macro_rules! svg {
        ($($path:literal),*) => {
            concat!(
                "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" ",
                "stroke-linecap=\"round\" stroke-linejoin=\"round\">",
                $($path,)*
                "</svg>"
            )
        };
    }

    pub const HOME: &str = svg!("<path d=\"M3 10.5 12 3l9 7.5\"/>", "<path d=\"M5 9.5V21h14V9.5\"/>");
    pub const FILE: &str = svg!("<path d=\"M14 3H6v18h12V7z\"/>", "<path d=\"M14 3v4h4\"/>");
    pub const PLUS: &str = svg!("<path d=\"M12 5v14M5 12h14\"/>");
    pub const SAVE: &str = svg!(
        "<path d=\"M5 3h11l3 3v15H5z\"/>",
        "<path d=\"M8 3v5h7V3\"/>",
        "<path d=\"M8 21v-7h8v7\"/>"
    );
    pub const DOWNLOAD: &str = svg!(
        "<path d=\"M12 3v12\"/>",
        "<path d=\"m7 10 5 5 5-5\"/>",
        "<path d=\"M5 21h14\"/>"
    );
    pub const TRASH: &str = svg!(
        "<path d=\"M4 7h16\"/>",
        "<path d=\"M9 7V4h6v3\"/>",
        "<path d=\"M6 7l1 14h10l1-14\"/>"
    );
    pub const EYE: &str = svg!(
        "<path d=\"M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z\"/>",
        "<circle cx=\"12\" cy=\"12\" r=\"3\"/>"
    );
    pub const SHIELD: &str = svg!("<path d=\"M12 3 4 6v6c0 5 3.5 8 8 9 4.5-1 8-4 8-9V6z\"/>");
    pub const USER: &str = svg!(
        "<circle cx=\"12\" cy=\"8\" r=\"4\"/>",
        "<path d=\"M4 21c0-4 4-6 8-6s8 2 8 6\"/>"
    );
    pub const HELP: &str = svg!(
        "<circle cx=\"12\" cy=\"12\" r=\"9\"/>",
        "<path d=\"M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7\"/>",
        "<path d=\"M12 17h.01\"/>"
    );
    pub const BOOK: &str = svg!("<path d=\"M4 4h12a4 4 0 0 1 4 4v12H8a4 4 0 0 1-4-4z\"/>");
    pub const STAR: &str = svg!("<path d=\"m12 3 2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2L3 9.6l6.2-.9z\"/>");
}

/// The application's texts, in English, Spanish, French and German, English being the default: the menus' items and
/// what each command says it did, the page's, and the widgets'.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the notes' texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and their texts with the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<NotesPage>("/")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .texts(texts())
        .mode(mode)
}

//! What every page has around it (`layout.html`): the theme and the style sheet, the menu of the tables the user may
//! read, by schema, the audit log, the style and the language the user chooses, and the user signed in, who signs out
//! there.

use std::time::Duration;

use antilia_widgets::{Button, ButtonExt, ButtonOptions, ButtonSize, ButtonVariant, Menu, MenuItem, Theme};
use bails::cookie::Cookie;
use bails::{
    Component, EventContext, Head, Label, Language, Link, Markup, PageContext, RenderContext, Result, current, template,
};

/// The cookie that keeps the style a user chose, and for how long.
const THEME_COOKIE: &str = "admin-style";
const THEME_AGE: Duration = Duration::from_secs(180 * 24 * 60 * 60);

/// The languages of the application, each by its own name.
pub const LANGUAGES: [(&str, &str); 4] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
];

#[template("layout.html")]
pub struct LayoutView;

/// The layout of a page, whose template extends `layout.html`.
pub fn layout<S: Send + Sync + 'static>() -> LayoutView<
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
> {
    LayoutView {
        appearance: Appearance,
        brand: Label::new(|_: &S| crate::TITLE.to_owned()),
        menu: menu(),
        choices: choices(),
        user: Label::new(|_: &S| user().unwrap_or_default()),
        sign_out: Link::new(sign_out::<S>).drawn_as_button(|_: &S| {
            ButtonOptions::new("")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Small)
        }),
    }
}

/// The menu: a submenu for each schema, of its tables, and the audit log, each shown to those who may read it.
fn menu<S: Send + Sync + 'static>() -> Menu<S> {
    let schemas = crate::MENU.iter().enumerate().map(|(n, (schema, tables))| {
        let tables = tables.iter().enumerate().map(move |(m, (path, caption))| {
            MenuItem::link(format!("table-{n}-{m}"), *path)
                .label(|_: &S| (*caption).to_owned())
                .visible_when(|_: &S| crate::access::reads(path))
        });
        MenuItem::submenu(format!("schema-{n}"), tables).label(|_: &S| (*schema).to_owned())
    });
    Menu::new()
        .items(schemas)
        .item(MenuItem::link("audit-log", "/audit").visible_when(|_: &S| crate::access::reads("/audit")))
}

/// The menu of the styles of Bails Widgets and of the languages, which keeps what the user chooses.
pub fn choices<S: Send + Sync + 'static>() -> Menu<S> {
    let themes = Theme::all().into_iter().map(|each| {
        let (name, label) = (each.name().to_owned(), each.label_key());
        let current = each.clone();
        MenuItem::event(format!("style-{name}"), move |_: &mut S, cx: &mut EventContext<'_>| {
            choose_theme(&each, cx);
        })
        .label(move |_: &S| text(&label))
        .current_when(move |_: &S| theme() == current)
    });
    let languages = LANGUAGES.iter().map(|(code, name)| {
        MenuItem::event(format!("language-{code}"), |_: &mut S, cx: &mut EventContext<'_>| {
            cx.set_language(Language::parse(code));
            cx.add_page();
        })
        .label(|_: &S| (*name).to_owned())
        .current_when(|_: &S| current::language().is_some_and(|language| language.to_string() == *code))
    });
    Menu::new()
        .label(|_: &S| text("choose-settings"))
        .item(MenuItem::submenu("choose-style", themes))
        .item(MenuItem::submenu("choose-language", languages))
}

/// The style the user chose, of the session, else the application's.
fn theme() -> Theme {
    current::request()
        .and_then(|request| request.session::<crate::Visit>().ok()?.theme.clone())
        .and_then(|name| Theme::named(&name))
        .or_else(|| Theme::named(crate::THEME))
        .unwrap_or_default()
}

/// Keeps `theme` in the session and in a cookie, which brings it back in the next one, and shows the page in it.
fn choose_theme(theme: &Theme, cx: &mut EventContext<'_>) {
    let kept = cx
        .session::<crate::Visit>()
        .map(|mut visit| visit.theme = Some(theme.name().to_owned()));
    if let Err(error) = kept {
        return cx.fail(error);
    }
    if let Err(error) = cx.set_cookie(Cookie::new(THEME_COOKIE, theme.name()).max_age(THEME_AGE)) {
        return cx.fail(error);
    }
    cx.add_page();
}

/// Takes the style the cookie keeps into a session that has none, as the sign-in page does, where each begins.
///
/// # Errors
///
/// When the session does not read.
pub fn remember_theme(cx: &PageContext<'_>) -> Result<()> {
    let mut visit = cx.session::<crate::Visit>()?;
    if visit.theme.is_none() {
        visit.theme = cx
            .cookie(THEME_COOKIE)
            .and_then(Theme::named)
            .map(|theme| theme.name().to_owned());
    }
    Ok(())
}

/// The name of the user signed in.
fn user() -> Option<String> {
    current::request()?.session::<crate::Visit>().ok()?.user.clone()
}

/// Signs the user out, and sends them to the sign-in page.
fn sign_out<S>(_: &mut S, cx: &mut EventContext<'_>) {
    if let Ok(mut visit) = cx.session::<crate::Visit>() {
        // The style stays: it is the browser's, not the user's.
        *visit = crate::Visit {
            theme: visit.theme.take(),
            ..crate::Visit::default()
        };
    }
    cx.renew_session();
    if let Err(error) = cx.redirect::<crate::sign_in::Page>(()) {
        cx.fail(error);
    }
}

/// Puts the theme on `<html>`, so the dialogs and the menus take it wherever they open, and its style sheets on the
/// page.
pub struct Appearance;

impl<S: Send + Sync> Component<S> for Appearance {
    fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_html_attribute("class", &theme().classes(), " ")
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        for sheet in Theme::styles() {
            head.style(sheet.url());
        }
        Ok(())
    }
}

/// A button that sends its form, labelled with the text `key`.
pub fn submit<S: Send + Sync + 'static>(key: &'static str) -> impl Component<S> {
    Button::new(move |_: &S| ButtonOptions::new(text(key)).variant(ButtonVariant::Primary))
}

/// The text `key`, in the language of the request.
pub fn text(key: &str) -> String {
    current::request()
        .and_then(|request| request.text(key).ok())
        .unwrap_or_else(|| key.to_owned())
}

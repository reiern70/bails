//! What every page has around it (`layout.html`): the theme and the style sheet, the menu of the tables the user may
//! read, by schema, the audit log, and the user signed in, who signs out there.

use antilia_widgets::{Button, ButtonOptions, ButtonVariant, Menu, MenuItem, Theme};
use bails::{Component, EventContext, Head, Label, Link, Markup, RenderContext, Result, current, template};

#[template("layout.html")]
pub struct LayoutView;

/// The layout of a page, whose template extends `layout.html`.
pub fn layout<S: Send + Sync + 'static>()
-> LayoutView<impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>> {
    LayoutView {
        appearance: Appearance,
        brand: Label::new(|_: &S| crate::TITLE.to_owned()),
        menu: menu(),
        user: Label::new(|_: &S| user().unwrap_or_default()),
        sign_out: Link::new(sign_out::<S>),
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

/// The name of the user signed in.
fn user() -> Option<String> {
    current::request()?.session::<crate::Visit>().ok()?.user.clone()
}

/// Signs the user out, and sends them to the sign-in page.
fn sign_out<S>(_: &mut S, cx: &mut EventContext<'_>) {
    if let Ok(mut visit) = cx.session::<crate::Visit>() {
        *visit = crate::Visit::default();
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
        cx.append_html_attribute("class", &Theme::BROWSER.classes(), " ")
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

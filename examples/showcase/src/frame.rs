//! The frame of every page, as Advanced Widgets' demo has it.

use std::time::SystemTime;

use std::marker::PhantomData;

use antilia_widgets::look::LOOK_ATTRIBUTE;
use antilia_widgets::theme::BOOTSTRAP_MODE_ATTRIBUTE;
use antilia_widgets::{
    Aspect, Dialog, DialogSize, DialogState, Dropdown, Kind, Look, Notifications, PageLoadingVeil, Position, Shade,
    Theme, ThemeChoice, ThrottleButton, ThrottleState, bootstrap_mode,
};
use bails::asset::Asset;
use bails::cookie::Cookie;
use bails::head::{HeadContext, HeadItem, HeadItems};
use bails::model::{Constant, Lens};
use bails::{
    Args, Button, Component, ComponentExt, Container, EventContext, Form, Handle, Head, Label, Language, Link,
    ListView, Markup, PageContext, RenderContext, Result, Text, TextField, WithChildren, current, template,
};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use frameworks::{BOOTSTRAP, DAISYUI, Frameworks};
use serde::{Deserialize, Serialize};
use site_bar::{COOKIE, MAX_AGE, SiteIndex};

use crate::catalog::{DEMOS, Demo, Status};
use crate::style;
use crate::upload_gate::{self, GateState};

const RUNS_WHERE: Handle = Handle::new();

/// The notifications every page has, which the handlers of its demo show again.
pub const NOTIFICATIONS: Handle = Handle::new();

/// The panel that asks who sends files for letters.
pub const UPLOAD_GATE: Handle = Handle::new();
const ABOUT: Handle = Handle::new();

#[template("frame.html")]
pub struct FrameView;

#[template("demo.html")]
pub struct DemoView;

/// The languages, each by its own name.
pub const LANGUAGES: [(&str, &str); 4] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
];

/// What the frame keeps of a page.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Frame {
    pub theme: Theme,
    pub look: Look,
    pub language: String,
    pub runs_where: DialogState,
    pub about: DialogState,
    pub notifications: Position,
    pub frameworks: Option<Frameworks>,
    pub throttle: ThrottleState,
    #[serde(default)]
    pub gate: GateState,
}

impl Frame {
    pub fn of(cx: &PageContext<'_>) -> Frame {
        let chosen = Chosen::of(cx);
        Frame {
            theme: chosen.theme,
            look: chosen.look,
            language: language_of(cx.language()),
            throttle: ThrottleState::new(cx.slowdown()),
            gate: GateState::of_page(),
            ..Frame::default()
        }
    }
}

/// A page's state with a [`Frame`].
pub trait Framed: Send + Sync + 'static {
    fn frame(&self) -> &Frame;
    fn frame_mut(&mut self) -> &mut Frame;

    /// Hears that the user chose the page's theme, in the top bar or with [`theme_choice`].
    fn theme_chosen(&mut self) {}
}

/// A part of the [`Frame`], as a lens.
pub struct Part<S, T: 'static> {
    get: fn(&Frame) -> &T,
    get_mut: fn(&mut Frame) -> &mut T,
    state: PhantomData<fn(&S)>,
}

pub fn part<S, T>(get: fn(&Frame) -> &T, get_mut: fn(&mut Frame) -> &mut T) -> Part<S, T> {
    Part {
        get,
        get_mut,
        state: PhantomData,
    }
}

impl<S: Framed, T: 'static> Lens<S> for Part<S, T> {
    type Target = T;

    fn get<'s>(&self, state: &'s S) -> Option<&'s T> {
        Some((self.get)(state.frame()))
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut T> {
        Some((self.get_mut)(state.frame_mut()))
    }
}

/// The demo's own Teal theme, from `DemoTheme.css`.
pub fn teal() -> Theme {
    Theme::custom("teal", "demo-theme-teal", Shade::Light).expect("Teal is a theme of the showcase's own")
}

/// Advanced Widgets' twelve themes and the demo's own, as its demo offers them, then the browser's.
pub fn themes() -> Vec<Theme> {
    let mut themes = Theme::all();
    themes.retain(|theme| *theme != Theme::BROWSER);
    themes.push(teal());
    themes.push(Theme::BROWSER);
    themes
}

pub fn bootstrap_antilia() -> Look {
    Look::BOOTSTRAP
        .with(Aspect::Color, Look::ANTILIA)
        .with(Aspect::Size, Look::ANTILIA)
}

pub fn looks() -> Vec<Look> {
    vec![Look::ANTILIA, Look::BOOTSTRAP, bootstrap_antilia(), Look::DAISYUI]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub theme: Theme,
    pub look: Look,
}

impl Default for Chosen {
    fn default() -> Self {
        Chosen {
            theme: Theme::DEFAULT,
            look: Look::ANTILIA,
        }
    }
}

impl Chosen {
    /// Parses `<theme>.<look>`, a compound look's spaces as `+`.
    pub fn parse(value: &str) -> Option<Chosen> {
        let (theme, look) = value.split_once('.')?;
        let look = look.replace('+', " ");
        Some(Chosen {
            theme: themes().into_iter().find(|known| known.name() == theme)?,
            look: looks().into_iter().find(|known| known.name() == look)?,
        })
    }

    pub fn value(&self) -> String {
        format!("{}.{}", self.theme.name(), self.look.name().replace(' ', "+"))
    }

    /// The visitor's choice, from the cookie.
    pub fn of(page: &PageContext<'_>) -> Chosen {
        page.cookie(COOKIE).and_then(Chosen::parse).unwrap_or_default()
    }
}

/// The showcase's language for `language`, English by default.
fn language_of(language: &Language) -> String {
    let tag = language.to_string();
    let primary = tag.split('-').next().unwrap_or_default();
    LANGUAGES
        .iter()
        .find(|(code, _)| *code == primary)
        .map_or("en", |(code, _)| code)
        .to_owned()
}

pub fn text(key: &str) -> String {
    current::request()
        .and_then(|request| request.text(key).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// The text `key` with `args`, in the request's language.
pub fn text_with(key: &str, args: &Args) -> String {
    current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// The commit the showcase was built from, when the build names it.
const COMMIT: Option<&str> = option_env!("BAILS_COMMIT");

/// The frame's type: dialogs are told by the children they fill.
macro_rules! frame_view {
    ($state:ty) => {
        FrameView<
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>,
            impl Component<$state>
                + WithChildren<
                    Children = frame_view::RunsWhere<
                        impl Component<$state>
                            + WithChildren<
                                Children = frame_view::runs_where::Support<
                                    impl Component<$state>,
                                    impl Component<$state>,
                                    impl Component<$state>,
                                    impl Component<$state>,
                                >,
                            >,
                    >,
                >,
        >
    };
}

/// The icon of the notifications' page's own kind, the note: a light bulb, Material Design's `lightbulb`, under the
/// Apache License, Version 2.0.
const NOTE_ICON: &str = "M9 21c0 .55.45 1 1 1h4c.55 0 1-.45 1-1v-1H9v1zm3-19C8.14 2 5 5.14 5 9c0 2.38 1.19 4.47 3 5.74V17c0 \
                         .55.45 1 1 1h6c.55 0 1-.45 1-1v-2.26c1.81-1.27 3-3.36 3-5.74 0-3.86-3.14-7-7-7z";

pub fn frame<S: Framed>(notifications: Position) -> frame_view!(S) {
    framed(notifications, false)
}

/// The frame, with the gauge that slows the session down on a demo's page, as Advanced Widgets' demo has it.
fn framed<S: Framed>(notifications: Position, demo: bool) -> frame_view!(S) {
    FrameView {
        appearance: Appearance,
        // no click reaches a widget before the modules of the page have started
        veil: PageLoadingVeil,
        theme: theme_choice(),
        look: Dropdown::new(part(|frame| &frame.look, |frame| &mut frame.look), |_: &S| looks())
            .renderer((|look: &Look| look.name(), look_label))
            .required()
            .on_update("change", chosen::<S>),
        language: Dropdown::new(part(|frame| &frame.language, |frame| &mut frame.language), |_: &S| {
            LANGUAGES.iter().map(|(code, _)| (*code).to_owned()).collect::<Vec<_>>()
        })
        .renderer((|code: &String| code.clone(), |code: &String| own_name(code).to_owned()))
        .required()
        .on_update("change", chose_language::<S>),
        throttle: ThrottleButton::new(part(|frame| &frame.throttle, |frame| &mut frame.throttle))
            .visible_when(move |_: &S| demo),
        runs_where_link: Link::new(open_runs_where::<S>),
        year: Label::new(|_: &S| today().year()),
        build_info: Label::new(|_: &S| {
            text_with("build-info", &Args::new().with("commit", COMMIT.unwrap_or_default()))
        })
        .visible_when(|_: &S| COMMIT.is_some_and(|commit| !commit.is_empty())),
        version: Label::new(|_: &S| env!("CARGO_PKG_VERSION")),
        notifications: Notifications::new()
            .position(notifications)
            .feedback()
            .kind(Kind::new("note", "Note").icon(NOTE_ICON))
            .handle(NOTIFICATIONS),
        runs_where: Dialog::new(part(|frame| &frame.runs_where, |frame| &mut frame.runs_where))
            .labelled_by("what-runs-where-title")
            .width("1400px")
            .with_children(frame_view::RunsWhere {
                support: ListView::new(
                    |_: &S| DEMOS.iter().map(|demo| demo.id).collect::<Vec<_>>(),
                    |id: &'static str| {
                        let demo = Demo::of(id).expect("a demo of the list");
                        frame_view::runs_where::Support {
                            link: Label::new(move |_: &S| Text::new(demo.name_key()))
                                .set_attribute("href", Constant(link_of(demo))),
                            category: Label::new(move |_: &S| Text::new(format!("category-{}", demo.category.key()))),
                            without_javascript: support(demo.without_javascript(), "supported", "not-supported"),
                            themes: support(demo.path().is_some(), "supported", "not-supported"),
                        }
                    },
                ),
            })
            .handle(RUNS_WHERE),
    }
}

pub fn open_runs_where<S: Framed>(state: &mut S, cx: &mut EventContext<'_>) {
    state.frame_mut().runs_where.open(cx, &RUNS_WHERE);
}

/// A demo's page, or its issue.
pub fn link_of(demo: &Demo) -> String {
    match demo.status {
        Status::Shown { path, .. } => path.to_owned(),
        Status::Coming { .. } => demo.issue_url().unwrap_or_default(),
    }
}

fn support<S: Send + Sync + 'static>(yes: bool, supported: &'static str, not: &'static str) -> impl Component<S> {
    let class = if yes {
        "support support--yes"
    } else {
        "support support--no"
    };
    Label::new(move |_: &S| Text::new(if yes { supported } else { not })).set_attribute("class", Constant(class))
}

/// `look-<name>`, its spaces and colons as `-`.
fn look_label(look: &Look) -> String {
    let key = format!("look-{}", look.name().replace([' ', ':'], "-"));
    text(&key)
}

fn own_name(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or("English", |(_, name)| name)
}

/// The choice of the page's theme, as in the top bar.
pub fn theme_choice<S: Framed>() -> impl Component<S> {
    ThemeChoice::updating(
        part(|frame| &frame.theme, |frame| &mut frame.theme),
        themes(),
        |state: &mut S, cx: &mut EventContext<'_>| {
            state.theme_chosen();
            chosen(state, cx);
        },
    )
}

/// Keeps the theme and look in the site's cookie and reloads.
fn chosen<S: Framed>(state: &mut S, cx: &mut EventContext<'_>) {
    let frame = state.frame();
    let chosen = Chosen {
        theme: frame.theme.clone(),
        look: frame.look,
    };
    let cookie = Cookie::new(COOKIE, chosen.value()).max_age(MAX_AGE);
    let cookie = match cx.extension::<SiteIndex>().and_then(SiteIndex::cookie_domain) {
        Some(domain) => cookie.domain(domain),
        None => cookie,
    };
    if let Err(error) = cx.set_cookie(cookie) {
        return cx.fail(error);
    }
    cx.add_page();
}

/// Keeps the language and reloads.
fn chose_language<S: Framed>(state: &mut S, cx: &mut EventContext<'_>) {
    let language = Language::parse(&state.frame().language);
    cx.set_language(language);
    cx.add_page();
}

/// Puts the theme and look on `<html>` and their sheets in the head.
pub struct Appearance;

impl<S: Framed> Component<S> for Appearance {
    fn render(&self, _markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let frame = state.frame();
        cx.append_html_attribute("class", &frame.theme.classes(), " ")?;
        cx.append_html_attribute("class", &frame.look.element_classes(), " ")?;
        cx.html_attribute(LOOK_ATTRIBUTE, &frame.look.name())?;
        if let Some(mode) = bootstrap_mode(Some(&frame.theme), Some(&frame.look)) {
            cx.html_attribute(BOOTSTRAP_MODE_ATTRIBUTE, mode)?;
        }
        Ok(())
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        let frame = state.frame();
        for sheet in Theme::styles() {
            head.style(sheet.url());
        }
        let frameworks = frame
            .frameworks
            .unwrap_or_else(|| Frameworks::of(Some(&frame.theme), Some(&frame.look)));
        for sheet in frameworks.sheets() {
            head.style(sheet.url());
        }
        for sheet in frame.look.styles() {
            head.style(sheet.url());
        }
        for sheet in style::ALL {
            head.style(sheet.url());
        }
        Ok(())
    }
}

/// Today, in UTC.
pub fn today() -> NaiveDate {
    DateTime::<Utc>::from(SystemTime::now()).date_naive()
}

/// The order of the style sheets in Advanced Widgets' demo: the framework's, the widgets', the frame's, then the
/// page's, so that each wins over those before it, and the showcase's own last.
pub fn sheets_in_order(_cx: &HeadContext<'_>, head: &mut HeadItems) {
    let keys = |sheets: &[&Asset]| -> Vec<String> {
        sheets
            .iter()
            .map(|sheet| HeadItem::style(sheet.url()).key().into_owned())
            .collect()
    };
    let frameworks = keys(&[&BOOTSTRAP, &DAISYUI]);
    let frame = keys(&[&style::BASE, &style::TEAL]);
    let own = keys(&[&style::SHOWCASE]);
    let widgets = keys(&[&style::BUTTONS]);
    head.sort_by_key(|item| {
        let key = item.key();
        let is = |keys: &[String]| keys.iter().any(|other| *other == key);
        if is(&frameworks) {
            0
        } else if is(&frame) {
            2
        } else if is(&own) {
            4
        } else if key.contains("/_bails/showcase/") && key.ends_with(".css") && !is(&widgets) {
            3
        } else {
            1
        }
    });
}

/// A demo page's header and its dialog about the demo.
#[expect(
    clippy::type_complexity,
    reason = "the frame and the dialog are told by the children they fill"
)]
pub fn demo<S: Framed>(
    notifications: Position,
    demo: &'static Demo,
) -> DemoView<
    frame_view!(S),
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>
    + WithChildren<
        Children = demo_view::UploadGate<
            impl Component<S>,
            impl Component<S>,
            impl Component<S>,
            impl Component<S>,
            impl Component<S>,
        >,
    >,
    impl Component<S> + WithChildren<Children = demo_view::About<impl Component<S>, impl Component<S>>>,
> {
    DemoView {
        layout: framed(notifications, true),
        previous: Step::before(demo),
        next: Step::after(demo),
        demo_title: Label::new(move |_: &S| Text::new(demo.title_key())),
        gap: Container::empty().visible_when(move |_: &S| demo.gap()),
        upload_gate: Form::new(demo_view::UploadGate {
            gate_error: Label::new(|state: &S| state.frame().gate.error.clone().unwrap_or_default())
                .visible_when(|state: &S| state.frame().gate.error.is_some()),
            captcha_image: Container::empty().set_attribute("src", upload_gate::image_url::<S>),
            captcha_another: Link::new(upload_gate::another::<S>),
            captcha_answer: TextField::new(part(|frame| &frame.gate.answer, |frame| &mut frame.gate.answer))
                .max_length(16),
            gate_submit: Button::new(upload_gate::answer::<S>),
        })
        .visible_when(move |_: &S| demo.takes_files() && !upload_gate::is_open())
        .handle(UPLOAD_GATE),
        about_open: Link::new(|state: &mut S, cx| state.frame_mut().about.open(cx, &ABOUT)),
        code: Container::empty().set_attribute("href", Constant(demo.source_url().unwrap_or_default())),
        about: Dialog::new(part(|frame| &frame.about, |frame| &mut frame.about))
            .labelled_by("about-title")
            .size(DialogSize::Medium)
            .width("52em")
            .with_children(demo_view::About {
                about_title: Label::new(move |_: &S| Text::new(demo.title_key())),
                explanation: Explanation(move |_: &S| demo),
            })
            .handle(ABOUT),
    }
}

/// What a demo is about: its paragraphs, and those that are items in a list.
pub struct Explanation<F>(pub F);

impl<S, F> Component<S> for Explanation<F>
where
    F: Fn(&S) -> &'static Demo + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let demo = (self.0)(state);
        let items = demo.explanation_items();
        let mut paragraphs = Vec::new();
        for (index, key) in demo.explanation_keys().into_iter().enumerate() {
            let number = index + 1;
            let title = match demo.explanation_titled().contains(&number) {
                true => Some(cx.text(&format!("{key}-title"))?),
                false => None,
            };
            paragraphs.push((number, title, cx.text(&key)?));
        }
        cx.open_tag(markup);
        let out = cx.out();
        for (number, title, text) in paragraphs {
            let item = items.contains(&number);
            if item && number == *items.start() {
                out.markup("<ul>");
            }
            out.markup(if item { "<li>" } else { "<p>" });
            if let Some(title) = title {
                out.markup("<b>");
                out.text(&title);
                out.markup("</b> ");
            }
            out.text(&text);
            out.markup(if item { "</li>" } else { "</p>" });
            if item && number == *items.end() {
                out.markup("</ul>");
            }
        }
        cx.close_tag(markup);
        Ok(())
    }
}

/// The link to the previous or next demo shown.
struct Step {
    demo: Option<&'static Demo>,
    after: bool,
}

impl Step {
    fn before(demo: &Demo) -> Step {
        Step {
            demo: demo.previous(),
            after: false,
        }
    }

    fn after(demo: &Demo) -> Step {
        Step {
            demo: demo.next(),
            after: true,
        }
    }
}

impl<S> Component<S> for Step {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(demo) = self.demo else {
            return Ok(());
        };
        let name = cx.text(&demo.name_key())?;
        cx.set_attribute("href", demo.path().unwrap_or("/"));
        cx.open_tag(markup);
        let out = cx.out();
        if self.after {
            out.text(&name);
            out.markup(" &rsaquo;");
        } else {
            out.markup("&lsaquo; ");
            out.text(&name);
        }
        cx.close_tag(markup);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_as_the_site_keeps_it_with_the_showcases_own() {
        for theme in themes() {
            for look in looks() {
                let chosen = Chosen {
                    theme: theme.clone(),
                    look,
                };
                let value = chosen.value();
                assert!(
                    value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b".-+:".contains(&byte)),
                    "{value}"
                );
                assert_eq!(Chosen::parse(&value), Some(chosen));
            }
        }
        assert_eq!(
            Chosen {
                theme: teal(),
                look: bootstrap_antilia()
            }
            .value(),
            "teal.bootstrap+color:antilia+size:antilia"
        );
        assert_eq!(Chosen::parse("dark.bootstrap").unwrap().theme, Theme::DARK);
        assert_eq!(Chosen::parse("nothing.antilia"), None);
        assert_eq!(Chosen::parse("dark"), None);
    }
}

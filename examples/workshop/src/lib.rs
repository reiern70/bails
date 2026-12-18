//! The workshop (#186): two sessions, each with its seats, and a link that reserves one. A reservation is an Ajax call
//! with attributes of its own, which the client keeps to:
//!
//! - its indicator: while the call waits or is on its way, the ring and the words next to the link show and the link
//!   is `aria-busy`, in place of the veil over the whole page;
//! - the parameters of a function of the page's script, `page.js`: the visitor's time zone, as the browser names it,
//!   which the handler reads typed, as a [`Zone`], to say when the reminder goes. It is the user's input: one that is no
//!   time zone fails the call as a bad request.
//!
//! The workshop's clock renders itself again every second, by a timer: each tick is an Ajax call of its own, which
//! shows no veil, waits while the browser hides the page, and keeps the visitor's session alive while it shows it.
//!
//! Under it the page says what the visitor's browser told of itself as the page loaded, its time zone, languages,
//! window and screen, which the session keeps for the visit's other requests.
//!
//! The sign-up form checks what the visitor types as they go, without taking it: once they stopped typing, the form's
//! fields go by Ajax and the form shows what it refuses, while the field keeps the focus and what was typed. Its
//! level is a group of radio buttons and its topics a group of check boxes; the note says how many characters are
//! left as the visitor types it, by its own Ajax behavior.
//!
//! Without JavaScript the links reserve all the same, as links, and the reminder goes at the workshop's time; the
//! clock shows the time the page loaded; the browser tells nothing; the form checks what was typed when it is sent.
//!
//! The application adds a `<meta>` description and the browser's theme color to every page's head (#182), which the
//! page then does not write itself, and its decorator moves the scripts the page's components ask for, the page's
//! own, to the end of the `<body>`, out of the way of the first paint, in its pages and in their Ajax answers.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, in the language the browser's `Accept-Language`
//! chooses (#224): the page's, the choices of the form, what the labels say, the messages of the handlers and of the
//! form's checks, and the page's description, which the decorator puts in the request's language. The labels show
//! texts the code names, `Label::text` and `Text`, in the language of each render (#243); what the browser told, a
//! sentence put together of texts, reads them from the request being answered (#364).
//!
//! `main.rs` serves the application on Axum, and `tests/workshop.rs` drives it with the tester.

use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::ajax::{AjaxAttributes, Timer};
use bails::asset::{Asset, Bundle};
use bails::client_info::ClientInfo;
use bails::component::{child_of, for_each_child_of};
use bails::form::{ChoiceRenderer, FeedbackPanel, FormTextsExt, Length};
use bails::head::{HeadContext, HeadItem, HeadItems};
use bails::{
    App, AppBuilder, Args, Button, CheckBoxMultipleChoice, Child, Children, Component, ComponentExt, Container,
    EventContext, Form, Head, Label, Link, Markup, Mode, Page, PageContext, RadioChoice, RenderContext, Result, Text,
    TextArea, TextField, Texts, WithChildren, current, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("page.html")]
struct PageView;

/// The page's script, which gives the reservations the visitor's time zone.
pub static SCRIPT: Asset = bails::asset!("page.js");

/// The page's style sheet.
pub static STYLE: Asset = bails::asset!("page.css");

/// The sign-up form's style sheet, which production serves with the page's as one, `workshop/site.css` (#182).
pub static FORM_STYLE: Asset = bails::asset!("form.css");

/// The seats of a session.
pub const SEATS: u32 = 12;

/// One of the workshop's sessions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Session {
    /// From 9:00 to 12:00.
    Morning,
    /// From 14:00 to 17:00.
    Afternoon,
}

impl Session {
    /// The session's name, in the ids of the page and in its texts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
        }
    }
}

/// The most characters of the note for the teacher.
pub const NOTE_LIMIT: usize = 140;

/// The levels of Rust a visitor may have, as the form sends them; each shows its text `level-<level>`, `level-some`.
pub const LEVELS: [&str; 3] = ["new", "some", "seasoned"];

/// The topics a visitor may want to learn, as the form sends them; each shows its text `topic-<topic>`.
pub const TOPICS: [&str; 4] = ["ownership", "async", "web", "testing"];

/// What the page keeps: the seats each session has left, what the last reservation said, and the sign-up form.
#[derive(Debug, Serialize, Deserialize)]
pub struct Workshop {
    /// The seats the morning has left.
    pub morning: u32,
    /// The seats the afternoon has left.
    pub afternoon: u32,
    /// The last reservation, which the page tells of.
    pub said: Option<Reservation>,
    /// What the visitor's browser told of itself.
    pub browser: Option<ClientInfo>,
    /// What the visitor told about themselves.
    pub signup: Signup,
}

/// A seat reserved: of which session, and the visitor's time zone, when the call brought it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reservation {
    /// The session.
    pub session: Session,
    /// The visitor's time zone, `Europe/Madrid`.
    pub zone: Option<String>,
}

/// What the sign-up form takes.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Signup {
    /// The visitor's name.
    pub name: String,
    /// Their Rust, one of [`LEVELS`].
    pub level: String,
    /// What they want to learn, of [`TOPICS`].
    pub topics: Vec<String>,
    /// A note for the teacher.
    pub note: String,
}

impl Default for Workshop {
    fn default() -> Self {
        Self {
            morning: SEATS,
            afternoon: SEATS,
            said: None,
            browser: None,
            signup: Signup::default(),
        }
    }
}

impl Workshop {
    /// The seats `session` has left.
    pub fn left(&self, session: Session) -> u32 {
        match session {
            Session::Morning => self.morning,
            Session::Afternoon => self.afternoon,
        }
    }

    fn left_mut(&mut self, session: Session) -> &mut u32 {
        match session {
            Session::Morning => &mut self.morning,
            Session::Afternoon => &mut self.afternoon,
        }
    }
}

/// A time zone as the browser names it, `Europe/Madrid`: up to 64 ASCII letters, digits, `/`, `_`, `+` and `-`. The
/// page's script sends it; the handler reads it as the user's input, which could be anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone(String);

impl FromStr for Zone {
    type Err = NoZone;

    fn from_str(name: &str) -> std::result::Result<Self, NoZone> {
        let fits = !name.is_empty()
            && name.len() <= 64
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'+' | b'-'));
        if fits { Ok(Self(name.to_owned())) } else { Err(NoZone) }
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What [`Zone::from_str`] says of a name that is no time zone's.
#[derive(Debug)]
pub struct NoZone;

/// The page, at `/`.
pub struct WorkshopPage;

impl Page for WorkshopPage {
    type Params = ();
    type State = Workshop;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Workshop> {
        Ok(Workshop::default())
    }

    fn build(_workshop: &Workshop) -> Box<dyn Component<Workshop>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                clock: Label::new(|_: &Workshop| clock(SystemTime::now()))
                    .self_updating(Timer::every(Duration::from_secs(1))),
                // What the browser tells of itself as the page loads.
                browser: Label::new(|workshop: &Workshop| {
                    workshop
                        .browser
                        .as_ref()
                        .map_or_else(|| text("browser-yet", &Args::new()), browser)
                })
                .on_client_info(|workshop: &mut Workshop, cx| {
                    workshop.browser = cx.client_info();
                    cx.add("page:browser");
                }),
                morning: Container::new(page_view::page::Morning {
                    left: seats_left(Session::Morning),
                    seats: seats(Session::Morning),
                    reserve: reserve(Session::Morning),
                })
                .with_markup_id(),
                afternoon: Container::new(page_view::page::Afternoon {
                    left: seats_left(Session::Afternoon),
                    seats: seats(Session::Afternoon),
                    reserve: reserve(Session::Afternoon),
                })
                .with_markup_id(),
                said: Label::new(|workshop: &Workshop| match &workshop.said {
                    Some(reservation) => said(reservation),
                    None => Text::new("nothing-reserved"),
                })
                .with_markup_id(),
                // The sign-up form checks what the visitor types as they go, and takes it when they send it.
                signup: Form::new(page_view::page::Signup {
                    feedback: FeedbackPanel::new(),
                    name: TextField::new(lens!(Workshop => signup.name))
                        .required()
                        .validator(Length::between(2, 40)),
                    level: RadioChoice::new(lens!(Workshop => signup.level), |_: &Workshop| strings(&LEVELS))
                        .renderer(Worded("level"))
                        .required(),
                    topics: CheckBoxMultipleChoice::new(lens!(Workshop => signup.topics), |_: &Workshop| {
                        strings(&TOPICS)
                    })
                    .renderer(Worded("topic"))
                    .required(),
                    note: TextArea::new(lens!(Workshop => signup.note))
                        .validator(Length::max(NOTE_LIMIT))
                        .on_change(|_: &mut Workshop, cx| cx.add("page:signup:left"))
                        .on_update_error(|_: &mut Workshop, cx| {
                            cx.add("page:signup:feedback");
                            cx.add("page:signup:note");
                        }),
                    left: Label::text("characters-left", |workshop: &Workshop| {
                        Args::new().with("left", NOTE_LIMIT.saturating_sub(workshop.signup.note.chars().count()))
                    })
                    .with_markup_id(),
                    send: Button::new(|workshop: &mut Workshop, cx| {
                        let signup = &workshop.signup;
                        let topics: Vec<String> = signup
                            .topics
                            .iter()
                            .map(|topic| told(cx, &format!("topic-{topic}"), &Args::new()))
                            .collect();
                        let args = Args::new()
                            .with("name", signup.name.clone())
                            .with("topics", topics.join(", "));
                        let thanks = told(cx, "thanks", &args);
                        cx.success(thanks);
                    }),
                })
                .validating(|_: &mut Workshop, cx| cx.add("page:signup")),
            })
            .with_markup_id(),
        })
    }
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

/// Shows a choice, which the form keeps as a word, `some`, with its text `<prefix>-<word>`, `level-some`, in the
/// request's language: a renderer Bails may give itself (#264).
struct Worded(&'static str);

impl ChoiceRenderer<String> for Worded {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        cx.text(&format!("{}-{choice}", self.0))
            .unwrap_or_else(|_| choice.clone())
    }
}

/// The application's text `key` with `args`, in the language of the request being answered: what the browser told, a
/// sentence of parts that are texts of their own, put together, which a `Text`'s arguments cannot hold yet (#364).
/// The key itself when there is no such text, which the tests' check of the texts rules out.
fn text(key: &str, args: &Args) -> String {
    current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// The text `key` with `args` in the event's language; the key itself when there is no such text.
fn told(cx: &EventContext<'_>, key: &str, args: &Args) -> String {
    cx.text_with(key, args).unwrap_or_else(|_| key.to_owned())
}

/// What the page says of `reservation`: when the reminder goes, at 9:00 of the day before in the visitor's time zone,
/// when the call brought it, else in the workshop's.
fn said(reservation: &Reservation) -> Text {
    let session = reservation.session.name();
    match &reservation.zone {
        Some(zone) => Text::new("reserved-in-zone")
            .with("session", session)
            .with("zone", zone.clone()),
        None => Text::new("reserved").with("session", session),
    }
}

/// The time of the workshop's clock at `now`, `hh:mm:ss UTC`.
pub fn clock(now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() % 86_400;
    format!("{:02}:{:02}:{:02} UTC", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// What `client` says of the visitor's browser, in a sentence, in the request's language.
fn browser(client: &ClientInfo) -> String {
    let mut parts = Vec::new();
    if let Some(zone) = client.time_zone() {
        parts.push(text("browser-zone", &Args::new().with("zone", zone.to_owned())));
    }
    match client.languages() {
        [] => {}
        [one] => parts.push(text("browser-language", &Args::new().with("language", one.clone()))),
        [all @ .., last] => parts.push(text(
            "browser-languages",
            &Args::new().with("all", all.join(", ")).with("last", last.clone()),
        )),
    }
    let size = |width: u32, height: u32| {
        Args::new()
            .with("width", width.to_string())
            .with("height", height.to_string())
    };
    if let Some(window) = client.window() {
        parts.push(text("browser-window", &size(window.width, window.height)));
    }
    if let Some(screen) = client.screen() {
        parts.push(text("browser-screen", &size(screen.width, screen.height)));
    }
    if let Some(dark) = client.dark() {
        parts.push(text(if dark { "browser-dark" } else { "browser-light" }, &Args::new()));
    }
    if parts.is_empty() {
        text("browser-nothing", &Args::new())
    } else {
        text("browser-told", &Args::new().with("parts", parts.join(", ")))
    }
}

/// The seats `session` has left.
fn seats_left(session: Session) -> impl Component<Workshop> {
    Label::new(move |workshop: &Workshop| workshop.left(session))
}

/// The words after the seats `session` has left, `seats left`, in the number their count asks for.
fn seats(session: Session) -> impl Component<Workshop> {
    Label::text("seats-left", move |workshop: &Workshop| {
        Args::new().with("left", workshop.left(session))
    })
}

/// The link that reserves a seat of `session`, while it has one: its calls show the indicator next to it, and send
/// the visitor's time zone, which the page's script gives.
fn reserve(session: Session) -> impl Component<Workshop> {
    Link::new(move |workshop: &mut Workshop, cx| reserved(session, workshop, cx))
        .enabled_when(move |workshop: &Workshop| workshop.left(session) > 0)
        .ajax_attributes(
            "click",
            AjaxAttributes::new()
                .indicator(format!("reserving-{}", session.name()))
                .dynamic_params("zone"),
        )
}

/// Takes a seat of `session`, and says when the reminder goes: at 9:00 of the day before in the visitor's time zone,
/// when the call brought it, else in the workshop's. A zone that is no time zone fails the call.
fn reserved(session: Session, workshop: &mut Workshop, cx: &mut EventContext<'_>) {
    let zone = match cx.param::<Zone>("zone") {
        Ok(zone) => zone,
        Err(error) => return cx.fail(error),
    };
    let left = workshop.left_mut(session);
    let Some(now) = left.checked_sub(1) else {
        return;
    };
    *left = now;
    workshop.said = Some(Reservation {
        session,
        zone: zone.map(|zone| zone.to_string()),
    });
    cx.add("page:morning");
    cx.add("page:afternoon");
    cx.add("page:said");
}

/// The page's `<body>`, which asks for its script and its style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Workshop>> Component<Workshop> for Body<C> {
    fn render(&self, markup: &Markup, workshop: &Workshop, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, workshop)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _workshop: &Workshop, id: &str) -> Option<Child<'a, Workshop>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _workshop: &Workshop,
        visit: &mut dyn FnMut(&str, Child<'_, Workshop>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _workshop: &Workshop, head: &mut Head<'_>) -> Result<()> {
        head.script(SCRIPT.url()).style(STYLE.url()).style(FORM_STYLE.url());
        Ok(())
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// The application's texts, in English, Spanish, French and German, English being the default: the page's, the
/// labels' and the handlers', and the messages of the sign-up form's checks.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .form_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .default_language("en")
        .build()
        .expect("the workshop's texts read")
}

/// The page's description, in English: the decorator puts the text `description` in its place, in the request's
/// language.
const DESCRIPTION: &str = "Rust on the web: two sessions of a workshop, a seat reserved in a click";

/// What [`app`] is built from.
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<WorkshopPage>("/")
        .asset(&SCRIPT)
        .bundle(Bundle::styles("workshop/site.css", [&STYLE, &FORM_STYLE]))
        .texts(texts())
        .head(HeadItem::meta("description", DESCRIPTION))
        .head(HeadItem::meta("theme-color", THEME_COLOR))
        .head_decorator(decorated)
        .mode(mode)
}

/// The browser's color for the workshop's pages, around them.
pub const THEME_COLOR: &str = "#1f2a5c";

/// Moves every script of the page to the end of its `<body>` (#182), where it no longer holds up the first paint: what
/// Wicket's `JavaScriptFilteredIntoFooterHeaderResponse` does. And says the page's description in the request's
/// language.
fn decorated(_cx: &HeadContext<'_>, head: &mut HeadItems) {
    for item in head.iter_mut().filter(|item| item.is_script()) {
        item.set_body_end(true);
    }
    if let Some(description) = current::request().and_then(|request| request.text("description").ok()) {
        head.replace("name description", HeadItem::meta("description", description));
    }
}

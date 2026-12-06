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
//! `main.rs` serves the application on Axum, and `tests/workshop.rs` drives it with the tester.

use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::ajax::{AjaxAttributes, Timer};
use bails::asset::{Asset, Bundle};
use bails::client_info::ClientInfo;
use bails::component::{child_of, for_each_child_of};
use bails::form::{FeedbackPanel, Length};
use bails::head::{HeadContext, HeadItem, HeadItems};
use bails::{
    App, AppBuilder, Button, CheckBoxMultipleChoice, Child, Children, Component, ComponentExt, Container, EventContext,
    Form, Head, Label, Link, Markup, Mode, Page, PageContext, RadioChoice, RenderContext, Result, TextArea, TextField,
    Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("page.html")]
struct PageView;

/// The page's script, which gives the reservations the visitor's time zone.
pub static SCRIPT: Asset = Asset::new(
    "workshop/page.js",
    "text/javascript; charset=utf-8",
    include_bytes!("page.js"),
);

/// The page's style sheet.
pub static STYLE: Asset = Asset::new(
    "workshop/page.css",
    "text/css; charset=utf-8",
    include_bytes!("page.css"),
);

/// The sign-up form's style sheet, which production serves with the page's as one, `workshop/site.css` (#182).
pub static FORM_STYLE: Asset = Asset::new(
    "workshop/form.css",
    "text/css; charset=utf-8",
    include_bytes!("form.css"),
);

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
    /// The session's name in the page's words.
    pub fn name(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
        }
    }
}

/// The most characters of the note for the teacher.
pub const NOTE_LIMIT: usize = 140;

/// The levels of Rust a visitor may have.
pub const LEVELS: [&str; 3] = ["New to it", "Some Rust", "Seasoned"];

/// The topics a visitor may want to learn.
pub const TOPICS: [&str; 4] = ["Ownership", "Async", "Web pages", "Testing"];

/// What the page keeps: the seats each session has left, what the last reservation said, and the sign-up form.
#[derive(Debug, Serialize, Deserialize)]
pub struct Workshop {
    /// The seats the morning has left.
    pub morning: u32,
    /// The seats the afternoon has left.
    pub afternoon: u32,
    /// What the last reservation said.
    pub said: Option<String>,
    /// What the visitor's browser told of itself.
    pub browser: Option<String>,
    /// What the visitor told about themselves.
    pub signup: Signup,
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
                        .clone()
                        .unwrap_or_else(|| "Your browser has told nothing of itself yet.".into())
                })
                .on_client_info(|workshop: &mut Workshop, cx| {
                    workshop.browser = cx.client_info().map(|client| browser(&client));
                    cx.add("page:browser");
                }),
                morning: Container::new(page_view::page::Morning {
                    left: seats_left(Session::Morning),
                    reserve: reserve(Session::Morning),
                }),
                afternoon: Container::new(page_view::page::Afternoon {
                    left: seats_left(Session::Afternoon),
                    reserve: reserve(Session::Afternoon),
                }),
                said: Label::new(|workshop: &Workshop| {
                    workshop.said.clone().unwrap_or_else(|| "No seat reserved yet.".into())
                }),
                // The sign-up form checks what the visitor types as they go, and takes it when they send it.
                signup: Form::new(page_view::page::Signup {
                    feedback: FeedbackPanel::new(),
                    name: TextField::new(lens!(Workshop => signup.name))
                        .required()
                        .validator(Length::between(2, 40)),
                    level: RadioChoice::new(lens!(Workshop => signup.level), |_: &Workshop| strings(&LEVELS))
                        .required(),
                    topics: CheckBoxMultipleChoice::new(lens!(Workshop => signup.topics), |_: &Workshop| {
                        strings(&TOPICS)
                    })
                    .required(),
                    note: TextArea::new(lens!(Workshop => signup.note))
                        .validator(Length::max(NOTE_LIMIT))
                        .on_change(|_: &mut Workshop, cx| cx.add("page:signup:left"))
                        .on_update_error(|_: &mut Workshop, cx| {
                            cx.add("page:signup:feedback");
                            cx.add("page:signup:note");
                        }),
                    left: Label::new(|workshop: &Workshop| {
                        let left = NOTE_LIMIT.saturating_sub(workshop.signup.note.chars().count());
                        format!("{left} characters left")
                    }),
                    send: Button::new(|workshop: &mut Workshop, cx| {
                        let signup = &workshop.signup;
                        cx.success(format!(
                            "Thank you, {}: see you at the workshop, ready for {}.",
                            signup.name,
                            signup.topics.join(", ").to_lowercase()
                        ));
                    }),
                })
                .validating(|_: &mut Workshop, cx| cx.add("page:signup")),
            }),
        })
    }
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

/// The time of the workshop's clock at `now`, `hh:mm:ss UTC`.
pub fn clock(now: SystemTime) -> String {
    let seconds = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() % 86_400;
    format!("{:02}:{:02}:{:02} UTC", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// What `client` says of the visitor's browser, in a sentence.
pub fn browser(client: &ClientInfo) -> String {
    let mut parts = Vec::new();
    if let Some(zone) = client.time_zone() {
        parts.push(format!("the time zone {zone}"));
    }
    match client.languages() {
        [] => {}
        [one] => parts.push(format!("the language {one}")),
        [all @ .., last] => parts.push(format!("the languages {} and {last}", all.join(", "))),
    }
    if let Some(window) = client.window() {
        parts.push(format!("a window of {} × {}", window.width, window.height));
    }
    if let Some(screen) = client.screen() {
        parts.push(format!("a screen of {} × {}", screen.width, screen.height));
    }
    if let Some(dark) = client.dark() {
        parts.push(if dark { "a dark scheme" } else { "a light scheme" }.to_owned());
    }
    if parts.is_empty() {
        "Your browser told nothing of itself.".to_owned()
    } else {
        format!("Your browser told of {}.", parts.join(", "))
    }
}

/// The seats `session` has left.
fn seats_left(session: Session) -> impl Component<Workshop> {
    Label::new(move |workshop: &Workshop| workshop.left(session))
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
    let at = zone.map_or_else(|| "the workshop's time".to_owned(), |zone| format!("your time, {zone}"));
    workshop.said = Some(format!(
        "A seat is yours in the {} session. The reminder goes the day before, at 9:00 {at}.",
        session.name()
    ));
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

/// The labels of the sign-up form's fields, for its messages, in the page's own bundle.
const PAGE_TEXTS: &str = "
page-signup-name-label = Your name
page-signup-level-label = Your Rust
page-signup-topics-label = What you want to learn
page-signup-note-label = The note
";

/// What [`app`] is built from.
pub fn builder(mode: Mode) -> AppBuilder {
    let texts = Texts::builder()
        .add_template("page", "en", PAGE_TEXTS)
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<WorkshopPage>("/")
        .asset(&SCRIPT)
        .bundle(Bundle::styles("workshop/site.css", [&STYLE, &FORM_STYLE]))
        .texts(texts)
        .head(HeadItem::meta(
            "description",
            "Rust on the web: two sessions of a workshop, a seat reserved in a click",
        ))
        .head(HeadItem::meta("theme-color", THEME_COLOR))
        .head_decorator(scripts_at_body_end)
        .mode(mode)
}

/// The browser's color for the workshop's pages, around them.
pub const THEME_COLOR: &str = "#1f2a5c";

/// Moves every script of the page to the end of its `<body>` (#182), where it no longer holds up the first paint: what
/// Wicket's `JavaScriptFilteredIntoFooterHeaderResponse` does.
fn scripts_at_body_end(_cx: &HeadContext<'_>, head: &mut HeadItems) {
    for item in head.iter_mut().filter(|item| item.is_script()) {
        item.set_body_end(true);
    }
}

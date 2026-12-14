//! The application's listeners at work (#181): one value, a [`Journal`], is its request, page, component, session and
//! application listener at once. It hears every request, with what Bails made of it, and each page made, shown again,
//! its events and its versions, each component rendered, each session created, renewed and ended, and the
//! application's start and stop. It logs a summary of each request, counts the sessions kept, and gives each request
//! a [`Trace`] of what was heard of it, in order, which the page shows.
//!
//! The page, at `/`, shows what was heard of the request that renders it, so far: the request began, Bails resolved
//! it, the page was made or a stored version opened, the event handled and the version saved, the render started.
//! A click is answered by Ajax with what was heard of the click; another link is refused by the journal's page
//! listener before its handler, as an application's rule for every page would refuse it, in one place. The page also
//! shows the sessions kept now, which signing in, out and choosing a language change; what the pages counted; and the
//! last requests answered, with their status, their outcome, the time they took and the components they rendered.
//!
//! In development, the journal's component listener gives every component's element a `data-testid` with the id of its
//! path, for a browser's tests, whether the element carries that id or not.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`.
//!
//! `main.rs` serves the application on Axum, prints the journal's log, and stops the application on Ctrl-C, which the
//! journal's application listener hears; `tests/lifecycle.rs` drives it with the tester.

mod journal;

use antilia_widgets::WidgetTextsExt;
use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::lifecycle::{Rendered, Resolved};
use bails::{
    App, AppBuilder, Args, Child, Children, Component, ComponentExt, Container, DataPage, Error, ErrorKind, Head,
    Label, Link, ListView, Loaded, Markup, Mode, Page, PageContext, RenderContext, Result, SessionEndGuard, Text,
    Texts, WithChildren, current, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

pub use journal::{Counts, Heard, Journal, KEPT, Pages, REFUSED, Sessions, Summary, Trace, short};

#[template("page.html")]
struct PageView;

/// The page's style sheet.
pub static STYLE: Asset = Asset::new(
    "lifecycle/page.css",
    "text/css; charset=utf-8",
    include_bytes!("page.css"),
);

/// The user the page signs in.
pub const USER: &str = "Ana";

/// What the page keeps between requests: how many times its link was clicked.
#[derive(Default, Serialize, Deserialize)]
pub struct Clicks {
    /// The clicks on the page's link.
    pub clicks: u32,
}

/// What the session keeps: the user signed in, if any.
#[derive(Default, Serialize, Deserialize)]
pub struct Visit {
    /// The user signed in.
    pub user: Option<String>,
}

/// What the page loads for each request: the journal, the request's trace, the user signed in, and the summaries of
/// the requests answered before it.
pub struct Now {
    journal: Journal,
    trace: Trace,
    user: Option<String>,
    requests: Vec<Summary>,
}

/// What the page's tree reads.
pub type View = Loaded<Clicks, Now>;

/// The page, at `/`.
pub struct LifecyclePage;

impl DataPage for LifecyclePage {
    type Params = ();
    type State = Clicks;
    type Data = Now;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks::default())
    }

    async fn load(_clicks: &Clicks, cx: &PageContext<'_>) -> Result<Now> {
        let journal = cx
            .extension::<Journal>()
            .cloned()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "there is no journal in the request's extensions"))?;
        Ok(Now {
            requests: journal.requests(),
            journal,
            trace: cx.extension::<Trace>().cloned().unwrap_or_default(),
            user: cx.session::<Visit>()?.user.clone(),
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        use page_view::page;

        Box::new(PageView {
            page: Body(page_view::Page {
                // The bar's choice of a language keeps it in the session: a session created, or its language
                // changed.
                site_bar: SiteBar::new(),
                this_request: Container::new(page::ThisRequest {
                    heard: ListView::new(
                        |page: &View| (0..page.data().trace.heard().len()).collect::<Vec<_>>(),
                        |index: usize| page::this_request::Heard {
                            said: Label::new(move |page: &View| {
                                page.data().trace.heard().get(index).map(told).unwrap_or_default()
                            }),
                        },
                    ),
                    // Answered by Ajax with what was heard of the click, and what the journal counted since.
                    click: Link::new(|page: &mut View, cx| {
                        page.clicks += 1;
                        for section in ["page:this_request", "page:sessions", "page:pages", "page:requests"] {
                            cx.add(section);
                        }
                    }),
                    clicks: Label::new(|page: &View| page.clicks),
                    // The journal's page listener refuses its events before they reach this handler.
                    refused: Link::new(|page: &mut View, _cx| page.clicks += 1000),
                })
                .with_markup_id(),
                sessions: Container::new(page::Sessions {
                    live: Label::text("sessions-live", |page: &View| {
                        Args::new().with("count", counts(page).sessions.live())
                    }),
                    created: Label::new(|page: &View| counts(page).sessions.created),
                    renewed: Label::new(|page: &View| counts(page).sessions.renewed),
                    languages: Label::new(|page: &View| counts(page).sessions.languages),
                    logouts: Label::new(|page: &View| counts(page).sessions.logouts),
                    otherwise: Label::new(|page: &View| counts(page).sessions.otherwise),
                    you: Label::new(|page: &View| match &page.data().user {
                        Some(user) => Text::new("signed-in").with("user", user.as_str()),
                        None => Text::new("signed-out"),
                    }),
                    // A sign-in keeps the user in the session and gives it a new id: a session created, or renewed when
                    // it was kept already.
                    sign_in: Link::new(|_page: &mut View, cx| {
                        if let Ok(mut visit) = cx.session::<Visit>() {
                            visit.user = Some(USER.to_owned());
                        }
                        cx.renew_session();
                    })
                    .visible_when(|page: &View| page.data().user.is_none()),
                    // A sign-out ends the session.
                    sign_out: Link::new(|_page: &mut View, cx| cx.end_session())
                        .visible_when(|page: &View| page.data().user.is_some()),
                })
                .with_markup_id(),
                pages: Container::new(page::Pages {
                    made: Label::new(|page: &View| counts(page).pages.made),
                    shown_again: Label::new(|page: &View| counts(page).pages.shown_again),
                    events: Label::new(|page: &View| counts(page).pages.events),
                    changed: Label::new(|page: &View| counts(page).pages.changed),
                    refused_events: Label::new(|page: &View| counts(page).pages.refused),
                    saved: Label::new(|page: &View| counts(page).pages.saved),
                    expired: Label::new(|page: &View| counts(page).pages.expired),
                })
                .with_markup_id(),
                requests: Container::new(page::Requests {
                    answered: Label::text("answered", |page: &View| {
                        Args::new().with("count", counts(page).answered)
                    }),
                    rows: ListView::new(
                        |page: &View| (0..page.data().requests.len()).collect::<Vec<_>>(),
                        |index: usize| page::requests::Rows {
                            method: Label::new(move |page: &View| row(page, index, |summary| summary.method.clone())),
                            what: Label::new(move |page: &View| row(page, index, |summary| what(&summary.resolved))),
                            status: Label::new(move |page: &View| {
                                row(page, index, |summary| summary.status.to_string())
                            }),
                            // A row renders while its summary is there: the outcome of none is never shown.
                            outcome: Label::new(move |page: &View| {
                                let summary = page.data().requests.get(index);
                                Text::new(
                                    summary.map_or("outcome-kept", |summary| journal::outcome_key(summary.outcome)),
                                )
                            }),
                            time: Label::text("micros", move |page: &View| {
                                let duration = page.data().requests.get(index).map(|summary| summary.duration);
                                let micros = duration
                                    .map_or(0, |duration| u64::try_from(duration.as_micros()).unwrap_or(u64::MAX));
                                Args::new().with("micros", micros)
                            }),
                            components: Label::new(move |page: &View| {
                                row(page, index, |summary| summary.components.to_string())
                            }),
                        },
                    ),
                })
                .with_markup_id(),
            })
            .with_markup_id(),
        })
    }
}

/// What the journal counted, as the page renders.
fn counts(page: &View) -> Counts {
    page.data().journal.counts()
}

/// What `show` gives of the summary at `index`, or nothing when there is none.
fn row(page: &View, index: usize, show: impl Fn(&Summary) -> String) -> String {
    page.data().requests.get(index).map(show).unwrap_or_default()
}

/// What the page says was heard, in the request's language.
fn told(heard: &Heard) -> String {
    let version = |version: u32| Args::new().with("version", version);
    match heard {
        Heard::Begun => text("heard-begun", &Args::new()),
        Heard::Resolved(resolved) => text("heard-resolved", &Args::new().with("what", what(resolved))),
        Heard::Making { page } => text("heard-making", &Args::new().with("page", *page)),
        Heard::Made { version: made } => text("heard-made", &version(*made)),
        Heard::Reopening { version: shown } => text("heard-reopening", &version(*shown)),
        Heard::Loaded { version: loaded } => text("heard-loaded", &version(*loaded)),
        Heard::Handling { component, event } => text(
            "heard-handling",
            &Args::new()
                .with("component", component.as_str())
                .with("event", event.as_str()),
        ),
        Heard::Refused { component } => text("heard-refused", &Args::new().with("component", component.as_str())),
        Heard::Handled { changed } => text("heard-handled", &Args::new().with("changed", yes_no(*changed))),
        Heard::Saved { version: saved } => text("heard-saved", &version(*saved)),
        Heard::RenderStarted(rendered) => text(rendering(*rendered, true), &Args::new()),
        Heard::RenderFinished(rendered) => text(rendering(*rendered, false), &Args::new()),
        Heard::Expired => text("heard-expired", &Args::new()),
        Heard::Completing => text("heard-completing", &Args::new()),
        Heard::Failed { status } => text("heard-failed", &Args::new().with("status", *status)),
    }
}

/// `yes` or `no`, which the texts choose a wording by.
fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// The key of the text of a render of a whole page or of an Ajax answer, `started` or finished.
fn rendering(rendered: Rendered, started: bool) -> &'static str {
    match (rendered, started) {
        (Rendered::Page, true) => "heard-render-started-page",
        (Rendered::Page, false) => "heard-render-finished-page",
        (_, true) => "heard-render-started-ajax",
        (_, false) => "heard-render-finished-ajax",
    }
}

/// What a request was for, in the request's language.
fn what(resolved: &Resolved) -> String {
    match resolved {
        Resolved::Page { page, route } => text(
            "for-page",
            &Args::new().with("page", short(page)).with("route", route.to_string()),
        ),
        Resolved::Event {
            page, component, event, ..
        } => text(
            "for-event",
            &Args::new()
                .with("page", short(page))
                .with("component", component.to_string())
                .with("event", event.as_str()),
        ),
        Resolved::ComponentResource {
            page,
            component,
            resource,
            ..
        } => text(
            "for-component-resource",
            &Args::new()
                .with("page", short(page))
                .with("component", component.to_string())
                .with("resource", resource.as_str()),
        ),
        Resolved::Resource { resource, route } => text(
            "for-resource",
            &Args::new()
                .with("resource", short(resource))
                .with("route", route.to_string()),
        ),
        Resolved::Download => text("for-download", &Args::new()),
        Resolved::Asset => text("for-asset", &Args::new()),
        Resolved::Push => text("for-push", &Args::new()),
        Resolved::Socket | Resolved::SocketCookies => text("for-socket", &Args::new()),
        Resolved::CspReport => text("for-csp-report", &Args::new()),
        Resolved::NotFound => text("for-not-found", &Args::new()),
        _ => text("for-other", &Args::new()),
    }
}

/// The application's text `key` with `args`, in the language of the request being answered: what was heard and what a
/// request was for, texts that hold another text (`heard-resolved` holds `for-page`), which a `Text`'s arguments
/// cannot yet (#364). The key itself when there is no such text, which the tests' check of the texts rules out.
fn text(key: &str, args: &Args) -> String {
    current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// The page's `<body>`, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<View>> Component<View> for Body<C> {
    fn render(&self, markup: &Markup, page: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, page)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _page: &View, id: &str) -> Option<Child<'a, View>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _page: &View,
        visit: &mut dyn FnMut(&str, Child<'_, View>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _page: &View, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

#[template("logged_out.html")]
struct LoggedOutView;

/// The page a session that ended on its own goes to (#793), at `/logged-out`, with a link that signs in again. It
/// switches the session guard off, as it shows no session's pages.
pub struct LoggedOutPage;

impl Page for LoggedOutPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(LoggedOutView {
            page: Unguarded(logged_out_view::Page {
                sign_in: Link::new(|_state: &mut (), cx| {
                    if let Ok(mut visit) = cx.session::<Visit>() {
                        visit.user = Some(USER.to_owned());
                    }
                    cx.renew_session();
                    if let Err(error) = cx.redirect::<LifecyclePage>(()) {
                        cx.fail(error);
                    }
                }),
            }),
        })
    }
}

/// The `<body>` of the page a session that ended goes to: it switches the session guard off, and asks for the style
/// sheet.
struct Unguarded<C>(C);

impl<C> WithChildren for Unguarded<C> {
    type Children = C;
}

impl<C: Children<()>> Component<()> for Unguarded<C> {
    fn render(&self, markup: &Markup, state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        cx.session_guard_off();
        cx.render_element(markup, &self.0, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &(), id: &str) -> Option<Child<'a, ()>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &(),
        visit: &mut dyn FnMut(&str, Child<'_, ()>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _state: &(), head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application's texts, in English, Spanish, French and German, English being the default.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        // The bar's texts, with its choice of a language (#224).
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .add_template("logged_out", "en", include_str!("../texts/en/logged_out.ftl"))
        .add_template("logged_out", "es", include_str!("../texts/es/logged_out.ftl"))
        .add_template("logged_out", "fr", include_str!("../texts/fr/logged_out.ftl"))
        .add_template("logged_out", "de", include_str!("../texts/de/logged_out.ftl"))
        // The widgets' texts: the labels of the themes and the looks of the bar on top of the page (#222), and those
        // of the widgets, whose templates every application that links them checks.
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the lifecycle's texts read")
}

/// The application, running in `mode`, with a journal that prints nothing: [`Mode::Development`] for the tester,
/// which finds the components by their paths in the page.
pub fn app(mode: Mode) -> App {
    builder(mode, Journal::default()).build()
}

/// What [`app`] is built from, with `journal` as each of its listeners, for a server that sets its own stores and
/// limits before it builds it, or that prints the journal's log, as `main.rs` does.
pub fn builder(mode: Mode, journal: Journal) -> AppBuilder {
    App::builder()
        .mount::<LifecyclePage>("/")
        .mount::<LoggedOutPage>("/logged-out")
        .session::<Visit>()
        // Every page warns two minutes before its session ends, and goes to `/logged-out` once it ended (#793).
        .session_guard(SessionEndGuard::new("/logged-out"))
        .asset(&STYLE)
        // The journal is each of the application's listeners, which run in the order they were added, and is in every
        // request's extensions, where the page finds it.
        .application_listener(journal.clone())
        .request_listener(journal.clone())
        .page_listener(journal.clone())
        .component_listener(journal.clone())
        .session_listener(journal.clone())
        .extension(journal)
        // The bar on top of the page (#222).
        .site_bar()
        .mode(mode)
        .texts(texts())
}

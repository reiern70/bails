//! The guestbook: the messages visitors left, newest first, a page of them at a time, in English, Spanish, French and
//! German.
//!
//! The entries live in a [`Guestbook`], kept in memory, which stands for a database: the application does not own it,
//! a layer in front of the application puts it into every request's extensions, as it would a database pool. The page
//! is a [`DataPage`]: its state keeps only which page of the entries it shows, and it loads those entries for each
//! request and never stores them. So the stored state stays small, and the page shows what the guestbook holds now.
//!
//! Removing an entry and going from page to page go by Ajax: the handlers add the `book`, the part of the page that
//! shows the entries, and the answer brings it alone, rendered from the entries loaded again after the handler. The
//! rest of the page stays as it is. Without JavaScript the same links load the page's new version whole.
//!
//! Its texts are in Fluent bundles, in `texts/`: the application's in `en.ftl`, `es.ftl`, `fr.ftl` and `de.ftl`, and
//! those of the template `guestbook.html` in `en/guestbook.ftl` and the other languages' folders. The template writes
//! most of them with `<bails:message>`; those with a number are [`Label`]s of a text with arguments read from the
//! page, `Label::text("count", …)`, in the language of each render. Each request gets the language the
//! user chose with the page's links, which the session keeps, or else the one its `Accept-Language` asks for, English
//! when it asks for none of them.
//!
//! Visitors sign the guestbook with a form: their name and their message, both required and not too long. A submit the
//! form refuses shows what is wrong next to what they typed; one it takes adds the entry, thanks them, and is answered
//! by Ajax with the parts of the page that changed. The session keeps the name they signed with, for their next visits.
//!
//! The entries can also be downloaded as JSON, from [`EntriesJson`], a resource mounted at a URL of its own.
//!
//! `main.rs` serves the application on Axum, and `tests/guestbook.rs` drives it with the tester.

mod store;

use antilia_widgets::WidgetTextsExt;
use bails::form::{FormTextsExt, Length};
use bails::{
    Answer, App, AppBuilder, Args, Button, Component, ComponentExt, Container, DataPage, Error, ErrorKind,
    EventContext, FeedbackPanel, Form, Handle, InState, Label, Language, Link, ListView, Loaded, Mode, PageContext,
    Resource, ResourceContext, Result, Text, TextArea, TextField, Texts, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

pub use store::{Entry, Guestbook, Listing};

const FEEDBACK: Handle = Handle::new();
const FORM: Handle = Handle::new();
const BOOK: Handle = Handle::new();

/// How many entries a page of the guestbook shows.
pub const PER_PAGE: usize = 5;

#[template("guestbook.html")]
struct GuestbookView;

/// The longest name the form takes, in characters.
pub const NAME_LENGTH: usize = 40;

/// The longest message the form takes, in characters.
pub const MESSAGE_LENGTH: usize = 280;

/// The entries the guestbook starts with, oldest first: who wrote each, and what.
pub const FIRST_ENTRIES: [(&str, &str); 7] = [
    ("Ana", "The first one here!"),
    ("Bruno", "Saludos desde Panamá."),
    ("Chen", "Nice and fast."),
    ("Dora", "¡Me encanta!"),
    ("Emil", "Hello from Berlin."),
    ("Fátima", "Muy útil, gracias."),
    ("Gus", "See you next time."),
];

/// What the page keeps between requests: which page of the entries it shows, `0` for the newest, and what the visitor
/// is writing. Not the entries.
#[derive(Default, Serialize, Deserialize)]
pub struct Browsing {
    /// The page of the entries shown, from `0`, the newest.
    pub page: usize,
    /// The entry the visitor is writing, which the form's fields write into.
    pub draft: Draft,
}

/// The entry the visitor is writing.
#[derive(Default, Serialize, Deserialize)]
pub struct Draft {
    /// Who writes it.
    pub name: String,
    /// What they write.
    pub message: String,
}

/// What the session keeps of the visitor: the name they signed with last, which fills the form's name on their next
/// visits.
#[derive(Default, Serialize, Deserialize)]
pub struct Visitor {
    /// The name the visitor signed with last.
    pub name: Option<String>,
}

/// What the page's tree reads: its state, with the entries loaded for it in this request.
pub type View = Loaded<Browsing, Listing>;

/// The guestbook's page, at `/`.
pub struct GuestbookPage;

impl DataPage for GuestbookPage {
    type Params = ();
    type State = Browsing;
    type Data = Listing;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Browsing> {
        let name = cx.session::<Visitor>()?.name.clone().unwrap_or_default();
        Ok(Browsing {
            page: 0,
            draft: Draft {
                name,
                message: String::new(),
            },
        })
    }

    async fn load(browsing: &Browsing, cx: &PageContext<'_>) -> Result<Listing> {
        let guestbook = cx.extension::<Guestbook>().ok_or_else(no_guestbook)?;
        Ok(guestbook.page(browsing.page, PER_PAGE))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        use guestbook_view::book;

        Box::new(GuestbookView {
            site_bar: SiteBar::new(),
            // The language the user chooses is kept in the session, for the next requests too: it wins over the
            // browser's `Accept-Language`.
            languages: Container::new(guestbook_view::Languages {
                en: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("en"))),
                es: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("es"))),
                fr: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("fr"))),
                de: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("de"))),
            }),
            feedback: FeedbackPanel::new().handle(FEEDBACK),
            // The fields write into the draft; once both passed their checks, the button adds the entry. A submit
            // the form refuses loads the page whole, with the messages and what the visitor typed; one it takes is
            // answered, by Ajax, with the form, its feedback and the book.
            form: Form::new(guestbook_view::Form {
                name: TextField::new(InState(lens!(Browsing => draft.name)))
                    .required()
                    .validator(Length::max(NAME_LENGTH)),
                message: TextArea::new(InState(lens!(Browsing => draft.message)))
                    .required()
                    .validator(Length::max(MESSAGE_LENGTH)),
                sign: Button::new(sign),
            })
            .on("submit", |_page: &mut View, cx| {
                cx.add(&FEEDBACK);
                cx.add(&FORM);
                cx.add(&BOOK);
            })
            .handle(FORM),
            book: Container::new(guestbook_view::Book {
                count: Label::text("count", |page: &View| Args::new().with("count", page.data().total))
                    .visible_when(|page: &View| page.data().total > 0),
                empty: Container::empty().visible_when(|page: &View| page.data().total == 0),
                entries: ListView::new(
                    |page: &View| page.data().entries.iter().map(|entry| entry.id).collect::<Vec<_>>(),
                    |id: u64| book::Entries {
                        name: Label::new(move |page: &View| shown(page, id, |entry| entry.name.clone())),
                        message: Label::new(move |page: &View| shown(page, id, |entry| entry.message.clone())),
                        remove: Link::new(move |_page: &mut View, cx| {
                            // The handler changes the guestbook, not the page's state: the book shows the change when
                            // the entries are loaded again, before it renders.
                            if let Some(guestbook) = cx.extension::<Guestbook>() {
                                guestbook.remove(id);
                            }
                            cx.add(&BOOK);
                        }),
                    },
                ),
                pager: Container::new(book::Pager {
                    newer: Link::new(|page: &mut View, cx| {
                        page.page = page.data().page.saturating_sub(1);
                        cx.add(&BOOK);
                    })
                    .enabled_when(|page: &View| page.data().page > 0),
                    position: Label::text("position", |page: &View| {
                        Args::new()
                            .with("page", page.data().page + 1)
                            .with("pages", page.data().pages)
                    }),
                    older: Link::new(|page: &mut View, cx| {
                        page.page = page.data().page + 1;
                        cx.add(&BOOK);
                    })
                    .enabled_when(|page: &View| page.data().page + 1 < page.data().pages),
                })
                .visible_when(|page: &View| page.data().pages > 1),
            })
            .handle(BOOK),
        })
    }
}

/// Adds the draft to the guestbook, once the form took it: the newest entry, on the first page. The name stays for the
/// next entry, and the session keeps it for the visitor's next visits.
fn sign(page: &mut View, cx: &mut EventContext<'_>) {
    let Some(guestbook) = cx.extension::<Guestbook>() else {
        return;
    };
    let name = page.draft.name.clone();
    guestbook.add(name.clone(), std::mem::take(&mut page.draft.message));
    page.page = 0;
    if let Ok(mut visitor) = cx.session::<Visitor>() {
        visitor.name = Some(name.clone());
    }
    cx.success(Text::new("thanks").with("name", name));
}

/// The guestbook's entries as JSON, newest first, to download: the resource at `/entries.json`. It answers at a URL of
/// its own, from the same guestbook the page reads, and makes no session.
pub struct EntriesJson;

impl Resource for EntriesJson {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let guestbook = cx.extension::<Guestbook>().ok_or_else(no_guestbook)?;
        Ok(Answer::json(&guestbook.entries())?.download("guestbook.json"))
    }
}

/// What `what` reads of the entry `id` on the page shown; empty when it is not there.
fn shown(page: &View, id: u64, what: impl Fn(&Entry) -> String) -> String {
    page.data()
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .map(what)
        .unwrap_or_default()
}

fn no_guestbook() -> Error {
    Error::new(
        ErrorKind::Internal,
        "there is no guestbook in the request's extensions: a layer in front of the application puts it there",
    )
}

/// The application's texts, in English, Spanish, French and German, English being the default.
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
        .add_template("guestbook", "en", include_str!("../texts/en/guestbook.ftl"))
        .add_template("guestbook", "es", include_str!("../texts/es/guestbook.ftl"))
        .add_template("guestbook", "fr", include_str!("../texts/fr/guestbook.ftl"))
        .add_template("guestbook", "de", include_str!("../texts/de/guestbook.ftl"))
        // The widgets' texts: the labels of the themes and the looks of the bar on top of the page (#222), and those
        // of the widgets, whose templates every application that links them checks.
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the guestbook's texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. Each request it answers needs a [`Guestbook`] in its extensions.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<GuestbookPage>("/")
        .mount_resource::<EntriesJson>("/entries.json")
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .session::<Visitor>()
        .texts(texts())
        .mode(mode)
}

//! The guestbook: the messages visitors left, newest first, a page of them at a time, in English and Spanish.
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
//! Its texts are in Fluent bundles, in `texts/`: the application's in `en.ftl` and `es.ftl`, and those of the
//! template `guestbook.html` in `en/guestbook.ftl` and `es/guestbook.ftl`. The template writes most of them with
//! `<bails:message>`; those with a number are written by [`Text`]. Each request gets the language the user chose with
//! the page's links, which the session keeps, or else the one its `Accept-Language` asks for, English when it asks for
//! neither.
//!
//! The entries can also be downloaded as JSON, from [`EntriesJson`], a resource mounted at a URL of its own.
//!
//! `main.rs` serves the application on Axum, and `tests/guestbook.rs` drives it with the tester.

mod store;
mod text;

use bails::{
    Answer, App, Args, Component, ComponentExt, Container, DataPage, Error, ErrorKind, Label, Language, Link, ListView,
    Loaded, Mode, PageContext, Resource, ResourceContext, Result, Texts, template,
};
use serde::{Deserialize, Serialize};

pub use store::{Entry, Guestbook, Listing};
pub use text::Text;

/// How many entries a page of the guestbook shows.
pub const PER_PAGE: usize = 5;

#[template("guestbook.html")]
struct GuestbookView;

/// What the page keeps between requests: which page of the entries it shows, `0` for the newest. Not the entries.
#[derive(Default, Serialize, Deserialize)]
pub struct Browsing {
    /// The page of the entries shown, from `0`, the newest.
    pub page: usize,
}

/// What the page's tree reads: its state, with the entries loaded for it in this request.
pub type View = Loaded<Browsing, Listing>;

/// The guestbook's page, at `/`.
pub struct GuestbookPage;

impl DataPage for GuestbookPage {
    type Params = ();
    type State = Browsing;
    type Data = Listing;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Browsing> {
        Ok(Browsing::default())
    }

    async fn load(browsing: &Browsing, cx: &PageContext<'_>) -> Result<Listing> {
        let guestbook = cx.extension::<Guestbook>().ok_or_else(no_guestbook)?;
        Ok(guestbook.page(browsing.page, PER_PAGE))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        use guestbook_view::book;

        Box::new(GuestbookView {
            // The language the user chooses is kept in the session, for the next requests too: it wins over the
            // browser's `Accept-Language`.
            languages: Container::new(guestbook_view::Languages {
                en: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("en"))),
                es: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("es"))),
            }),
            book: Container::new(guestbook_view::Book {
                count: Text::new("count", |page: &View| Args::new().with("count", page.data().total))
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
                            cx.add("book");
                        }),
                    },
                ),
                pager: Container::new(book::Pager {
                    newer: Link::new(|page: &mut View, cx| {
                        page.page = page.data().page.saturating_sub(1);
                        cx.add("book");
                    })
                    .enabled_when(|page: &View| page.data().page > 0),
                    position: Text::new("position", |page: &View| {
                        Args::new()
                            .with("page", page.data().page + 1)
                            .with("pages", page.data().pages)
                    }),
                    older: Link::new(|page: &mut View, cx| {
                        page.page = page.data().page + 1;
                        cx.add("book");
                    })
                    .enabled_when(|page: &View| page.data().page + 1 < page.data().pages),
                })
                .visible_when(|page: &View| page.data().pages > 1),
            }),
        })
    }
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

/// The application's texts, in English and Spanish, English being the default.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add_template("guestbook", "en", include_str!("../texts/en/guestbook.ftl"))
        .add_template("guestbook", "es", include_str!("../texts/es/guestbook.ftl"))
        .default_language("en")
        .build()
        .expect("the guestbook's texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. Each request it answers needs a [`Guestbook`] in its extensions.
pub fn app(mode: Mode) -> App {
    App::builder()
        .mount::<GuestbookPage>("/")
        .mount_resource::<EntriesJson>("/entries.json")
        .texts(texts())
        .mode(mode)
        .build()
}

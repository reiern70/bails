//! `GuestbookPage`, from the skeleton of `library/guests/GuestbookPage.java`.

use bails::form::Length;
use bails::format::{Date, DateStyle};
use bails::{
    Args, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, Handle, InState, Label, ListView,
    Loaded, PageContext, Result, TextArea, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use super::store::{Entry, Guestbook};
use crate::base::FEEDBACK;
use crate::service;

#[template("guestbook.html")]
pub struct GuestbookView;

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct GuestbookState {
    pub name: String,
    pub message: String,
}

type Shown = Loaded<GuestbookState, Vec<(u64, Entry)>>;

const BOOK: Handle = Handle::new();
const FORM: Handle = Handle::new();

/// What visitors wrote, and a form to write too, at `/guestbook`.
pub struct GuestbookPage;

impl DataPage for GuestbookPage {
    type Params = ();
    type State = GuestbookState;
    type Data = Vec<(u64, Entry)>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<GuestbookState> {
        Ok(GuestbookState::default())
    }

    async fn load(_state: &GuestbookState, cx: &PageContext<'_>) -> Result<Vec<(u64, Entry)>> {
        Ok(service::<Guestbook>(cx.extension())?.entries())
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(GuestbookView {
            layout: super::super::base::base_page(),
            book: Container::new(guestbook_view::Book {
                empty: Label::text("empty", |_: &Shown| Args::new())
                    .visible_when(|page: &Shown| page.data().is_empty()),
                entries: ListView::new(
                    |page: &Shown| page.data().iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                    |key: u64| guestbook_view::book::Entries {
                        message: Label::new(move |page: &Shown| entry(page, key).message.clone()),
                        name: Label::new(move |page: &Shown| entry(page, key).name.clone()),
                        day: Label::new(move |page: &Shown| Date::from(entry(page, key).day).style(DateStyle::Short)),
                    },
                ),
            })
            .handle(BOOK),
            form: Form::new(guestbook_view::Form {
                name: TextField::new(InState(lens!(GuestbookState => name)))
                    .required()
                    .validator(Length::max(40)),
                message: TextArea::new(InState(lens!(GuestbookState => message)))
                    .required()
                    .validator(Length::max(500)),
                sign: Button::new(|page: &mut Shown, cx: &mut EventContext<'_>| {
                    if let Err(error) = sign(page, cx) {
                        cx.fail(error);
                    }
                })
                .on_error(|_: &mut Shown, cx: &mut EventContext<'_>| cx.add(&FEEDBACK)),
            })
            .handle(FORM),
        })
    }
}

/// The entry of a row, whose key is one of those the list read from the same data.
fn entry(page: &Shown, key: u64) -> &Entry {
    let mut entries = page.data().iter();
    let (_, entry) = entries.find(|(other, _)| *other == key).expect("a row is of an entry");
    entry
}

fn sign(page: &mut Shown, cx: &mut EventContext<'_>) -> Result<()> {
    let GuestbookState { name, message } = std::mem::take(&mut **page);
    let thanks = cx.text_with("thanks", &Args::new().with("name", name.clone()))?;
    service::<Guestbook>(cx.extension())?.add(Entry {
        name,
        message,
        day: chrono::Local::now().date_naive(),
    });
    cx.success(thanks);
    cx.add(&FEEDBACK);
    cx.add(&FORM);
    cx.add(&BOOK);
    Ok(())
}

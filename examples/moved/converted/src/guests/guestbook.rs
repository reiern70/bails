//! `GuestbookPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/guests/GuestbookPage.java`: each `todo!()` names the Java it stands for.

use bails::{
    Button, Component, ComponentExt, Container, DataPage, EventContext, Form, Handle, InState,
    Label, ListView, Loaded, PageContext, Result, TextArea, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("guestbook.html")]
pub struct GuestbookView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const BOOK: Handle = Handle::new();
pub const FORM: Handle = Handle::new();

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct GuestbookState {
    pub name: String,
    pub message: String,
}

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct GuestbookData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<GuestbookState, GuestbookData>;

/// The page `GuestbookPage`, mounted at `/guestbook`:
/// `.mount::<GuestbookPage>("/guestbook")`.
pub struct GuestbookPage;

impl DataPage for GuestbookPage {
    type Params = ();
    type State = GuestbookState;
    type Data = GuestbookData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<GuestbookState> {
        todo!("GuestbookPage.java:25: what the constructor of `GuestbookPage` does before the page is shown")
    }

    async fn load(_state: &GuestbookState, _cx: &PageContext<'_>) -> Result<GuestbookData> {
        todo!("what `GuestbookPage` shows: GuestbookPage.java:29: the ListView `entries`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(GuestbookView {
            layout: super::super::base::base_page(),
            book: Container::new(guestbook_view::Book {
                empty: Label::new(|_: &Shown| -> String {
                    todo!("GuestbookPage.java:37: the text of the Label `empty`, made in GuestbookPage")
                })
                .visible_when(|_: &Shown| -> bool {
                    todo!("GuestbookPage.java:39: isVisible of the Label `empty`")
                }),
                entries: ListView::new(
                    |_: &Shown| -> Vec<u64> {
                        todo!("GuestbookPage.java:29: the key of each row of the ListView `entries`, as the id of its item, made in GuestbookPage")
                    },
                    |_key: u64| guestbook_view::book::Entries {
                        message: Label::new(|_: &Shown| -> String {
                            todo!("GuestbookPage.java:34: the text of the Label `message`, made in populateItem")
                        }),
                        name: Label::new(|_: &Shown| -> String {
                            todo!("GuestbookPage.java:32: the text of the Label `name`, made in populateItem")
                        }),
                        day: Label::new(|_: &Shown| -> String {
                            todo!("GuestbookPage.java:33: the text of the Label `day`, made in populateItem")
                        }),
                    },
                ),
            })
            .handle(BOOK),
            form: Form::new(guestbook_view::Form {
                // TODO GuestbookPage.java:46: `add(StringValidator.maximumLength(40))`
                name: TextField::new(InState(lens!(GuestbookState => name)))
                    .required(),
                // TODO GuestbookPage.java:47: `add(StringValidator.maximumLength(500))`
                message: TextArea::new(InState(lens!(GuestbookState => message)))
                    .required(),
                sign: Button::new(|_: &mut Shown, _: &mut EventContext<'_>| {
                    todo!("GuestbookPage.java:50: onSubmit of the AjaxButton `sign`")
                })
                .on_error(|_: &mut Shown, _: &mut EventContext<'_>| {
                    todo!("GuestbookPage.java:60: onError of the AjaxButton `sign`")
                }),
            })
            .handle(FORM),
        })
    }
}

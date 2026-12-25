//! `PetsPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/pets/PetsPage.java`: each `todo!()` names the Java it stands for.

use bails::{
    CheckBox, Component, ComponentExt, Container, DataPage, EventContext, Handle, InState, Label,
    Link, ListView, Loaded, PageContext, PageLink, Result, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("pets.html")]
pub struct PetsView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const LIST: Handle = Handle::new();

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PetsState {
    pub layout: super::super::base::BaseState,
    pub all: bool,
}

/// What the page shows and does not keep, read for each request.
// TODO: its fields
pub struct PetsData;

/// What the components read: the state, with the data of this request.
pub type Shown = Loaded<PetsState, PetsData>;

/// The page `PetsPage`, mounted at `/`:
/// `.mount::<PetsPage>("/")`.
pub struct PetsPage;

impl DataPage for PetsPage {
    type Params = ();
    type State = PetsState;
    type Data = PetsData;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<PetsState> {
        todo!("PetsPage.java:16: what the constructor of `PetsPage` does before the page is shown")
    }

    async fn load(_state: &PetsState, _cx: &PageContext<'_>) -> Result<PetsData> {
        todo!("what `PetsPage` shows: PetsPage.java:19: the ListView `pets`")
    }

    fn build(_state: &Shown) -> Box<dyn Component<Shown>> {
        Box::new(PetsView {
            layout: super::super::base::base_page(InState(lens!(PetsState => layout))),
            name: Label::new(|_: &Shown| "Pets"),
            all: CheckBox::new(InState(lens!(PetsState => all)))
                .on_update("change", |_: &mut Shown, _: &mut EventContext<'_>| {
                    todo!("PetsPage.java:42: onUpdate of the AjaxCheckBox `all`")
                }),
            list: Container::new(pets_view::List {
                pets: ListView::new(
                    |_: &Shown| -> Vec<u64> {
                        todo!("PetsPage.java:19: the key of each row of the ListView `pets`, as the id of its item, made in PetsPage")
                    },
                    |_key: u64| pets_view::list::Pets {
                        open: PageLink::to::<super::pet::PetPage>(|_: &Shown| -> super::pet::PetParams {
                            todo!("PetsPage.java:23: the parameters of the BookmarkablePageLink `open`, made in populateItem")
                        })
                        .with_children(pets_view::list::pets::Open {
                            name: Label::new(|_: &Shown| -> String {
                                todo!("PetsPage.java:24: the text of the Label `name`, made in populateItem")
                            }),
                        }),
                        remove: Link::new(|_: &mut Shown, _: &mut EventContext<'_>| {
                            todo!("PetsPage.java:27: onClick of the AjaxLink `remove`")
                        })
                        .visible_when(|_: &Shown| -> bool {
                            todo!("PetsPage.java:33: isVisible of the AjaxLink `remove`")
                        }),
                    },
                ),
            })
            .handle(LIST),
        })
    }
}

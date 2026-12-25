//! `PetPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/pets/PetPage.java`: each `todo!()` names the Java it stands for.

use bails::{
    Button, Component, ComponentExt, Container, DropDownChoice, EventContext, FeedbackPanel, Form,
    Handle, Page, PageContext, Result, TextArea, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("pet.html")]
pub struct PetView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const HOME: Handle = Handle::new();
pub const HOLIDAYS: Handle = Handle::new();

/// The parameters of the page's URL.
#[derive(Serialize, Deserialize)]
pub struct PetParams {
    pub id: i64,
}

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PetState {
    pub layout: super::super::base::BaseState,
    pub name: String,
    pub legs: Option<i32>,
    pub weight: Option<f64>,
    pub r#type: String,
    pub kind: String,
    pub chip: String,
    pub home: super::address_panel::AddressPanelState,
    pub holidays: super::address_panel::AddressPanelState,
}

/// The page `PetPage`, mounted at `/pets/${id}`:
/// `.mount::<PetPage>("/pets/{id}")`.
pub struct PetPage;

impl Page for PetPage {
    type Params = PetParams;
    type State = PetState;

    async fn init(_params: PetParams, _cx: &PageContext<'_>) -> Result<PetState> {
        todo!("PetPage.java:13: what the constructor of `PetPage` does before the page is shown")
    }

    fn build(_state: &PetState) -> Box<dyn Component<PetState>> {
        Box::new(PetView {
            layout: super::super::base::base_page(lens!(PetState => layout)),
            messages: FeedbackPanel::new(),
            form: Form::new(pet_view::Form {
                // TODO PetPage.java:21: `add(StringValidator.maximumLength(40))`
                name: TextField::new(lens!(PetState => name)).required(),
                legs: TextField::new(lens!(PetState => legs)),
                // TODO PetPage.java:25: `setLabel(Model.of("The weight"))`
                weight: TextField::new(lens!(PetState => weight)).required(),
                r#type: TextArea::new(lens!(PetState => r#type)),
                // TODO PetPage.java:28: the DropDownChoice `kind` holds a `Kind`, and here a text: give its field of the state its type
                kind: DropDownChoice::new(lens!(PetState => kind), |_: &PetState| -> Vec<String> {
                    todo!("PetPage.java:28: the choices of the DropDownChoice `kind`")
                }),
                // TODO PetPage.java:29: the TextField `chip` does not say the type of its value, here a text: give its field of the state its type
                chip: TextField::new(lens!(PetState => chip)),
                home: super::address_panel::address_panel(lens!(PetState => home))
                    .handle(HOME),
                holidays: super::address_panel::address_panel(lens!(PetState => holidays))
                    .handle(HOLIDAYS),
                save: Button::new(|_: &mut PetState, _: &mut EventContext<'_>| {})
                    .on_error(|_: &mut PetState, _: &mut EventContext<'_>| {
                        todo!("PetPage.java:44: onError of the Button `save`")
                    }),
                cancel: Button::new(|_: &mut PetState, _: &mut EventContext<'_>| {
                    todo!("PetPage.java:35: onSubmit of the Button `cancel`")
                })
                .skip_validation(),
                again: Container::empty()
                    .visible_when(|_: &PetState| -> bool {
                        todo!("PetPage.java:31: the SubmitLink `again` needs a <button> or an <input> in Bails: change the template")
                    })
                    .enabled_when(|_: &PetState| -> bool {
                        todo!("PetPage.java:31: `setEnabled(false)`")
                    }),
            })
            .on_submit(|_: &mut PetState, _: &mut EventContext<'_>| {
                todo!("PetPage.java:51: onSubmit of the PetForm `form`")
            }),
        })
    }
}

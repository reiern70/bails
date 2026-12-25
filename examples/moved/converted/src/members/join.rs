//! `JoinPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/members/JoinPage.java`: each `todo!()` names the Java it stands for.

use bails::{
    Button, CheckBox, Component, ComponentExt, Container, DropDownChoice, EventContext, Form, Page,
    PageContext, RadioChoice, Result, TextArea, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

#[template("join.html")]
pub struct JoinView;

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct JoinState {
    pub name: String,
    pub email: String,
    pub age: Option<i32>,
    pub branch: String,
    pub card: String,
    pub newsletter: bool,
    pub about: String,
}

/// The page `JoinPage`, mounted at `/join`:
/// `.mount::<JoinPage>("/join")`.
pub struct JoinPage;

impl Page for JoinPage {
    type Params = ();
    type State = JoinState;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<JoinState> {
        todo!("JoinPage.java:26: what the constructor of `JoinPage` does before the page is shown")
    }

    fn build(_state: &JoinState) -> Box<dyn Component<JoinState>> {
        Box::new(JoinView {
            layout: super::super::base::base_page(),
            form: Form::new(join_view::Form {
                // TODO JoinPage.java:28: `add(StringValidator.maximumLength(60))`
                name: TextField::new(lens!(JoinState => name)).required(),
                // TODO JoinPage.java:29: Wicket's `EmailTextField` checks its value: add the validator `Email`
                email: TextField::new(lens!(JoinState => email)).required(),
                // TODO JoinPage.java:30: `setMinimum(6)`
                // TODO JoinPage.java:30: `setMaximum(120)`
                age: TextField::new(lens!(JoinState => age)).required(),
                // TODO JoinPage.java:36: `setRequired(true)`
                start: Container::empty()
                    .visible_when(|_: &JoinState| -> bool {
                        todo!("JoinPage.java:31: the LocalDateTextField `start` has no skeleton: write a `TextField` of a `chrono::NaiveDate`")
                    }),
                // TODO JoinPage.java:37: the DropDownChoice `branch` does not say the type of its value, here a text: give its field of the state its type
                branch: DropDownChoice::new(lens!(JoinState => branch), |_: &JoinState| -> Vec<String> {
                    todo!("JoinPage.java:37: the choices of the DropDownChoice `branch`")
                })
                .required(),
                // TODO JoinPage.java:39: the RadioChoice `card` does not say the type of its value, here a text: give its field of the state its type
                card: RadioChoice::new(lens!(JoinState => card), |_: &JoinState| -> Vec<String> {
                    todo!("JoinPage.java:39: the choices of the RadioChoice `card`")
                }),
                newsletter: CheckBox::new(lens!(JoinState => newsletter)),
                // TODO JoinPage.java:41: `add(StringValidator.maximumLength(300))`
                about: TextArea::new(lens!(JoinState => about)),
                join: Button::new(|_: &mut JoinState, _: &mut EventContext<'_>| {
                    todo!("JoinPage.java:44: onSubmit of the Button `join`")
                }),
            }),
        })
    }
}

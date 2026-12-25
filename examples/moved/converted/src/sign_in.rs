//! `SignInPage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/SignInPage.java`: each `todo!()` names the Java it stands for.

use bails::{
    Component, EventContext, Form, Page, PageContext, PasswordField, Result, TextField, lens,
    template,
};
use serde::{Deserialize, Serialize};

#[template("sign_in.html")]
pub struct SignInView;

/// What the page keeps between requests.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SignInState {
    pub username: String,
    /// Never stored with the page's state.
    #[serde(skip)]
    pub password: String,
}

/// The page `SignInPage`, mounted at `/signin`:
/// `.mount::<SignInPage>("/signin")`.
pub struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = SignInState;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<SignInState> {
        todo!("SignInPage.java:13: what the constructor of `SignInPage` does before the page is shown")
    }

    fn build(_state: &SignInState) -> Box<dyn Component<SignInState>> {
        Box::new(SignInView {
            layout: super::base::base_page(),
            form: Form::new(sign_in_view::Form {
                username: TextField::new(lens!(SignInState => username)).required(),
                password: PasswordField::new(lens!(SignInState => password)),
            })
            .on_submit(|_: &mut SignInState, _: &mut EventContext<'_>| {
                todo!("SignInPage.java:16: onSubmit of the Form `form`")
            }),
        })
    }
}

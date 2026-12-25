//! `SignInPage`, from the skeleton of `library/SignInPage.java`.

use bails::{Component, EventContext, Form, Page, PageContext, PasswordField, Result, TextField, lens, template};
use serde::{Deserialize, Serialize};

use crate::session::{Visit, authenticate};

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

/// Where the librarian signs in, at `/signin`.
pub struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = SignInState;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<SignInState> {
        Ok(SignInState::default())
    }

    fn build(_state: &SignInState) -> Box<dyn Component<SignInState>> {
        Box::new(SignInView {
            layout: super::base::base_page(),
            form: Form::new(sign_in_view::Form {
                username: TextField::new(lens!(SignInState => username)).required(),
                password: PasswordField::new(lens!(SignInState => password)),
            })
            .on_submit(|sent: &mut SignInState, cx: &mut EventContext<'_>| {
                if let Err(error) = sign_in(sent, cx) {
                    cx.fail(error);
                }
            }),
        })
    }
}

fn sign_in(sent: &SignInState, cx: &mut EventContext<'_>) -> Result<()> {
    if !authenticate(&sent.username, &sent.password) {
        let refused = cx.text("refused")?;
        cx.error(refused);
        return Ok(());
    }
    cx.renew_session();
    let mut visit = cx.session::<Visit>()?;
    visit.user = Some(sent.username.clone());
    visit.librarian = true;
    drop(visit);
    if !cx.continue_to_destination() {
        cx.redirect_home()?;
    }
    Ok(())
}

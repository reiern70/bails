//! The sign-in page, at `/sign-in`: a user of `BAILS_ADMIN_USERS` signs in with their name and password, and goes on
//! to where they were going. After too many wrong passwords for a name from an address, both wait a while. The text of the environment variable `BAILS_ADMIN_NOTICE`, if any, shows above the form.

use antilia_widgets::{FieldExt, Notifications, Position};
use bails::app::{ClientAddress, PeerAddress};
use bails::{
    Component, ComponentExt, EventContext, Form, Label, PageContext, PasswordField, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::access::Rights;

#[template("sign_in.html")]
struct View;

/// The sign-in page.
pub struct Page;

/// What the form was sent: the password is never kept past the event.
#[derive(Default, Serialize, Deserialize)]
pub struct State {
    name: String,
    password: String,
}

impl bails::Page for Page {
    type Params = ();
    type State = State;

    async fn init((): (), cx: &PageContext<'_>) -> bails::Result<State> {
        crate::layout::remember_theme(cx)?;
        Ok(State::default())
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(View {
            appearance: crate::layout::Appearance,
            choices: crate::layout::choices(),
            title: Label::new(|_: &State| crate::TITLE.to_owned()),
            notice: Label::new(|_: &State| notice().unwrap_or_default()).visible_when(|_: &State| notice().is_some()),
            sign_in: Form::new(view::SignIn {
                messages: Notifications::new().position(Position::TopCenter).feedback(),
                name: TextField::new(lens!(State => name)).required().drawn_as_field(),
                password: PasswordField::new(lens!(State => password)).drawn_as_field(),
                send: crate::layout::submit("sign-in"),
            })
            .on_submit(sign_in),
        })
    }
}

/// What the application's environment says to who signs in, if anything.
fn notice() -> Option<String> {
    std::env::var("BAILS_ADMIN_NOTICE")
        .ok()
        .filter(|notice| !notice.trim().is_empty())
}

/// Signs the user in, renews the session, and sends the browser on; or says the name or the password is wrong, or that
/// there were too many attempts, whose password is not even looked at.
fn sign_in(state: &mut State, cx: &mut EventContext<'_>) {
    let password = std::mem::take(&mut state.password);
    // A client whose address the proxies do not say for certain counts by its proxy's, never by none.
    let client = cx
        .extension::<ClientAddress>()
        .map(|client| client.0)
        .or_else(|| cx.extension::<PeerAddress>().map(|peer| peer.0.ip()));
    let Some(rights) = cx.extension::<Rights>().cloned() else {
        return refuse("sign-in-failed", cx);
    };
    let Some(attempt) = rights.limit().begin(client, &state.name) else {
        return refuse("sign-in-limited", cx);
    };
    let Some(role) = rights.sign_in(&state.name, &password).map(str::to_owned) else {
        return refuse("sign-in-failed", cx);
    };
    attempt.succeeded();
    let signed_in = cx.session::<crate::Visit>().map(|mut visit| {
        visit.user = Some(std::mem::take(&mut state.name));
        visit.role = Some(role);
    });
    if let Err(error) = signed_in {
        return cx.fail(error);
    }
    cx.renew_session();
    if !cx.continue_to_destination()
        && let Err(error) = cx.redirect::<crate::home::Page>(())
    {
        cx.fail(error);
    }
}

/// Says the text `key` above the form.
fn refuse(key: &str, cx: &mut EventContext<'_>) {
    match cx.text(key) {
        Ok(text) => cx.error(text),
        Err(error) => cx.fail(error),
    }
}

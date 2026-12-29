//! Signing in and out, ready made (#1593), as the panels and pages of `wicket-auth-roles`: [`SignInPanel`] asks for a
//! user name and a password, and [`SignOut`] is the button that ends the session. The application gives only the check
//! of the two.
//!
//! ```
//! use std::sync::LazyLock;
//! use std::time::Duration;
//!
//! use bails::sign_in::{Credentials, SignInLimit, SignInPanel, SignInState};
//! use bails::{BoxFuture, Component, EventContext, Page, PageContext, Result, lens};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//! }
//!
//! /// Puts the user into the session, and gives their id; `None` for an unknown user and for a wrong password.
//! fn check<'a>(sent: &'a Credentials, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, Result<Option<String>>> {
//!     Box::pin(async move {
//!         // The application looks the user up, and verifies the hash of the password.
//!         if sent.name != "ana" || sent.password != "open sesame" {
//!             return Ok(None);
//!         }
//!         cx.session::<Visit>()?.user = Some(sent.name.clone());
//!         Ok(Some(sent.name.clone()))
//!     })
//! }
//!
//! static LIMIT: LazyLock<SignInLimit> = LazyLock::new(|| SignInLimit::new(5, Duration::from_secs(15 * 60)));
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct State {
//!     sign_in: SignInState,
//! }
//!
//! struct SignInPage;
//!
//! impl Page for SignInPage {
//!     type Params = ();
//!     type State = State;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<State> {
//!         Ok(State::default())
//!     }
//!
//!     fn build(_state: &State) -> Box<dyn Component<State>> {
//!         // In a page's template it is a child: `<div bails:id="sign-in"></div>`.
//!         Box::new(SignInPanel::new(lens!(State => sign_in), check).limit(&LIMIT))
//!     }
//! }
//! ```
//!
//! # A second step
//!
//! When the password is right and something is still owed, as a code, a new password or terms to accept, the check keeps
//! in the session whose step it is, sends the browser to the page that asks for it, and gives [`Checked::Owes`] (#1873).
//! Nobody is signed in yet: the page of the step signs them in once it is done, as the panel does without one.
//!
//! ```
//! use bails::sign_in::{Checked, Credentials};
//! use bails::{BoxFuture, EventContext, Result};
//! # use bails::{Component, Page, PageContext};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Visit {
//!     user: Option<String>,
//!     /// Who gave the right password and still owes a code, and whether they asked to stay signed in.
//!     owes_code: Option<(String, bool)>,
//! }
//!
//! fn check<'a>(sent: &'a Credentials, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, Result<Checked>> {
//!     Box::pin(async move {
//!         if sent.name != "ana" || sent.password != "open sesame" {
//!             return Ok(Checked::Refused);
//!         }
//!         cx.session::<Visit>()?.owes_code = Some((sent.name.clone(), sent.stay));
//!         cx.redirect::<CodePage>(())?;
//!         Ok(Checked::Owes)
//!     })
//! }
//!
//! /// What the handler of `CodePage` does once the code is right.
//! fn sign_in(cx: &mut EventContext<'_>) -> Result<()> {
//!     let Some((user, stay)) = cx.session::<Visit>()?.owes_code.take() else {
//!         return Ok(());
//!     };
//!     cx.session::<Visit>()?.user = Some(user.clone());
//!     cx.renew_session_for(&user);
//!     if stay {
//!         cx.stay_signed_in(&user);
//!     }
//!     if !cx.continue_to_destination() {
//!         cx.redirect_home()?;
//!     }
//!     Ok(())
//! }
//! # struct CodePage;
//! # impl Page for CodePage {
//! #     type Params = ();
//! #     type State = ();
//! #     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> { Ok(()) }
//! #     fn build(_state: &()) -> Box<dyn Component<()>> { unimplemented!() }
//! # }
//! ```
//!
//! The page of the step limits its attempts itself, with a [`SignInLimit`] of its own: the panel's counts passwords.
//!
//! Both work without JavaScript. Their texts are the application's texts `bails-sign-in-…`, `bails-sign-out` and
//! `bails-signed-out-…`, in the page's language, or else Bails' own, in English, German, Spanish or French.

mod limit;

use std::fmt;
use std::net::IpAddr;
use std::sync::{Arc, LazyLock};

use serde::{Deserialize, Serialize};

use crate::app::{ClientAddress, PeerAddress};
use crate::component::{child_ids_of, child_of, for_each_child_of};
use crate::text::Scope;
use crate::{
    BoxFuture, Button, CheckBox, Child, Children, Component, ComponentExt, ComponentPath, Container, Error, ErrorKind,
    EventContext, FeedbackPanel, Form, Label, Language, Lens, Markup, Page, PageContext, PasswordField, RenderContext,
    Result, Template, TextField, Texts, current, template,
};

pub use limit::{SignInAttempt, SignInLimit};

/// The most characters of a user name.
const MAX_NAME: usize = 256;

/// The most characters of a password: enough for any, and few enough to hash.
const MAX_PASSWORD: usize = 1024;

const TEXTS: &[(&str, &str)] = &[
    ("en", include_str!("../texts/sign_in/en.ftl")),
    ("de", include_str!("../texts/sign_in/de.ftl")),
    ("es", include_str!("../texts/sign_in/es.ftl")),
    ("fr", include_str!("../texts/sign_in/fr.ftl")),
];

static DEFAULTS: LazyLock<Texts> = LazyLock::new(|| {
    TEXTS
        .iter()
        .fold(Texts::builder(), |builder, (language, ftl)| builder.add(language, *ftl))
        .default_language("en")
        .build()
        .expect("the sign-in's texts are valid Fluent")
});

/// The application's text `key` in the request's language, or Bails' own.
fn text(key: &str) -> String {
    let request = current::request();
    if let Some(text) = request.as_ref().and_then(|request| request.text(key).ok()) {
        return text;
    }
    let language: Language = DEFAULTS.choose(request.as_ref().map(|request| request.language()), "");
    DEFAULTS
        .find(
            &language,
            &language,
            &Scope::default(),
            &ComponentPath::root(),
            key,
            None,
        )
        .expect("Bails has its own texts in each language")
}

#[template("sign_in/sign_in.html")]
#[allow(dead_code)]
struct View;

#[template("sign_in/signed_out.html")]
struct SignedOutView;

fn part(id: &str) -> &'static Markup {
    <View<(), ()> as Template>::markup()
        .find(id)
        .expect("sign_in.html has the panel and the button")
}

/// What a [`SignInPanel`] keeps in the page's state. The password is never stored with it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInState {
    name: String,
    #[serde(skip)]
    password: String,
    stay: bool,
}

impl SignInState {
    /// The state of a panel whose user name is `name` as the page starts.
    pub fn of(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

impl fmt::Debug for SignInState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInState")
            .field("name", &self.name)
            .field("stay", &self.stay)
            .finish_non_exhaustive()
    }
}

/// What the user typed into a [`SignInPanel`]. Its `Debug` leaves the password out.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Credentials {
    /// The user name, without blanks around it.
    pub name: String,
    /// The password, as it was typed.
    pub password: String,
    /// Whether the user asked to stay signed in, for the page of a second step ([`Checked::Owes`]), which then calls
    /// [`stay_signed_in`](EventContext::stay_signed_in); the panel does it by itself otherwise. Never without
    /// [`SignInPanel::stay_signed_in`].
    pub stay: bool,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("name", &self.name)
            .field("stay", &self.stay)
            .finish_non_exhaustive()
    }
}

/// What the check of a [`SignInPanel`] found. A check without a second step gives an `Option<String>` in its place:
/// `Some` is [`SignedIn`](Self::SignedIn), `None` is [`Refused`](Self::Refused).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// The user is unknown, or the password is wrong. The session is as it was.
    Refused,
    /// The user is signed in, with the application's id of them.
    SignedIn(String),
    /// The password is right, and something is still owed (#1873), as a code: the check sent the browser to the page
    /// that asks for it, as with [`redirect`](EventContext::redirect), and nobody is signed in yet. The session gets a
    /// new id, named for nobody, and keeps the page the browser asked for. See [the module](self#a-second-step).
    Owes,
}

impl From<Option<String>> for Checked {
    fn from(user: Option<String>) -> Self {
        user.map_or(Self::Refused, Self::SignedIn)
    }
}

type CheckFn =
    dyn for<'a> Fn(&'a Credentials, &'a mut EventContext<'_>) -> BoxFuture<'a, Result<Checked>> + Send + Sync;

/// What the panel's handler needs.
#[derive(Clone)]
struct Way {
    check: Arc<CheckFn>,
    limit: Option<SignInLimit>,
    stays: bool,
}

/// A form of a user name and a password that signs the user in (#1593), as Wicket's `UsernamePasswordPanel`, written
/// into the element it is put on, `<div bails:id="sign-in"></div>`. See the [module](self) for an example.
///
/// Its check is given the [`Credentials`]. It puts the user into the session and gives the application's id of them, or
/// `None`, with the session as it was, when the user is unknown or the password is wrong: the panel says the same for
/// both. The answer to an unknown user should take as long too, so the check verifies the password against some hash
/// even then. An error of the check fails the event. A check that asks for more than a password gives a [`Checked`].
///
/// Once signed in, the session is renewed for the user
/// ([`renew_session_for`](EventContext::renew_session_for)), and the browser goes on to the page it asked for
/// ([`continue_to_destination`](EventContext::continue_to_destination)), else to the application's
/// [home page](crate::AppBuilder::home).
pub struct SignInPanel<S, L> {
    lens: Arc<L>,
    way: Way,
    children: Box<dyn Children<S>>,
}

impl<S, L> SignInPanel<S, L>
where
    S: Send + Sync + 'static,
    L: Lens<S, Target = SignInState> + 'static,
{
    /// A panel of the state `lens` points at, which signs in whom `check` lets in.
    pub fn new<A: Into<Checked> + 'static>(
        lens: L,
        check: impl for<'a> Fn(&'a Credentials, &'a mut EventContext<'_>) -> BoxFuture<'a, Result<A>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let check = Arc::new(check);
        let way = Way {
            check: Arc::new(move |sent, cx| {
                let check = Arc::clone(&check);
                Box::pin(async move { check(sent, cx).await.map(Into::into) })
            }),
            limit: None,
            stays: false,
        };
        Self::of(Arc::new(lens), way)
    }

    /// The same panel, with a check box that keeps the user signed in once the session ended
    /// ([`stay_signed_in`](EventContext::stay_signed_in)): the application needs a
    /// [`sign_in_store`](crate::AppBuilder::sign_in_store). Left unchecked, a sign-in the browser kept before is
    /// forgotten.
    pub fn stay_signed_in(self) -> Self {
        let way = Way {
            stays: true,
            ..self.way
        };
        Self::of(self.lens, way)
    }

    /// The same panel, which refuses the attempts past `limit`, without checking them.
    pub fn limit(self, limit: &SignInLimit) -> Self {
        let limit = Some(limit.clone());
        Self::of(self.lens, Way { limit, ..self.way })
    }

    fn of(lens: Arc<L>, way: Way) -> Self {
        let stays = way.stays;
        let form = Form::new(view::panel::Form {
            messages: FeedbackPanel::within_parent(),
            name: TextField::new(Part(lens.clone(), Name))
                .required()
                .max_length(MAX_NAME)
                .label(|_: &S| text("bails-sign-in-name")),
            password: PasswordField::new(Part(lens.clone(), Password))
                .max_length(MAX_PASSWORD)
                .label(|_: &S| text("bails-sign-in-password")),
            staying: Container::new(view::panel::form::Staying {
                stay: CheckBox::new(Part(lens.clone(), Stay)).label(|_: &S| text("bails-sign-in-stay")),
            })
            .visible_when(move |_: &S| stays),
            send: Button::new(|_: &mut S, _: &mut EventContext<'_>| {}).with_children(view::panel::form::Send {
                text: Label::new(|_: &S| text("bails-sign-in-send")),
            }),
        });
        let form = {
            let (lens, way) = (lens.clone(), way.clone());
            form.on_submit_async(move |state, cx| {
                let (lens, way) = (lens.clone(), way.clone());
                Box::pin(async move {
                    let Some(sent) = lens.get_mut(state) else {
                        return;
                    };
                    if let Err(error) = way.sign_in(sent, cx).await {
                        cx.fail(error);
                    }
                })
            })
        };
        Self {
            lens,
            way,
            children: Box::new(view::Panel { form }),
        }
    }
}

impl Way {
    async fn sign_in(&self, state: &mut SignInState, cx: &mut EventContext<'_>) -> Result<()> {
        let sent = Credentials {
            name: state.name.clone(),
            password: std::mem::take(&mut state.password),
            stay: self.stays && state.stay,
        };
        // A client whose address the proxies do not say for certain counts by its proxy's, never by none (#1669).
        let client: Option<IpAddr> = cx
            .extension::<ClientAddress>()
            .map(|client| client.0)
            .or_else(|| cx.extension::<PeerAddress>().map(|peer| peer.0.ip()));
        let attempt = match &self.limit {
            Some(limit) => match limit.begin(client, &sent.name) {
                Some(attempt) => Some(attempt),
                None => {
                    cx.error(text("bails-sign-in-limited"));
                    return Ok(());
                }
            },
            None => None,
        };
        let checked = match (self.check)(&sent, cx).await {
            Ok(checked) => checked,
            Err(error) => {
                if let Some(attempt) = attempt {
                    attempt.unchecked();
                }
                return Err(error);
            }
        };
        let user = match checked {
            Checked::Refused => {
                cx.error(text("bails-sign-in-refused"));
                return Ok(());
            }
            Checked::SignedIn(user) => Some(user),
            Checked::Owes => None,
        };
        if let Some(attempt) = attempt {
            attempt.succeeded();
        }
        *state = SignInState::default();
        let Some(user) = user else {
            cx.renew_session();
            cx.forget_sign_in();
            return Ok(());
        };
        cx.renew_session_for(&user);
        if sent.stay {
            cx.stay_signed_in(&user);
        } else {
            cx.forget_sign_in();
        }
        if !cx.continue_to_destination() {
            cx.redirect_home()?;
        }
        Ok(())
    }
}

/// The lens of a panel's state, then one of its fields.
struct Part<L, F>(Arc<L>, F);

/// A field of a [`SignInState`].
trait PartOf: Send + Sync {
    type Value;

    fn get<'s>(&self, state: &'s SignInState) -> &'s Self::Value;

    fn get_mut<'s>(&self, state: &'s mut SignInState) -> &'s mut Self::Value;
}

macro_rules! part_of {
    ($name:ident, $field:ident, $value:ty) => {
        struct $name;

        impl PartOf for $name {
            type Value = $value;

            fn get<'s>(&self, state: &'s SignInState) -> &'s $value {
                &state.$field
            }

            fn get_mut<'s>(&self, state: &'s mut SignInState) -> &'s mut $value {
                &mut state.$field
            }
        }
    };
}

part_of!(Name, name, String);
part_of!(Password, password, String);
part_of!(Stay, stay, bool);

impl<S, L: Lens<S, Target = SignInState>, F: PartOf> Lens<S> for Part<L, F>
where
    F::Value: 'static,
{
    type Target = F::Value;

    fn get<'s>(&self, state: &'s S) -> Option<&'s F::Value> {
        self.0.get(state).map(|state| self.1.get(state))
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut F::Value> {
        self.0.get_mut(state).map(|state| self.1.get_mut(state))
    }
}

/// Writes `children` of the part `id` of the template into the element of `markup`, a `name`'s.
fn render_part<S>(
    (id, name): (&str, &str),
    children: &dyn Children<S>,
    markup: &Markup,
    state: &S,
    cx: &mut RenderContext<'_>,
) -> Result<()> {
    if !markup.has_body() {
        return Err(Error::new(
            ErrorKind::Internal,
            format!(
                "{}: a {name} needs an element with a body, as a <div>",
                markup.location()
            ),
        ));
    }
    cx.open_tag(markup);
    cx.render_body(part(id), children, state)?;
    cx.close_tag(markup);
    Ok(())
}

impl<S: Send + Sync, L: Send + Sync> Component<S> for SignInPanel<S, L> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        render_part(("panel", "SignInPanel"), &*self.children, markup, state, cx)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(part("panel"), &*self.children, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(part("panel"), &*self.children, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(part("panel"))
    }
}

impl<S, L> fmt::Debug for SignInPanel<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInPanel").finish_non_exhaustive()
    }
}

/// A button that signs the user out (#1593): it ends the session ([`end_session`](EventContext::end_session)), and with
/// it the sign-in the browser kept. It is a form of its own, sent by `POST`, so no link, image or prefetch signs anyone
/// out. It is written into the element it is put on, `<div bails:id="sign-out"></div>`.
///
/// The browser then goes to the application's [home page](crate::AppBuilder::home), or where
/// [`then`](Self::then) sends it, as to the [`SignedOutPage`]:
///
/// ```
/// use bails::sign_in::{SignOut, SignedOutPage};
///
/// struct Account;
///
/// // The application mounts the page: `.mount::<SignedOutPage>("/signed-out")`.
/// let sign_out: SignOut<Account> = SignOut::new().then(|cx| cx.redirect::<SignedOutPage>(()));
/// ```
pub struct SignOut<S> {
    children: Box<dyn Children<S>>,
}

impl<S: Send + Sync + 'static> SignOut<S> {
    /// A button that signs out and goes to the home page.
    pub fn new() -> Self {
        Self::with(|cx| cx.redirect_home().map(drop))
    }

    /// The same button, which runs `handler` in place of going to the home page, once the session ended.
    pub fn then(self, handler: impl Fn(&mut EventContext<'_>) -> Result<()> + Send + Sync + 'static) -> Self {
        Self::with(handler)
    }

    fn with(handler: impl Fn(&mut EventContext<'_>) -> Result<()> + Send + Sync + 'static) -> Self {
        let sign_out = move |_: &mut S, cx: &mut EventContext<'_>| {
            cx.end_session();
            if let Err(error) = handler(cx) {
                cx.fail(error);
            }
        };
        let form = Form::new(view::out::Form {
            send: Button::new(sign_out).with_children(view::out::form::Send {
                text: Label::new(|_: &S| text("bails-sign-out")),
            }),
        })
        .independent();
        Self {
            children: Box::new(view::Out { form }),
        }
    }
}

impl<S: Send + Sync + 'static> Default for SignOut<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Send + Sync> Component<S> for SignOut<S> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        render_part(("out", "SignOut"), &*self.children, markup, state, cx)
    }

    fn child<'a>(&'a self, _markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(part("out"), &*self.children, id)
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(part("out"), &*self.children, visit)
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(part("out"))
    }
}

impl<S> fmt::Debug for SignOut<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignOut").finish_non_exhaustive()
    }
}

/// A plain page that says the user is signed out (#1593), as Wicket's `SignOutPage`, with a link to the application's
/// [home page](crate::AppBuilder::home), when it has one, to sign in again. The application mounts it, and its
/// [access rule](crate::access) lets everyone see it. An application with a layout writes a page of its own.
#[derive(Clone, Copy, Debug)]
pub struct SignedOutPage;

impl Page for SignedOutPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SignedOutView {
            title: Label::new(|_: &()| text("bails-signed-out-title")),
            heading: Label::new(|_: &()| text("bails-signed-out-title")),
            message: Label::new(|_: &()| text("bails-signed-out-message")),
            again: Container::new(signed_out_view::Again {
                link: HomeLink(signed_out_view::again::Link {
                    text: Label::new(|_: &()| text("bails-signed-out-again")),
                }),
            }),
        })
    }
}

/// A link to the home page, and nothing without one.
struct HomeLink<C>(C);

impl<C> crate::WithChildren for HomeLink<C> {
    type Children = C;
}

impl<S, C: Children<S>> Component<S> for HomeLink<C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(home) = cx.home_url()? else {
            return Ok(());
        };
        cx.set_attribute("href", &home);
        cx.open_tag(markup);
        cx.render_body(markup, &self.0, state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_are_written_in_every_language() {
        DEFAULTS.check().unwrap();
    }

    #[test]
    fn no_password_is_stored_or_written_to_a_log() {
        let state = SignInState {
            name: "ana".into(),
            password: "open sesame".into(),
            stay: true,
        };
        assert!(!serde_json::to_string(&state).unwrap().contains("sesame"));
        assert!(!format!("{state:?}").contains("sesame"));
        let sent = Credentials {
            name: state.name,
            password: state.password,
            stay: state.stay,
        };
        assert!(!format!("{sent:?}").contains("sesame"));
    }
}

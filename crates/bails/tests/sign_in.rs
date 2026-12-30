//! The ready sign-in panel, the sign-out button and the page after it (#1593).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::access::{Access, AccessContext, AccessRule};
use bails::app::PeerAddress;
use bails::https::Https;
use bails::session::SIGN_IN_COOKIE;
use bails::sign_in::{Checked, Credentials, SignInLimit, SignInPanel, SignInState, SignOut, SignedOutPage};
use bails::state::SESSION_COOKIE;
use bails::{
    App, AppBuilder, BoxFuture, Component, DataPage, Error, ErrorKind, EventContext, Label, Link, Loaded, Mode, Page,
    PageContext, Result, SignInStore, SignedIn, Texts, TokenHash, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const LASTS: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const REFUSED: &str = "The user name or the password is wrong.";
const LIMITED: &str = "Too many attempts. Wait a while before you try again.";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
    basket: u32,
    /// Who gave the right password and owes a code, and whether they asked to stay signed in.
    owes: Option<(String, bool)>,
}

/// How a test's sign-in page is.
#[derive(Clone, Default)]
struct Setting {
    limit: Option<SignInLimit>,
    stays: bool,
}

fn check<'a>(sent: &'a Credentials, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, Result<Option<String>>> {
    Box::pin(async move {
        tokio::task::yield_now().await;
        if sent.name == "broken" {
            return Err(Error::new(ErrorKind::Internal, "the database is away"));
        }
        if sent.name != "ana" || sent.password != " open sesame " {
            return Ok(None);
        }
        cx.session::<Visit>()?.user = Some(sent.name.clone());
        Ok(Some("7".to_owned()))
    })
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    sign_in: SignInState,
}

#[template("templates/sign_in_page.html")]
struct SignInView;

struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = State;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<State> {
        cx.session::<Visit>()?.basket = 3;
        Ok(State::default())
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        let setting = bails::current::extension::<Setting>().unwrap_or_default();
        let mut panel = SignInPanel::new(lens!(State => sign_in), check);
        if let Some(limit) = &setting.limit {
            panel = panel.limit(limit);
        }
        if setting.stays {
            panel = panel.stay_signed_in();
        }
        Box::new(SignInView { sign_in: panel })
    }
}

#[template("templates/sign_in_home.html")]
struct HomeView;

type View = Loaded<(), String>;

/// Who the session says is there, with their basket.
struct HomePage;

/// The same, for whoever is signed in alone.
struct MembersPage;

macro_rules! shows_the_user {
    ($page:ty, $sign_out:expr) => {
        impl DataPage for $page {
            type Params = ();
            type State = ();
            type Data = String;

            async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
                Ok(())
            }

            async fn load(_state: &(), cx: &PageContext<'_>) -> Result<String> {
                let visit = cx.session::<Visit>()?;
                Ok(format!(
                    "{} {}",
                    visit.user.as_deref().unwrap_or("nobody"),
                    visit.basket
                ))
            }

            fn build(_page: &View) -> Box<dyn Component<View>> {
                Box::new(HomeView {
                    user: Label::new(|page: &View| page.data().clone()),
                    sign_out: $sign_out,
                })
            }
        }
    };
}

shows_the_user!(HomePage, SignOut::new());
shows_the_user!(MembersPage, SignOut::new().then(|cx| cx.redirect::<SignedOutPage>(())));

struct Members;

impl AccessRule for Members {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        let signed_in = cx.session::<Visit>().is_ok_and(|visit| visit.user.is_some());
        match cx.route() {
            "/members" => Access::for_user(signed_in, || true),
            _ => Access::Allow,
        }
    }
}

fn app() -> AppBuilder {
    App::builder()
        .mode(Mode::Development)
        .session::<Visit>()
        .mount::<HomePage>("/home")
        .mount::<MembersPage>("/members")
        .mount::<SignInPage>("/sign-in")
        .mount::<SignedOutPage>("/signed-out")
        .home::<HomePage>()
        .sign_in_page::<SignInPage>(())
        .access_rule(Members)
}

async fn send(tester: &mut Tester, name: &str, password: &str) {
    tester
        .form("sign-in:form")
        .fill("name", name)
        .fill("password", password)
        .submit_with("send")
        .await;
}

fn said(tester: &Tester, texts: &[&str]) {
    tester.assert_feedback("sign-in:form:messages", texts);
}

#[tokio::test]
async fn signing_in_renews_the_session_keeps_its_data_and_goes_on_to_the_page_asked_for() {
    for javascript in [true, false] {
        let mut tester = Tester::new(app().build());
        tester.set_javascript(javascript);
        tester.get("/members").await;
        assert_eq!(tester.url(), "/sign-in");
        tester.assert_contains("autocomplete=\"username\"");
        tester.assert_contains("autocomplete=\"current-password\"");
        let before = tester.cookie(SESSION_COOKIE).map(str::to_owned);
        send(&mut tester, " ana ", " open sesame ").await;
        tester.assert_text("user", "ana 3");
        assert!(tester.url().starts_with("/members"), "{}", tester.url());
        assert_ne!(tester.cookie(SESSION_COOKIE).map(str::to_owned), before);
    }
}

#[tokio::test]
async fn without_a_page_asked_for_it_goes_home() {
    let mut tester = Tester::new(app().build());
    tester.start::<SignInPage>(()).await;
    send(&mut tester, "ana", " open sesame ").await;
    assert!(tester.url().starts_with("/home"), "{}", tester.url());
}

#[tokio::test]
async fn an_unknown_user_and_a_wrong_password_get_the_same_message_and_the_name_stays() {
    for name in ["ana", "nobody"] {
        let mut tester = Tester::new(app().build());
        tester.start::<SignInPage>(()).await;
        send(&mut tester, name, "guess-1").await;
        said(&tester, &[REFUSED]);
        tester.assert_contains(&format!("value=\"{name}\""));
        tester.assert_not_contains("guess-1");
        tester.assert_not_contains("type=\"checkbox\"");
    }
}

#[tokio::test]
async fn both_fields_are_required_and_the_password_has_a_longest_length() {
    let mut tester = Tester::new(app().build());
    tester.start::<SignInPage>(()).await;
    send(&mut tester, "", "").await;
    said(&tester, &["User name is required.", "Password is required."]);
    send(&mut tester, "ana", &"x".repeat(1025)).await;
    said(&tester, &["Password must be at most 1024 characters long."]);
}

#[tokio::test]
async fn past_the_limit_even_the_right_password_is_refused_from_that_address_alone() {
    let limit = SignInLimit::new(2, Duration::from_secs(600));
    let from = |address: &str| {
        let peer: SocketAddr = address.parse().unwrap();
        Tester::new(app().build())
            .with_extension(PeerAddress(peer))
            .with_extension(Setting {
                limit: Some(limit.clone()),
                stays: false,
            })
    };
    let mut guesser = from("192.168.0.9:4000");
    guesser.start::<SignInPage>(()).await;
    for _ in 0..2 {
        send(&mut guesser, "ana", "guess").await;
        said(&guesser, &[REFUSED]);
    }
    send(&mut guesser, "ana", " open sesame ").await;
    said(&guesser, &[LIMITED]);

    let mut ana = from("192.168.0.10:4000");
    ana.start::<SignInPage>(()).await;
    send(&mut ana, "ana", " open sesame ").await;
    ana.assert_text("user", "ana 3");
}

#[tokio::test]
async fn a_client_the_proxy_s_headers_leave_in_doubt_counts_by_the_proxy() {
    let proxy: SocketAddr = "192.168.0.2:4000".parse().unwrap();
    let https = Https::host("shop.example").behind_proxy([proxy.ip()]);
    let mut guesser = Tester::new(app().https(https).build())
        .with_extension(PeerAddress(proxy))
        .with_extension(Setting {
            limit: Some(SignInLimit::new(1, Duration::from_secs(600))),
            stays: false,
        });
    guesser.set_header("x-forwarded-for".parse().unwrap(), "203.0.113.9");
    guesser.set_header("forwarded".parse().unwrap(), "for=6.6.6.6");
    guesser.start::<SignInPage>(()).await;
    for name in 0..10 {
        send(&mut guesser, &format!("user{name}"), "guess").await;
        said(&guesser, &[REFUSED]);
    }
    send(&mut guesser, "ana", " open sesame ").await;
    said(&guesser, &[LIMITED]);
}

#[tokio::test]
async fn a_check_that_fails_fails_the_event_and_counts_no_attempt() {
    let limit = SignInLimit::new(1, Duration::from_secs(600));
    for _ in 0..3 {
        let mut tester = Tester::new(app().build()).with_extension(Setting {
            limit: Some(limit.clone()),
            stays: false,
        });
        tester.start::<SignInPage>(()).await;
        send(&mut tester, "broken", "x").await;
        tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
}

/// The users of the sign-ins kept.
#[derive(Clone, Default)]
struct Shelf(Arc<Mutex<Vec<(TokenHash, String)>>>);

impl Shelf {
    fn users(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|(_, user)| user.clone()).collect()
    }
}

impl SignInStore for Shelf {
    type Session = Visit;

    fn keep<'a>(&'a self, token: &'a TokenHash, user: &'a str, _ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.0.lock().unwrap().push((*token, user.to_owned()));
            Ok(())
        })
    }

    fn sign_in<'a>(
        &'a self,
        _token: &'a TokenHash,
        _next: &'a TokenHash,
        _ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<SignedIn<Visit>>>> {
        Box::pin(async { Ok(None) })
    }

    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.0.lock().unwrap().retain(|(kept, _)| kept != token);
            Ok(())
        })
    }
}

#[tokio::test]
async fn a_user_who_asks_stays_signed_in_until_they_sign_out_or_sign_in_without_asking() {
    let shelf = Shelf::default();
    let mut tester = Tester::new(app().sign_in_store(shelf.clone(), LASTS).build()).with_extension(Setting {
        limit: None,
        stays: true,
    });
    for sign_out in [true, false] {
        tester.start::<SignInPage>(()).await;
        tester
            .form("sign-in:form")
            .fill("name", "ana")
            .fill("password", " open sesame ")
            .check("staying:stay", true)
            .submit_with("send")
            .await;
        assert_eq!(shelf.users(), ["7"]);
        assert!(tester.cookie(SIGN_IN_COOKIE).is_some_and(|token| !token.is_empty()));
        if sign_out {
            tester.form("sign-out:form").submit_with("send").await;
            tester.assert_text("user", "nobody 0");
        } else {
            tester.start::<SignInPage>(()).await;
            send(&mut tester, "ana", " open sesame ").await;
            tester.assert_text("user", "ana 3");
        }
        assert!(shelf.users().is_empty());
        assert!(tester.cookie(SIGN_IN_COOKIE).is_none_or(str::is_empty));
    }
}

#[tokio::test]
async fn signing_out_is_a_post_that_ends_the_session_and_shows_the_page_after_it() {
    for javascript in [true, false] {
        let mut tester = Tester::new(app().build());
        tester.set_javascript(javascript);
        tester.get("/members").await;
        send(&mut tester, "ana", " open sesame ").await;
        tester.assert_contains("method=\"post\"");
        tester.form("sign-out:form").submit_with("send").await;
        assert!(tester.url().starts_with("/signed-out"), "{}", tester.url());
        tester.assert_text("message", "You are signed out.");
        tester.assert_contains("href=\"/home\"");
        tester.get("/members").await;
        assert_eq!(tester.url(), "/sign-in");
    }
}

#[tokio::test]
async fn the_texts_are_in_the_pages_language_and_the_applications_own_win() {
    for (language, name, send) in [
        ("en", "User name", "Sign in"),
        ("de", "Benutzername", "Go"),
        ("es", "Usuario", "Iniciar sesión"),
        ("fr", "Nom d’utilisateur", "Se connecter"),
    ] {
        let texts = Texts::builder()
            .add(
                language,
                if language == "de" {
                    "bails-sign-in-send = Go"
                } else {
                    "other = x"
                },
            )
            .default_language(language)
            .build()
            .unwrap();
        let mut tester = Tester::new(app().texts(texts).build());
        tester.start::<SignInPage>(()).await;
        tester.assert_contains(name);
        tester.assert_text("sign-in:form:send:text", send);
    }
}

/// A check with a second step (#1873), for «ana»; «bruno» signs in with the password alone.
fn check_first<'a>(sent: &'a Credentials, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, Result<Checked>> {
    Box::pin(async move {
        if sent.password != "open sesame" {
            return Ok(Checked::Refused);
        }
        if sent.name == "bruno" {
            cx.session::<Visit>()?.user = Some(sent.name.clone());
            return Ok(Checked::SignedIn(sent.name.clone()));
        }
        cx.session::<Visit>()?.owes = Some((sent.name.clone(), sent.stay));
        cx.redirect::<CodePage>(())?;
        Ok(Checked::Owes)
    })
}

struct FirstPage;

impl Page for FirstPage {
    type Params = ();
    type State = State;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<State> {
        Ok(State::default())
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(SignInView {
            sign_in: SignInPanel::new(lens!(State => sign_in), check_first).stay_signed_in(),
        })
    }
}

/// Asks for the code: its link stands for the right one.
struct CodePage;

impl Page for CodePage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        let right = |cx: &mut EventContext<'_>| -> Result<()> {
            let Some((user, stay)) = cx.session::<Visit>()?.owes.take() else {
                return Ok(());
            };
            cx.session::<Visit>()?.user = Some(user.clone());
            cx.renew_session_for(&user);
            if stay {
                cx.stay_signed_in(&user);
            }
            if !cx.continue_to_destination() {
                cx.redirect_home()?;
            }
            Ok(())
        };
        Box::new(CodeView {
            right: Link::new(move |_: &mut (), cx| {
                if let Err(error) = right(cx) {
                    cx.fail(error);
                }
            }),
        })
    }
}

#[template("templates/code_page.html")]
struct CodeView;

struct SecretPage;

impl Page for SecretPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(SecretView)
    }
}

#[template("templates/secret_page.html")]
struct SecretView;

struct SignedInAlone;

impl AccessRule for SignedInAlone {
    type Need = ();

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        let signed_in = cx.session::<Visit>().is_ok_and(|visit| visit.user.is_some());
        match cx.route() {
            "/code" | "/sign-in" => Access::Allow,
            _ => Access::for_user(signed_in, || true),
        }
    }
}

fn app_of_two_steps(shelf: &Shelf) -> App {
    App::builder()
        .mode(Mode::Development)
        .session::<Visit>()
        .mount::<SecretPage>("/secret")
        .mount::<FirstPage>("/sign-in")
        .mount::<CodePage>("/code")
        .sign_in_page::<FirstPage>(())
        .sign_in_store(shelf.clone(), LASTS)
        .access_rule(SignedInAlone)
        .build()
}

#[tokio::test]
async fn a_check_that_is_owed_something_sends_the_browser_where_it_says_and_signs_nobody_in() {
    for (javascript, stay) in [(true, true), (true, false), (false, true)] {
        let shelf = Shelf::default();
        let mut tester = Tester::new(app_of_two_steps(&shelf));
        tester.set_javascript(javascript);
        tester.get("/secret").await;
        assert_eq!(tester.url(), "/sign-in");
        let before = tester.cookie(SESSION_COOKIE).map(str::to_owned);
        let form = tester
            .form("sign-in:form")
            .fill("name", "ana")
            .fill("password", "open sesame");
        form.check("staying:stay", stay).submit_with("send").await;
        assert!(tester.url().starts_with("/code"), "{}", tester.url());
        let owing = tester.cookie(SESSION_COOKIE).map(str::to_owned);
        assert_ne!(owing, before);
        assert!(shelf.users().is_empty());

        // The password alone opens nothing.
        tester.get("/secret").await;
        assert_eq!(tester.url(), "/sign-in");

        tester.start::<CodePage>(()).await;
        tester.click("right").await;
        assert!(tester.url().starts_with("/secret"), "{}", tester.url());
        assert_ne!(tester.cookie(SESSION_COOKIE).map(str::to_owned), owing);
        assert_eq!(shelf.users().len(), usize::from(stay));
    }
}

#[tokio::test]
async fn a_check_with_a_second_step_signs_in_and_refuses_as_one_without() {
    let mut tester = Tester::new(app_of_two_steps(&Shelf::default()));
    tester.get("/secret").await;
    send(&mut tester, "ana", "guess").await;
    said(&tester, &[REFUSED]);
    send(&mut tester, "bruno", "open sesame").await;
    assert!(tester.url().starts_with("/secret"), "{}", tester.url());
}

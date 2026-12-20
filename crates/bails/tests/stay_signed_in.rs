//! Sign-ins that outlast the session (#1127): the cookie and its rotation, the store that sees hashes alone, the access
//! rule that finds the visitor signed in, and the logout that forgets it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::access::{Access, AccessContext, AccessRule};
use bails::session::{HOST_SIGN_IN_COOKIE, SIGN_IN_COOKIE};
use bails::state::SESSION_COOKIE;
use bails::{
    Answer, App, AppBuilder, BoxFuture, Component, DataPage, Error, ErrorKind, EventContext, ExpiredPages, Label, Link,
    Loaded, Mode, PageContext, Resource, ResourceContext, Result, SignInStore, SignedIn, TokenHash, template,
};
use bails_test::{StatusCode, Tester};
use http::header::CACHE_CONTROL;
use serde::{Deserialize, Serialize};

const LASTS: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

#[template("templates/stay_signed_in.html")]
struct HomeView;

type View = Loaded<(), Option<String>>;

struct HomePage;

impl DataPage for HomePage {
    type Params = ();
    type State = ();
    type Data = Option<String>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<Option<String>> {
        Ok(cx.session::<Visit>()?.user.clone())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        fn login(user: &'static str) -> impl Component<View> {
            Link::new(move |_: &mut View, cx: &mut EventContext<'_>| {
                cx.renew_session();
                cx.session::<Visit>().expect("the session").user = Some(user.into());
                cx.stay_signed_in(user);
            })
        }
        Box::new(HomeView {
            user: Label::new(|page: &View| page.data().clone().unwrap_or_else(|| "nobody".into())),
            login: login("ana"),
            swap: login("luis"),
            logout: Link::new(|_: &mut View, cx| cx.end_session()),
            refuse: Link::new(|_: &mut View, cx| {
                cx.stay_signed_in("ana");
                cx.fail(Error::new(ErrorKind::Internal, "the login broke"));
            }),
        })
    }
}

/// A page only a visitor signed in reaches, which fails.
struct Broken;

impl DataPage for Broken {
    type Params = ();
    type State = ();
    type Data = Option<String>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Err(Error::new(ErrorKind::NotFound, "there is no such thing"))
    }

    async fn load(_state: &(), _cx: &PageContext<'_>) -> Result<Option<String>> {
        Ok(None)
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        HomePage::build(page)
    }
}

/// Who the session says is there.
struct Who;

impl Resource for Who {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let user = cx.session::<Visit>()?.user.clone();
        Ok(Answer::text(user.unwrap_or_else(|| "nobody".into())))
    }
}

/// A logout by `GET`.
struct Leave;

impl Resource for Leave {
    type Params = ();

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.end_session()?;
        Ok(Answer::text("bye"))
    }
}

/// Refuses the resource `Who` to a visitor who is not signed in.
struct SignedInOnly;

impl AccessRule for SignedInOnly {
    type Need = ();

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        match cx.is_resource::<Who>() && cx.session::<Visit>().is_ok_and(|visit| visit.user.is_none()) {
            true => Access::Deny,
            false => Access::Allow,
        }
    }
}

struct Kept {
    series: usize,
    user: String,
    used: bool,
}

/// The sign-ins in memory, and how often they were asked; `late` once a used token's minute is over.
#[derive(Default)]
struct SignInsInMemory {
    kept: HashMap<TokenHash, Kept>,
    series: usize,
    asked: usize,
    late: bool,
    fails: bool,
}

#[derive(Clone, Default)]
struct Shelf(Arc<Mutex<SignInsInMemory>>);

impl Shelf {
    fn len(&self) -> usize {
        self.0.lock().unwrap().kept.len()
    }

    fn asked(&self) -> usize {
        self.0.lock().unwrap().asked
    }
}

impl SignInStore for Shelf {
    type Session = Visit;

    fn keep<'a>(&'a self, token: &'a TokenHash, user: &'a str, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            assert_eq!(ttl, LASTS);
            let mut shelf = self.0.lock().unwrap();
            shelf.series += 1;
            let kept = Kept {
                series: shelf.series,
                user: user.to_owned(),
                used: false,
            };
            shelf.kept.insert(*token, kept);
            Ok(())
        })
    }

    fn sign_in<'a>(
        &'a self,
        token: &'a TokenHash,
        next: &'a TokenHash,
        _ttl: Duration,
    ) -> BoxFuture<'a, Result<Option<SignedIn<Visit>>>> {
        Box::pin(async move {
            let mut shelf = self.0.lock().unwrap();
            shelf.asked += 1;
            if shelf.fails {
                return Err(Error::new(ErrorKind::Unavailable, "the store is away"));
            }
            let late = shelf.late;
            let Some(kept) = shelf.kept.get_mut(token).filter(|kept| !(kept.used && late)) else {
                return Ok(None);
            };
            kept.used = true;
            let (series, user) = (kept.series, kept.user.clone());
            let follows = Kept {
                series,
                user: user.clone(),
                used: false,
            };
            shelf.kept.insert(*next, follows);
            Ok(Some(SignedIn {
                session: Visit {
                    user: Some(user.clone()),
                },
                user,
            }))
        })
    }

    fn forget<'a>(&'a self, token: &'a TokenHash) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let mut shelf = self.0.lock().unwrap();
            if let Some(series) = shelf.kept.get(token).map(|kept| kept.series) {
                shelf.kept.retain(|_, kept| kept.series != series);
            }
            Ok(())
        })
    }
}

fn plain() -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/home")
        .mount::<Broken>("/broken")
        .mount_resource::<Who>("/who")
        .mount_resource::<Leave>("/leave")
        .session::<Visit>()
        .access_rule(SignedInOnly)
        .mode(Mode::Development)
}

fn app(shelf: &Shelf) -> App {
    plain().sign_in_store(shelf.clone(), LASTS).build()
}

/// A browser signed in, whose token is the second value.
async fn signed_in(shelf: &Shelf) -> (Tester, String) {
    let mut tester = Tester::new(app(shelf));
    tester.start::<HomePage>(()).await.assert_text("user", "nobody");
    tester.click("login").await.assert_text("user", "ana");
    let token = token(&tester);
    (tester, token)
}

fn token(tester: &Tester) -> String {
    tester.cookie(SIGN_IN_COOKIE).expect("a sign-in's cookie").to_owned()
}

/// The browser's session ends.
fn forget_session(tester: &mut Tester) {
    tester.set_cookie(SESSION_COOKIE, "gone");
}

#[tokio::test]
async fn a_visitor_is_signed_in_again_once_their_session_ended() {
    let shelf = Shelf::default();
    let (mut tester, first) = signed_in(&shelf).await;
    let set = tester.take_set_cookies();
    let cookie = set
        .iter()
        .find(|set| set.starts_with(SIGN_IN_COOKIE))
        .expect("the cookie is set");
    assert_eq!(
        cookie,
        &format!("{SIGN_IN_COOKIE}={first}; Path=/; Max-Age=2592000; Secure; HttpOnly; SameSite=Lax")
    );
    tester.reload().await;
    assert_eq!(shelf.asked(), 0, "a session that lives is not signed in again");

    forget_session(&mut tester);
    tester.start::<HomePage>(()).await.assert_text("user", "ana");
    assert_eq!(tester.headers()[CACHE_CONTROL], "no-store");
    assert_ne!(token(&tester), first, "the token is another at each use");

    tester.start::<HomePage>(()).await.assert_text("user", "ana");
    assert_eq!(shelf.asked(), 1, "the session is kept");
}

#[tokio::test]
async fn the_access_rule_finds_the_visitor_signed_in_and_a_resource_keeps_the_session() {
    let shelf = Shelf::default();
    let (mut tester, _) = signed_in(&shelf).await;
    forget_session(&mut tester);

    let who = tester.fetch::<Who>(()).await;
    assert_eq!(who.text(), "ana");
    assert_eq!(who.header(CACHE_CONTROL), Some("no-store"));
    assert_eq!(tester.fetch::<Who>(()).await.text(), "ana");
    assert_eq!(shelf.asked(), 1);
}

#[tokio::test]
async fn the_session_gets_a_new_id() {
    let shelf = Shelf::default();
    let (_, kept) = signed_in(&shelf).await;
    let mut tester = Tester::new(app(&shelf));
    tester.start::<HomePage>(()).await;
    let before = tester.session_id().expect("a session");

    tester.set_cookie(SIGN_IN_COOKIE, &kept);
    tester.start::<HomePage>(()).await.assert_text("user", "ana");
    assert_ne!(tester.session_id(), Some(before));
}

#[tokio::test]
async fn a_failed_request_keeps_the_next_token() {
    let shelf = Shelf::default();
    let (mut tester, first) = signed_in(&shelf).await;
    forget_session(&mut tester);

    tester.start::<Broken>(()).await.assert_status(StatusCode::NOT_FOUND);
    assert_ne!(token(&tester), first);
    shelf.0.lock().unwrap().late = true;
    tester.start::<HomePage>(()).await.assert_text("user", "ana");
}

#[tokio::test]
async fn requests_sent_at_once_are_all_signed_in_and_a_token_used_before_is_not() {
    let shelf = Shelf::default();
    let (mut tester, first) = signed_in(&shelf).await;
    forget_session(&mut tester);
    tester.start::<HomePage>(()).await.assert_text("user", "ana");

    let mut other = Tester::new(app(&shelf));
    other.set_cookie(SIGN_IN_COOKIE, &first);
    other.start::<HomePage>(()).await.assert_text("user", "ana");

    shelf.0.lock().unwrap().late = true;
    let mut thief = Tester::new(app(&shelf));
    thief.set_cookie(SIGN_IN_COOKIE, &first);
    thief.start::<HomePage>(()).await.assert_text("user", "nobody");
    assert_eq!(thief.cookie(SIGN_IN_COOKIE).filter(|value| !value.is_empty()), None);
}

#[tokio::test]
async fn a_logout_forgets_the_sign_in_and_its_cookie() {
    let shelf = Shelf::default();
    let (mut tester, first) = signed_in(&shelf).await;
    tester.click("logout").await.assert_text("user", "nobody");
    assert_eq!(shelf.len(), 0);
    assert_eq!(tester.cookie(SIGN_IN_COOKIE).filter(|value| !value.is_empty()), None);

    tester.set_cookie(SIGN_IN_COOKIE, &first);
    forget_session(&mut tester);
    tester.start::<HomePage>(()).await.assert_text("user", "nobody");
}

#[tokio::test]
async fn a_logout_by_the_request_that_signed_in_forgets_both_tokens() {
    let shelf = Shelf::default();
    let (mut tester, _) = signed_in(&shelf).await;
    forget_session(&mut tester);
    assert_eq!(tester.fetch::<Leave>(()).await.text(), "bye");
    assert_eq!(shelf.len(), 0);
    tester.start::<HomePage>(()).await.assert_text("user", "nobody");
}

#[tokio::test]
async fn a_login_takes_the_place_of_the_sign_in_before_it() {
    let shelf = Shelf::default();
    let (mut tester, _) = signed_in(&shelf).await;
    tester.click("swap").await.assert_text("user", "luis");
    assert_eq!(shelf.len(), 1);
    forget_session(&mut tester);
    tester.start::<HomePage>(()).await.assert_text("user", "luis");
}

#[tokio::test]
async fn a_failed_login_keeps_no_sign_in() {
    let shelf = Shelf::default();
    let mut tester = Tester::new(app(&shelf));
    tester.start::<HomePage>(()).await;
    tester
        .click("refuse")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!((shelf.len(), tester.cookie(SIGN_IN_COOKIE)), (0, None));
}

#[tokio::test]
async fn an_event_signs_nobody_in_and_the_page_it_loads_again_does() {
    let shelf = Shelf::default();
    let builder = plain().expired_pages(ExpiredPages::Recreate { notice: false });
    let mut tester = Tester::new(builder.sign_in_store(shelf.clone(), LASTS).build());
    tester.start::<HomePage>(()).await;
    tester.click("login").await;
    forget_session(&mut tester);
    tester.click("swap").await.assert_text("user", "ana");
    tester.start::<HomePage>(()).await.assert_text("user", "ana");
    assert_eq!(shelf.asked(), 1);
}

#[tokio::test]
async fn a_value_that_is_no_token_is_never_looked_up() {
    let shelf = Shelf::default();
    let mut tester = Tester::new(app(&shelf));
    for value in ["short", &"!".repeat(43), &"a".repeat(3000)] {
        tester.set_cookie(SIGN_IN_COOKIE, value);
        tester.start::<HomePage>(()).await.assert_text("user", "nobody");
        assert_eq!(tester.cookie(SIGN_IN_COOKIE).filter(|value| !value.is_empty()), None);
    }
    assert_eq!(shelf.asked(), 0);
}

#[tokio::test]
async fn a_store_that_fails_fails_the_request_and_leaves_the_cookie() {
    let shelf = Shelf::default();
    let (mut tester, first) = signed_in(&shelf).await;
    forget_session(&mut tester);
    shelf.0.lock().unwrap().fails = true;
    tester
        .start::<HomePage>(())
        .await
        .assert_status(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(token(&tester), first);
}

#[tokio::test]
async fn in_production_the_cookie_is_the_hosts_and_the_applications() {
    let shelf = Shelf::default();
    let builder = plain().mode(Mode::Production).base_path("/shop");
    let mut tester = Tester::new(builder.sign_in_store(shelf.clone(), LASTS).build());
    let cookie = format!("{HOST_SIGN_IN_COOKIE}.shop");
    tester.set_cookie(&cookie, "no-token");
    tester.get("/shop/home").await;
    let removal = format!("{cookie}=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax");
    assert!(tester.take_set_cookies().contains(&removal));
}

#[tokio::test]
async fn without_a_store_staying_signed_in_fails_the_event() {
    let mut tester = Tester::new(plain().build());
    tester.start::<HomePage>(()).await;
    tester
        .click("login")
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
#[should_panic(expected = "the sign-in store gives sessions of type")]
fn the_store_gives_the_applications_session_data() {
    App::builder()
        .session::<String>()
        .sign_in_store(Shelf::default(), LASTS)
        .build();
}

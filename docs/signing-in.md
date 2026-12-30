# Sessions and signing in

What a session keeps, a page to sign in with, who may see which page, and signing out. You need the
[tutorial](tutorial.md) first, and not Apache Wicket.

CI compiles the code of this page and runs its tests (`examples/guide`). Besides what the tutorial adds to a project, it
uses `argon2`, to check passwords:

```sh
cargo add argon2
```

## What a session keeps

A page's state belongs to one page. What a visitor carries from page to page is in the session: a `serde` struct of
the application's own.

```rust
use std::collections::HashMap;
use std::sync::Arc;

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use bails::access::{Access, AccessContext, AccessRule, Shown};
use bails::{
    App, BoxFuture, Button, Component, ComponentExt, DataPage, Error, ErrorKind, EventContext, FeedbackPanel, Form,
    Label, Link, Loaded, Mode, Page, PageContext, PasswordField, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

/// What the session keeps of a visitor.
#[derive(Default, Serialize, Deserialize)]
struct Visit {
    /// Who signed in, if anybody did.
    user: Option<String>,
    manager: bool,
}
```

The browser holds a signed cookie with the session's id, and none of its data. The session ends after 30 minutes without
a request, and 12 hours after it began; `AppBuilder::session_idle_timeout` and `session_absolute_timeout` change that.
It is kept in the server's memory unless the application names [another store](deploying.md#what-a-restart-keeps).

Keep it small: who the user is, not their orders. What may change meanwhile, such as the user's rights, is safer read
from the database on each request than kept here for hours.

## The users

Bails does not know your users. Here they are in memory, in place of a table; what matters is that the application
keeps a hash of each password, never the password:

```rust
#[derive(Clone)]
struct Users {
    /// The name of each user, with the hash of their password.
    hashes: Arc<HashMap<String, String>>,
    /// The hash of a password nobody has.
    nobody: String,
}

/// The hash to keep of a password, with a random salt of its own.
fn hash(password: &str) -> String {
    let hash = Argon2::default().hash_password(password.as_bytes());
    hash.expect("the password is hashed").to_string()
}

impl Users {
    /// Whether `password` is that of the user `name`.
    async fn check(&self, name: &str, password: String) -> bool {
        let known = self.hashes.get(name);
        // For an unknown name too, so that the time of the answer does not tell which names there are.
        let hash = known.unwrap_or(&self.nobody).clone();
        // Slow on purpose, so not on a thread that answers requests.
        let right = tokio::task::spawn_blocking(move || {
            PasswordHash::new(&hash)
                .is_ok_and(|hash| Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
        });
        right.await.unwrap_or(false) && known.is_some()
    }
}
```

## The page to sign in

```html
<!-- src/sign_in.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Sign in</title>
</head>
<body>
<h1>Sign in</h1>
<form bails:id="form">
<ul bails:id="messages"></ul>
<p><label>Name <input type="text" autocomplete="username" bails:id="name"></label></p>
<p><label>Password <input type="password" autocomplete="current-password" bails:id="password"></label></p>
<p><button bails:id="send">Sign in</button></p>
</form>
</body>
</html>
```

```rust
#[template("sign_in.html")]
struct SignInView;

#[derive(Default, Serialize, Deserialize)]
struct SignIn {
    name: String,
    /// Never stored with the page's state.
    #[serde(skip)]
    password: String,
}

struct SignInPage;

impl Page for SignInPage {
    type Params = ();
    type State = SignIn;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<SignIn> {
        Ok(SignIn::default())
    }

    fn build(_state: &SignIn) -> Box<dyn Component<SignIn>> {
        Box::new(SignInView {
            form: Form::new(sign_in_view::Form {
                messages: FeedbackPanel::new(),
                name: TextField::new(lens!(SignIn => name)).required().label(|_: &SignIn| "Name"),
                password: PasswordField::new(lens!(SignIn => password)).label(|_: &SignIn| "Password"),
                send: Button::new_async(send),
            }),
        })
    }
}

fn send<'a>(sent: &'a mut SignIn, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
    Box::pin(async move {
        if let Err(error) = sign_in(sent, cx).await {
            cx.fail(error);
        }
    })
}

async fn sign_in(sent: &mut SignIn, cx: &mut EventContext<'_>) -> Result<()> {
    let users = cx.extension::<Users>().cloned();
    let users = users.ok_or_else(|| Error::new(ErrorKind::Internal, "the application has no users"))?;
    if !users.check(&sent.name, std::mem::take(&mut sent.password)).await {
        cx.error("The name or the password is wrong.");
        return Ok(());
    }
    cx.renew_session();
    let mut visit = cx.session::<Visit>()?;
    visit.manager = sent.name == "ana"; // A column of the users' table, in an application of yours.
    visit.user = Some(sent.name.clone());
    drop(visit);
    if !cx.continue_to_destination() {
        cx.redirect_home()?;
    }
    Ok(())
}
```

- A `PasswordField` never writes its value into the page, and `#[serde(skip)]` keeps it out of the stored state.
- `renew_session` gives the session a new id, so an id somebody planted in the browser before is worth nothing. Call it
  at every sign-in.
- `continue_to_destination` sends the user to the page they asked for before they were sent here, and is `false` when
  there was none.

## Who may see what

An `AccessRule` answers for the whole application. This one closes every page to who has not signed in, so a page added
later is closed until you say otherwise:

```rust
#[derive(Clone, Copy, PartialEq)]
enum Need {
    Manager,
}

struct Rule;

impl Rule {
    fn signed_in(cx: &AccessContext<'_>) -> Access {
        match cx.session::<Visit>() {
            Ok(visit) => Access::for_user(visit.user.is_some(), || true),
            Err(_) => Access::Deny,
        }
    }
}

impl AccessRule for Rule {
    type Need = Need;

    fn page(&self, cx: &AccessContext<'_>) -> Access {
        if cx.is_sign_in_page() { Access::Allow } else { Self::signed_in(cx) }
    }

    fn resource(&self, cx: &AccessContext<'_>) -> Access {
        Self::signed_in(cx)
    }

    fn component(&self, need: &Need, cx: &AccessContext<'_>) -> Shown {
        match (need, cx.session::<Visit>()) {
            (Need::Manager, Ok(visit)) if visit.manager => Shown::Visible,
            _ => Shown::Hidden,
        }
    }
}
```

`Access::for_user` sends a visitor who has not signed in to the sign-in page, and refuses with `403` one who has and
lacks the right. The rule is asked on every request, each click among them, before anything of the page runs. So a right
taken away in the session is gone at the next click, on the pages already open too.

`resource` is for what the application serves besides pages, such as downloads. Without it they are open to anyone.

A component says what it needs, and the rule hides it from the others. A hidden component takes no events, so nobody
can send the click by hand:

```html
<!-- src/desk.html -->
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>The desk</title>
</head>
<body>
<p>You are <span bails:id="user">Ana</span>. <a href="#" bails:id="leave">Sign out</a></p>
<p><a href="#" bails:id="close">Close the desk for today</a></p>
</body>
</html>
```

```rust
#[template("desk.html")]
struct DeskView;

struct DeskPage;

impl DataPage for DeskPage {
    type Params = ();
    type State = ();
    type Data = String;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    /// The name of the user, from the session.
    async fn load(_state: &(), cx: &PageContext<'_>) -> Result<String> {
        Ok(cx.session::<Visit>()?.user.clone().unwrap_or_default())
    }

    fn build(_page: &Loaded<(), String>) -> Box<dyn Component<Loaded<(), String>>> {
        Box::new(DeskView {
            user: Label::new(|page: &Loaded<(), String>| page.data().clone()),
            leave: Link::new(|_: &mut Loaded<(), String>, cx| {
                cx.end_session();
                if let Err(error) = cx.redirect::<SignInPage>(()) {
                    cx.fail(error);
                }
            }),
            close: Link::new(|_: &mut Loaded<(), String>, cx| cx.success("Closed.")).needs(Need::Manager),
        })
    }
}
```

`end_session` drops the session with all it kept, and the states of its pages, so the back button shows nothing that
works.

An administrator ends the session of another with `App::end_session` and the session's key, such as the one of
`PageConnection::session_key`: that user's open pages load again at once, and the rule sends them to sign in.

Whether a record is the user's own is for the page to say, which knows the record: `DataPage::access` is given the
page's parameters, and is asked before the rule.

## The application

```rust
fn app(users: Users) -> App {
    App::builder()
        .mount::<DeskPage>("/")
        .mount::<SignInPage>("/sign-in")
        .session::<Visit>()
        .access_rule(Rule)
        .sign_in_page::<SignInPage>(())
        .extension(users)
        .mode(Mode::Development)
        .build()
}
```

## Its tests

```rust
use bails_test::Tester;

fn tester() -> Tester {
    let hashes = [("ana", hash("open sesame")), ("bruno", hash("a long walk"))];
    Tester::new(app(Users {
        hashes: Arc::new(hashes.map(|(name, hash)| (name.to_owned(), hash)).into()),
        nobody: hash("nobody has this one"),
    }))
}

async fn sign_in_as(tester: &mut Tester, name: &str, password: &str) {
    tester.form("form").fill("name", name).fill("password", password).submit_with("send").await;
}

#[tokio::test]
async fn a_visitor_signs_in_and_goes_on_to_the_page_asked_for() {
    let mut tester = tester();
    tester.get("/").await;
    tester.assert_page::<SignInPage>();

    for (name, password) in [("ana", "a long walk"), ("nobody", "nobody has this one")] {
        sign_in_as(&mut tester, name, password).await;
        tester
            .assert_page::<SignInPage>()
            .assert_feedback("form:messages", &["The name or the password is wrong."]);
    }

    sign_in_as(&mut tester, "ana", "open sesame").await;
    tester.assert_page::<DeskPage>().assert_text("user", "ana").assert_visible("close");

    tester.click("leave").await;
    tester.assert_page::<SignInPage>();
    tester.get("/").await;
    tester.assert_page::<SignInPage>();
}

#[tokio::test]
async fn only_a_manager_closes_the_desk() {
    let mut tester = tester();
    tester.get("/").await;
    sign_in_as(&mut tester, "bruno", "a long walk").await;
    tester.assert_page::<DeskPage>().assert_invisible("close");
}
```

## Before others use it

- **Limit the attempts.** Nothing above stops a program that tries passwords all day. Limit the requests to the
  sign-in page in the proxy in front of the application, or count the failures of each name and address.
- **Serve it over HTTPS**, or the password crosses the network in clear: see [Deploying](deploying.md).
- Since 0.2.0 there is a panel that does this page's work, `bails::sign_in::SignInPanel`, with a limit of the attempts,
  a «stay signed in» and its texts in four languages. For another form that costs something each time, as one that sends
  an email, `bails::sign_in::AttemptLimit` counts every attempt.
- **A second step**, as a code after the password: the panel's check gives `Checked::Owes` and redirects to the page that
  asks for it, which signs the user in. The documentation of
  [`bails::sign_in`](https://docs.rs/bails/latest/bails/sign_in/) shows both.
- The documentation of [`bails::access`](https://docs.rs/bails/latest/bails/access/) and of
  [`bails::session`](https://docs.rs/bails/latest/bails/session/) has the rest. An application behind the sign-in of
  another shows how in [One sign-in](migrating-from-wicket.md#one-sign-in).

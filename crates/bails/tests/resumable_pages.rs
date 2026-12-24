//! The pages of a session that ended on its own, set aside for the next login of its user (#578): the login that names
//! the same user finds them under the URLs they had, another user's does not, and a logout removes them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::session::Updated;
use bails::state::{BackedStore, FileBacking};
use bails::{
    App, AppBuilder, BoxFuture, Component, DataPage, EventContext, Forgotten, Label, Link, Loaded, MemorySessionStore,
    Mode, PageContext, Result, SealedStore, SealingKey, SessionId, SessionStore,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

#[bails::template("templates/resumable.html")]
struct DraftView;

/// Who is logged in.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Visit {
    user: Option<String>,
}

/// A draft the user writes, line by line.
#[derive(Default, Serialize, Deserialize)]
struct Draft {
    lines: u32,
}

type View = Loaded<Draft, Option<String>>;

struct DraftPage;

impl DataPage for DraftPage {
    type Params = ();
    type State = Draft;
    type Data = Option<String>;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Draft> {
        Ok(Draft::default())
    }

    async fn load(_state: &Draft, cx: &PageContext<'_>) -> Result<Option<String>> {
        Ok(cx.session::<Visit>()?.user.clone())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(DraftView {
            user: Label::new(|page: &View| page.data().clone().unwrap_or_else(|| "nobody".into())),
            lines: Label::new(|page: &View| page.lines),
            add: Link::new(|page: &mut View, _cx| page.lines += 1),
            ana: Link::new(|_page: &mut View, cx| log_in(cx, Some("ana"))),
            luis: Link::new(|_page: &mut View, cx| log_in(cx, Some("luis"))),
            plain: Link::new(|_page: &mut View, cx| log_in(cx, None)),
            logout: Link::new(|_page: &mut View, cx| cx.end_session()),
        })
    }
}

/// A login: of `user`, named to the store, or of Ana, naming nobody.
fn log_in(cx: &mut EventContext<'_>, user: Option<&str>) {
    match user {
        Some(user) => cx.renew_session_for(user),
        None => cx.renew_session(),
    }
    cx.session::<Visit>().expect("the session").user = Some(user.unwrap_or("ana").to_owned());
}

/// Sessions whose time runs out when the test says so (#1440): a real timeout short enough to wait for also runs out
/// between two requests of a slow machine.
#[derive(Default)]
struct Sessions {
    kept: MemorySessionStore,
    saved: Mutex<Vec<SessionId>>,
}

impl Sessions {
    /// Ends the time of every session kept.
    async fn run_out(&self) {
        let saved = std::mem::take(&mut *self.saved.lock().unwrap());
        for id in saved {
            if let Some(session) = self.kept.load(&id, None).await.unwrap() {
                self.kept.save(&id, session, Duration::ZERO).await.unwrap();
            }
        }
    }
}

impl SessionStore for Sessions {
    fn save<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Option<String>>> {
        self.saved.lock().unwrap().push(id.clone());
        self.kept.save(id, session, ttl)
    }

    fn update<'a>(&'a self, id: &'a SessionId, session: Bytes, ttl: Duration) -> BoxFuture<'a, Result<Updated>> {
        self.saved.lock().unwrap().push(id.clone());
        self.kept.update(id, session, ttl)
    }

    fn load<'a>(&'a self, id: &'a SessionId, carried: Option<&'a str>) -> BoxFuture<'a, Result<Option<Bytes>>> {
        self.kept.load(id, carried)
    }

    fn remove<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.kept.remove(id)
    }

    fn take<'a>(&'a self, id: &'a SessionId) -> BoxFuture<'a, Result<bool>> {
        self.kept.take(id)
    }

    fn take_expired<'a>(&'a self, limit: usize) -> BoxFuture<'a, Result<Vec<(SessionId, Forgotten)>>> {
        self.kept.take_expired(limit)
    }
}

fn builder(sessions: &Arc<Sessions>) -> AppBuilder {
    App::builder()
        .mount::<DraftPage>("/draft")
        .session::<Visit>()
        .session_store(sessions.clone())
        .mode(Mode::Development)
}

fn resumable(sessions: &Arc<Sessions>) -> App {
    builder(sessions).resumable_pages(Duration::from_secs(3600)).build()
}

/// Logs in with the link `login`, writes `lines` lines, and gives the URL of the draft.
async fn write(tester: &mut Tester, login: &str, lines: u32) -> String {
    tester.start::<DraftPage>(()).await;
    tester.click(login).await;
    for _ in 0..lines {
        tester.click("add").await;
    }
    tester.assert_text("lines", &lines.to_string());
    tester.url().to_owned()
}

#[tokio::test]
async fn a_browser_that_finds_its_session_ended_goes_on_with_its_pages_once_the_same_user_logs_in() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(resumable(&sessions));
    let draft = write(&mut tester, "ana", 2).await;
    sessions.run_out().await;

    tester.get(&draft).await.assert_status(StatusCode::GONE);
    tester.start::<DraftPage>(()).await.assert_text("user", "nobody");
    tester.click("ana").await;

    tester
        .get(&draft)
        .await
        .assert_page::<DraftPage>()
        .assert_text("user", "ana")
        .assert_text("lines", "2");
    tester.click("add").await.assert_text("lines", "3");
}

#[tokio::test]
async fn the_sweep_sets_the_pages_aside_and_another_browser_finds_them_at_the_users_login() {
    let sessions = Arc::<Sessions>::default();
    let app = resumable(&sessions);
    let mut tester = Tester::new(app.clone());
    let draft = write(&mut tester, "ana", 1).await;
    sessions.run_out().await;
    assert_eq!(app.sweep_sessions().await.unwrap(), 1);

    let mut elsewhere = Tester::new(app);
    elsewhere.get(&draft).await.assert_status(StatusCode::GONE);
    elsewhere.start::<DraftPage>(()).await;
    elsewhere.click("ana").await;
    elsewhere.get(&draft).await.assert_text("lines", "1");

    // They moved to that session: the first browser, once logged in again, no longer finds them.
    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_status(StatusCode::GONE);
}

#[tokio::test]
async fn another_users_login_finds_none_and_leaves_them_to_the_user() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(resumable(&sessions));
    let draft = write(&mut tester, "ana", 1).await;
    sessions.run_out().await;

    tester.start::<DraftPage>(()).await;
    tester.click("luis").await.assert_text("user", "luis");
    tester.get(&draft).await.assert_status(StatusCode::GONE);

    tester.start::<DraftPage>(()).await;
    tester.click("logout").await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_text("lines", "1");
}

#[tokio::test]
async fn a_logout_removes_the_pages_as_always() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(resumable(&sessions));
    let draft = write(&mut tester, "ana", 1).await;
    tester.click("logout").await.assert_text("user", "nobody");
    sessions.run_out().await;

    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_status(StatusCode::GONE);
}

#[tokio::test]
async fn a_login_again_of_the_same_user_keeps_the_pages_of_the_session_before() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(resumable(&sessions));
    let draft = write(&mut tester, "ana", 1).await;

    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_text("lines", "1");
}

#[tokio::test]
async fn the_pages_of_a_login_that_named_no_user_go_with_their_session() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(resumable(&sessions));
    let draft = write(&mut tester, "plain", 1).await;
    sessions.run_out().await;

    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_status(StatusCode::GONE);
}

#[tokio::test]
async fn without_resumable_pages_a_login_that_names_its_user_finds_none() {
    let sessions = Arc::<Sessions>::default();
    let mut tester = Tester::new(builder(&sessions).build());
    let draft = write(&mut tester, "ana", 1).await;
    sessions.run_out().await;

    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_status(StatusCode::GONE);
}

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-resumable-{name}")))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn the_pages_set_aside_on_disk_are_found_after_a_restart() {
    let folder = Folder::new();
    let sessions = Arc::<Sessions>::default();
    let on_disk = || {
        builder(&sessions)
            .secret([7; 32])
            .store(BackedStore::new(FileBacking::open(&folder.0).unwrap()))
            .resumable_pages(Duration::from_secs(3600))
            .build()
    };
    let before = on_disk();
    let mut tester = Tester::new(before.clone());
    let draft = write(&mut tester, "ana", 2).await;
    sessions.run_out().await;
    assert_eq!(before.sweep_sessions().await.unwrap(), 1);
    drop(before);

    let mut tester = Tester::new(on_disk());
    tester.start::<DraftPage>(()).await;
    tester.click("ana").await;
    tester.get(&draft).await.assert_text("lines", "2");
}

#[test]
#[should_panic(expected = "sets no pages aside")]
fn a_store_that_sets_nothing_aside_is_refused() {
    builder(&Arc::default())
        .store(SealedStore::signed(vec![SealingKey::generate(1)]))
        .resumable_pages(Duration::from_secs(3600))
        .build();
}

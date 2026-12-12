//! The sweep of the sessions, for the session listeners (#181): started as the server starts, ended as the
//! server stops and stops the application.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::lifecycle::{ApplicationListener, SessionEnd, SessionEvent, SessionListener};
use bails::{App, BoxFuture, Component, Label, Link, Mode, Page, PageContext, Result, template};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::browser::Browser;

#[template("counter.html")]
struct CounterView;

/// What the session keeps: how often its visitor clicked.
#[derive(Default, Serialize, Deserialize)]
struct Clicks(u32);

/// A page whose link counts the clicks in the session.
struct ClicksPage;

impl Page for ClicksPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(CounterView {
            count: Label::new(|_: &()| 0),
            increment: Link::new(|_: &mut (), cx| cx.session::<Clicks>().expect("the session").0 += 1),
        })
    }
}

/// What the listeners heard.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn push(&self, line: impl Into<String>) {
        self.0.lock().unwrap().push(line.into());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl SessionListener for Heard {
    fn created(&self, _session: &SessionEvent<'_>) {
        self.push("created");
    }

    fn ended(&self, _session: &SessionEvent<'_>, end: SessionEnd) {
        self.push(format!("ended {end:?}"));
    }
}

impl ApplicationListener for Heard {
    fn stopping<'a>(&'a self, _app: &'a App) -> BoxFuture<'a, Result<()>> {
        self.push("stopping");
        Box::pin(std::future::ready(Ok(())))
    }
}

#[tokio::test]
async fn the_sessions_are_swept_from_the_start_until_the_server_stops() {
    let heard = Heard::default();
    let app = App::builder()
        .mount::<ClicksPage>("/clicks")
        .session::<Clicks>()
        .session_idle_timeout(Duration::from_secs(1))
        .session_sweep(Duration::from_millis(50))
        .session_listener(heard.clone())
        .application_listener(heard.clone())
        .mode(Mode::Development)
        .build();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let server = tokio::spawn(plain_hyper::serve(listener, app.clone(), async {
        let _ = stopped.await;
    }));
    let mut browser = Browser::open(address).await;

    let page = browser.get("/clicks").await;
    assert!(app.sweeping().is_none(), "the server started the sweep");
    let answer = browser.click(&page, "/clicks", "increment").await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(heard.take(), ["created"]);

    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(
        heard.take(),
        ["ended Expired"],
        "the sweep told of the session whose time ran out"
    );

    stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .expect("the server stops, its idle connection closed")
        .unwrap();
    assert_eq!(heard.take(), ["stopping"], "and stops the application");
}

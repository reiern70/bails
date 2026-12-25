//! A session's slowdown (#419): the delay before its Ajax events are answered, but those exempted, and the speed its
//! uploads are read at, kept in the session.

use std::time::Duration;

use bails::push::Timer;
use bails::slowdown::{AnswerDelay, EXEMPT_PARAM, Slowdown, UploadSpeed};
use bails::{
    Answer, App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Resource, ResourceBody,
    ResourceContext, Result, current, template,
};
use bails_test::Tester;
use http::Method;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

const COUNT: Handle = Handle::new();

#[template("templates/slowdown.html")]
struct SlowdownView;

#[derive(Serialize, Deserialize)]
struct Clicks {
    count: u32,
}

struct SlowdownPage;

impl Page for SlowdownPage {
    type Params = ();
    type State = Clicks;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Clicks> {
        Ok(Clicks { count: 0 })
    }

    fn build(_clicks: &Clicks) -> Box<dyn Component<Clicks>> {
        Box::new(SlowdownView {
            count: Label::new(|clicks: &Clicks| clicks.count).handle(COUNT),
            slowdown: Label::new(|_: &Clicks| {
                let slowdown = current::slowdown().unwrap_or_default();
                format!("{} {}", slowdown.delay.name(), slowdown.upload.name())
            }),
            slow: Link::new(|_: &mut Clicks, cx| {
                cx.set_slowdown(Slowdown {
                    delay: AnswerDelay::Second,
                    upload: UploadSpeed::Slow,
                });
            }),
            count_up: Link::new(|clicks: &mut Clicks, cx| {
                clicks.count += 1;
                cx.add(&COUNT);
            }),
        })
    }
}

/// Reads a streamed body to its end and answers how many bytes came.
struct Sink;

impl Resource for Sink {
    type Params = ();
    const METHODS: &'static [Method] = &[Method::POST];
    const BODY: ResourceBody = ResourceBody::streamed().limit(1024 * 1024);

    async fn respond(_params: (), cx: &ResourceContext<'_>) -> Result<Answer> {
        let mut body = cx.body_stream()?;
        while body.chunk().await?.is_some() {}
        Ok(Answer::text(body.read().to_string()))
    }
}

fn tester() -> Tester {
    let app = App::builder()
        .mount::<SlowdownPage>("/")
        .mount_resource::<Sink>("/sink")
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Timer::new(|wait| Box::pin(tokio::time::sleep(wait))))
}

async fn timed(tester: &mut Tester, fields: &[(&str, &str)]) -> Duration {
    let started = Instant::now();
    tester.fire_with("count_up", "click", fields).await;
    started.elapsed()
}

async fn upload(tester: &mut Tester, bytes: usize) -> Duration {
    let started = Instant::now();
    let answer = tester
        .post_resource::<Sink>(())
        .attach("file", "a.bin", "application/octet-stream", vec![7; bytes])
        .send()
        .await;
    assert!(answer.text().parse::<usize>().unwrap() > bytes, "{}", answer.text());
    started.elapsed()
}

#[tokio::test(start_paused = true)]
async fn a_session_waits_before_its_ajax_events_once_it_chose_to() {
    let mut tester = tester();
    tester.get("/").await;
    tester.assert_text("slowdown", "none full");
    assert!(
        timed(&mut tester, &[]).await < Duration::from_millis(100),
        "nothing slows down at first"
    );

    tester.click("slow").await;
    assert!(timed(&mut tester, &[]).await >= Duration::from_secs(1));
    tester.assert_text("count", "2");
    assert!(
        timed(&mut tester, &[(EXEMPT_PARAM, "true")]).await < Duration::from_millis(100),
        "an exempted event never waits"
    );

    tester.get("/").await;
    tester.assert_text("slowdown", "second slow");
}

#[tokio::test(start_paused = true)]
async fn a_session_reads_its_uploads_at_the_speed_it_chose() {
    let mut tester = tester();
    tester.get("/").await;
    assert!(upload(&mut tester, 256 * 1024).await < Duration::from_millis(100));

    tester.click("slow").await;
    let took = upload(&mut tester, 256 * 1024).await;
    assert!(took >= Duration::from_secs(4), "64 kB/s: {took:?}");
}

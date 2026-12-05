//! The Redis bus (#13) on a Redis server, as the store's tests find one (`BAILS_REDIS_URL`, or Docker with the feature
//! `containers`): what a server pushes reaches the pages connected to another, once, and its own pages at once.

use std::time::Duration;

use bails::push::{Audience, Push, PushBus};
use bails::state::SessionId;
use bails::{App, Component, ComponentExt, Container, Mode, Page, PageContext, Result, template};
use bails_redis::RedisPushBus;
use bails_test::Tester;
use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use serde_json::json;

#[template("templates/news.html")]
struct NewsView;

/// A page subscribed to the topic `news`.
struct NewsPage;

impl Page for NewsPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(NewsView {
            news: Container::empty().subscribe("news"),
        })
    }
}

/// The URL of the Redis server of the tests.
async fn url() -> (String, Option<Box<dyn std::any::Any>>) {
    if let Ok(url) = std::env::var("BAILS_REDIS_URL") {
        return (url, None);
    }
    #[cfg(feature = "containers")]
    {
        use testcontainers_modules::testcontainers::ImageExt;
        use testcontainers_modules::testcontainers::runners::AsyncRunner;

        let container = testcontainers_modules::redis::Redis::default()
            .with_tag("7.4-alpine")
            .start()
            .await
            .expect("Redis starts");
        let port = container.get_host_port_ipv4(6379).await.unwrap();
        (format!("redis://127.0.0.1:{port}"), Some(Box::new(container)))
    }
    #[cfg(not(feature = "containers"))]
    panic!("set BAILS_REDIS_URL to a Redis server, or run with the feature `containers`")
}

/// A server of the application, on `channel` of the Redis at `url`.
async fn server(url: &str, channel: &str) -> App {
    let bus = RedisPushBus::connect_to(url, channel).await.expect("Redis answers");
    App::builder()
        .mount::<NewsPage>("/news")
        .mode(Mode::Development)
        .push_bus(bus)
        .build()
}

/// A channel of the test's own, since the tests may share one server.
fn channel() -> String {
    format!("test-{}:push", SessionId::generate().as_str())
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn a_push_on_one_server_reaches_the_pages_of_another_once_and_its_own_at_once() {
    let (url, _container) = url().await;
    let channel = channel();
    let (one, two) = (server(&url, &channel).await, server(&url, &channel).await);
    let (mut ana, mut bea) = (Tester::new(one.clone()), Tester::new(two.clone()));
    ana.start::<NewsPage>(()).await;
    bea.start::<NewsPage>(()).await;
    ana.connect().await;
    bea.connect().await;

    one.pusher()
        .send(Audience::topic("news"), Push::new().message(json!("from one")));

    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("from one")]);
    bea.receive().await;
    assert_eq!(bea.pushed().unwrap().messages, [json!("from one")]);

    two.pusher()
        .send(Audience::topic("news"), Push::new().message(json!("from two")));
    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("from two")]);
    bea.receive().await;

    // Neither got anything twice, Redis' echo of their own server's pushes included.
    tokio::time::sleep(Duration::from_millis(300)).await;
    ana.assert_no_push();
    bea.assert_no_push();
}

#[tokio::test]
#[cfg_attr(
    not(feature = "containers"),
    ignore = "needs BAILS_REDIS_URL, or the feature containers"
)]
async fn what_is_no_push_on_the_channel_is_skipped() {
    let (url, _container) = url().await;
    let channel = channel();
    let app = server(&url, &channel).await;
    let other = RedisPushBus::connect_to(url.as_str(), &channel).await.unwrap();
    let mut ana = Tester::new(app);
    ana.start::<NewsPage>(()).await;
    ana.connect().await;

    let client = redis::Client::open(url.as_str()).unwrap();
    let mut connection = ConnectionManager::new(client).await.unwrap();
    let _: () = connection.publish(&channel, "not a push").await.unwrap();
    other.publish(std::sync::Arc::new(bails::push::Pushed::new(
        Audience::topic("news"),
        Push::new().message(json!("after")),
    )));

    ana.receive().await;
    assert_eq!(ana.pushed().unwrap().messages, [json!("after")]);
}

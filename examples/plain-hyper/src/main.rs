//! A Bails application served by Hyper itself, without an adapter (#678): a page whose link pushes to every page open,
//! over their WebSockets. Run it with `cargo run --example plain-hyper` and open <http://127.0.0.1:3000/> in two tabs.

use bails::push::{Push, TopicOf};
use bails::{App, Component, ComponentExt, Container, Handle, Label, Link, Mode, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

const TALKING: TopicOf<()> = TopicOf::new("talk");

const TALK: Handle = Handle::new();

#[template("talk.html")]
struct TalkView;

#[derive(Default, Serialize, Deserialize)]
struct Said {
    count: u32,
}

struct TalkPage;

impl Page for TalkPage {
    type Params = ();
    type State = Said;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Said> {
        Ok(Said::default())
    }

    fn build(_state: &Said) -> Box<dyn Component<Said>> {
        Box::new(TalkView {
            talk: Container::new(talk_view::Talk {
                count: Label::new(|said: &Said| said.count),
            })
            .subscribe_to(TALKING)
            .handle(TALK),
            say: Link::new(|said: &mut Said, cx| {
                said.count += 1;
                cx.add(&TALK);
                cx.push(TALKING, Push::new().message(serde_json::json!("said")));
            }),
        })
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = App::builder()
        .mount::<TalkPage>("/")
        .websockets()
        .mode(Mode::Development)
        .build();
    let listener = TcpListener::bind("127.0.0.1:3000").await?;
    println!("http://{}/", listener.local_addr()?);
    plain_hyper::serve(listener, app, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await;
    Ok(())
}

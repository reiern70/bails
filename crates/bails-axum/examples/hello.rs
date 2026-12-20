//! Hello, world: a Bails page served by Axum.
//!
//! ```sh
//! cargo run -p bails-axum --example hello
//! ```
//!
//! Then open <http://127.0.0.1:3000/>, or `/hello/Ana?times=3`, or download a greeting from the resource at
//! `/cards/Ana?times=3`. `BAILS_ADDR` changes the address, such as `BAILS_ADDR=0.0.0.0:3000` to open it from another
//! machine.
//!
//! The link "Once more" greets once more by Ajax (#10): the JavaScript client (#18) sends the click, and the answer
//! updates the greeting alone. The counter and the guestbook, in `examples/`, show more: panels, Ajax, forms, texts.

use std::net::SocketAddr;

use axum::Router;
use bails::{
    Answer, App, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Resource, ResourceContext, Result,
    template,
};
use bails_axum::RouterExt;
use serde::{Deserialize, Serialize};

#[template("hello.html")]
struct HelloView;

#[derive(Serialize, Deserialize)]
struct Greeting {
    name: String,
    times: usize,
}

/// The page at `/`, which greets the world.
struct Home;

impl Page for Home {
    type Params = ();
    type State = Greeting;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Greeting> {
        Ok(Greeting {
            name: "world".into(),
            times: 1,
        })
    }

    fn build(_state: &Greeting) -> Box<dyn Component<Greeting>> {
        view()
    }
}

/// The parameters of `/hello/{name}?times=3`.
#[derive(Serialize, Deserialize)]
struct HelloParams {
    name: String,
    times: Option<usize>,
}

/// The page at `/hello/{name}`, which greets someone, as many times as asked.
struct Hello;

impl Page for Hello {
    type Params = HelloParams;
    type State = Greeting;

    async fn init(params: HelloParams, _cx: &PageContext<'_>) -> Result<Greeting> {
        Ok(Greeting {
            name: params.name,
            times: params.times.unwrap_or(1).clamp(1, 10),
        })
    }

    fn build(_state: &Greeting) -> Box<dyn Component<Greeting>> {
        view()
    }
}

fn view() -> Box<dyn Component<Greeting>> {
    let hello = Handle::new();
    Box::new(HelloView {
        greeting: Label::new(|greeting: &Greeting| greet(&greeting.name, greeting.times)).handle(hello),
        more: Link::new(move |greeting: &mut Greeting, cx| {
            greeting.times = (greeting.times + 1).min(10);
            cx.add(&hello);
        }),
    })
}

fn greet(name: &str, times: usize) -> String {
    vec![format!("Hello, {name}!"); times].join(" ")
}

/// The resource at `/cards/{name}`, a greeting to download as a text file.
struct Card;

impl Resource for Card {
    type Params = HelloParams;

    async fn respond(params: HelloParams, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let times = params.times.unwrap_or(1).clamp(1, 10);
        let text = greet(&params.name, times) + "\n";
        Ok(Answer::text(text)
            .download(&format!("hello-{}.txt", params.name))
            .etag(format!("v1-{times}")))
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = App::builder()
        .mount::<Home>("/")
        .mount::<Hello>("/hello/{name}")
        .mount_resource::<Card>("/cards/{name}")
        .mode(Mode::Development)
        .build();
    let router = Router::new().bails(app);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    // With the peer's address, which the development mode checks (#272).
    axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await
}

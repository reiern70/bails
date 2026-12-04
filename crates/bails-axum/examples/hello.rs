//! Hello, world: a Bails page served by Axum.
//!
//! ```sh
//! cargo run -p bails-axum --example hello
//! ```
//!
//! Then open <http://127.0.0.1:3000/>, or `/hello/Ana?times=3`. `BAILS_ADDR` changes the address, such as
//! `BAILS_ADDR=0.0.0.0:3000` to open it from another machine.
//!
//! Links and forms that change a page's state need the JavaScript client (#18) and the forms (#9); the counter and
//! guestbook examples of #12 come with them.

use axum::Router;
use bails::{App, Component, Label, Mode, Page, PageContext, Result, template};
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
    Box::new(HelloView {
        greeting: Label::new(|greeting: &Greeting| {
            vec![format!("Hello, {}!", greeting.name); greeting.times].join(" ")
        }),
    })
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = App::builder()
        .mount::<Home>("/")
        .mount::<Hello>("/hello/{name}")
        .mode(Mode::Development)
        .build();
    let router = Router::new().bails(app);

    let address = std::env::var("BAILS_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, router).await
}

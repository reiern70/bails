//! A Bails application served by AWS Lambda (#683): a counter whose clicks any instance of the function answers, as
//! its state travels sealed with the page. Build it with `cargo lambda build --release --example serverless-lambda`
//! and give the function a random `BAILS_SECRET` of 64 hexadecimal digits; `BAILS_STREAMING=1` streams its answers,
//! for a function URL or an API Gateway integration that streams responses (#753).

use bails::{App, Component, Label, Link, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};

#[template("counter.html")]
struct CounterView;

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    count: u32,
}

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Counter;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Counter> {
        Ok(Counter::default())
    }

    fn build(_state: &Counter) -> Box<dyn Component<Counter>> {
        Box::new(CounterView {
            count: Label::new(|counter: &Counter| counter.count),
            increment: Link::new(|counter: &mut Counter, _| counter.count += 1),
        })
    }
}

/// The 32 bytes of `hex`, when it has 64 hexadecimal digits.
fn secret(hex: &str) -> Option<[u8; 32]> {
    let mut secret = [0; 32];
    if hex.len() != 64 {
        return None;
    }
    for (byte, pair) in secret.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(secret)
}

#[tokio::main]
async fn main() -> std::result::Result<(), lambda_http::Error> {
    let secret = std::env::var("BAILS_SECRET")
        .ok()
        .and_then(|hex| secret(&hex))
        .ok_or("BAILS_SECRET: 64 hexadecimal digits")?;
    let app = serverless_lambda::stateless(App::builder().mount::<CounterPage>("/"), secret).build();
    if std::env::var("BAILS_STREAMING").is_ok_and(|value| value == "1") {
        serverless_lambda::serve_streaming(app).await
    } else {
        serverless_lambda::serve(app).await
    }
}

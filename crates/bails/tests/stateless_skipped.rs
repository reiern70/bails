//! A page that takes events without a session keeps, for its handlers and its resources, what Serde skips in the state
//! its `init` made (#1864).

use bails::form::FeedbackPanel;
use bails::{
    Answer, App, Button, Component, ComponentExt, Container, DataPage, Download, Error, ErrorKind, Form, Handle, Label,
    Link, Loaded, Mode, PageContext, Result, StatelessEvents, TextField, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const NOTE: Handle = Handle::new();
const FILE: Handle = Handle::new();

#[derive(Serialize, Deserialize)]
struct Asked {
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Activation {
    #[serde(skip)]
    token: String,
    name: String,
    activated: bool,
    hidden: bool,
}

#[template("templates/stateless_skipped.html")]
struct StatelessSkippedView;

type View = Loaded<Activation, String>;

struct ActivatePage;

impl DataPage for ActivatePage {
    type Params = Asked;
    type State = Activation;
    type Data = String;

    async fn init(asked: Asked, _cx: &PageContext<'_>) -> Result<Activation> {
        Ok(Activation {
            token: asked.token,
            name: String::new(),
            activated: false,
            hidden: false,
        })
    }

    /// Finds the account by the token, as every load does.
    async fn load(activation: &Activation, _cx: &PageContext<'_>) -> Result<String> {
        match activation.token.as_str() {
            "abc" => Ok("ana".to_owned()),
            _ => Err(Error::new(ErrorKind::NotFound, "no such token")),
        }
    }

    fn stateless_events() -> StatelessEvents {
        StatelessEvents::Lost
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(StatelessSkippedView {
            messages: FeedbackPanel::new(),
            shown: Label::new(|page: &View| format!("{} {}", page.token, page.activated)),
            form: Form::new(stateless_skipped_view::Form {
                name: TextField::new(lens!(View => name)).required(),
                activate: Button::new(|page: &mut View, cx| {
                    page.activated = page.token == "abc";
                    cx.info("Done.");
                }),
            }),
            note: Container::new(stateless_skipped_view::Note {
                gone: Container::empty()
                    .on_remove(|page: &View, _cx| assert_eq!(page.token, "abc"))
                    .visible_when(|page: &View| !page.hidden),
            })
            .handle(NOTE),
            hide: Link::new(|page: &mut View, cx| {
                page.hidden = true;
                cx.add(&NOTE);
            }),
            file: Link::new(|_: &mut View, cx| {
                cx.download(Download::resource(&FILE, "token")).expect("one download");
            })
            .with_resource("token", |_params, page: &mut View, _cx| {
                Ok(Answer::text(page.token.clone()))
            })
            .handle(FILE),
        })
    }
}

async fn opened(javascript: bool) -> Tester {
    let app = App::builder()
        .mount::<ActivatePage>("/activate")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.set_javascript(javascript);
    tester
        .start::<ActivatePage>(Asked { token: "abc".into() })
        .await
        .assert_text("shown", "abc false");
    tester
}

#[tokio::test]
async fn a_handler_finds_what_init_put_into_a_skipped_field() {
    for javascript in [true, false] {
        let mut tester = opened(javascript).await;
        tester
            .form("form")
            .fill("name", "Ana")
            .submit_with("activate")
            .await
            .assert_text("shown", "abc true");
    }
}

#[tokio::test]
async fn a_form_that_refuses_its_input_shows_the_page_with_the_skipped_field() {
    for javascript in [true, false] {
        let mut tester = opened(javascript).await;
        tester
            .form("form")
            .submit_with("activate")
            .await
            .assert_text("shown", "abc false");
    }
}

#[tokio::test]
async fn an_event_that_removes_a_component_loads_the_page_as_it_was_with_the_skipped_field() {
    let mut tester = opened(true).await;
    tester.click("hide").await;
    tester.assert_updated(&NOTE).assert_invisible("note:gone");
}

#[tokio::test]
async fn a_resource_reads_the_skipped_field() {
    let mut tester = opened(true).await;
    tester.click("file").await;
    assert_eq!(tester.downloaded().expect("a download").text(), "abc");
}

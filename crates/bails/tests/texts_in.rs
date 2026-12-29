//! A text in a language given, whatever the request's (#1868): of a handler, of a service, and of a task.

use bails::{
    App, Args, Component, ErrorKind, EventContext, Language, Link, Mode, Page, PageContext, Result, Texts, current,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

/// The subjects of the emails sent.
#[derive(Default, Serialize, Deserialize)]
struct Outbox(Vec<String>);

#[template("templates/texts_in.html")]
struct MailView;

struct MailPage;

impl Page for MailPage {
    type Params = ();
    type State = Outbox;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Outbox> {
        Ok(Outbox::default())
    }

    fn build(_state: &Outbox) -> Box<dyn Component<Outbox>> {
        Box::new(MailView {
            send: Link::new(|outbox: &mut Outbox, cx: &mut EventContext<'_>| {
                let reader = language("es-PA");
                let total = Args::new().with("total", bails::Arg::decimal("1234.50").unwrap());
                outbox.0.push(cx.text_with("subject", &total).unwrap());
                outbox.0.push(cx.texts().text_in(&reader, "subject", &total).unwrap());
                let request = current::request().unwrap();
                outbox
                    .0
                    .push(request.texts().text_in(&reader, "bye", &Args::new()).unwrap());
            }),
        })
    }
}

fn language(tag: &str) -> Language {
    Language::parse(tag).unwrap()
}

fn app() -> App {
    let texts = Texts::builder()
        .add("en", "subject = Total: { $total }\nbye = Bye\nonly-here = Here")
        .add("es", "subject = Importe: { $total }\nbye = Adiós")
        .default_language("en")
        .build()
        .unwrap();
    App::builder()
        .mount::<MailPage>("/")
        .texts(texts)
        .mode(Mode::Development)
        .build()
}

#[tokio::test]
async fn a_handler_writes_an_email_in_its_reader_s_language() {
    let mut tester = Tester::new(app());
    tester.start::<MailPage>(()).await;
    tester.click("send").await;
    let sent = &tester.state::<MailPage>().0;
    assert_eq!(sent[0], "Total: 1,234.50");
    assert_eq!(sent[1], "Importe: 1,234.50");
    assert_eq!(sent[2], "Adiós");
}

#[test]
fn a_task_reads_a_text_without_a_request() {
    let texts = app().texts();
    let total = Args::new().with("total", bails::Arg::decimal("1234.50").unwrap());
    let read = |tag: &str| texts.text_in(&language(tag), "subject", &total).unwrap();
    assert_eq!(read("es-ES"), "Importe: 1234,50");
    // A language the application does not speak: the default one, its numbers too.
    assert_eq!(read("de"), "Total: 1,234.50");

    let none = Args::new();
    assert_eq!(texts.text_in(&language("es"), "only-here", &none).unwrap(), "Here");
    let missing = texts.text_in(&language("es"), "nowhere", &none).unwrap_err();
    assert_eq!(missing.kind(), ErrorKind::Internal);
    assert!(missing.to_string().contains("`nowhere`"), "{missing}");
    assert!(Texts::default().text_in(&language("es"), "bye", &none).is_err());
}

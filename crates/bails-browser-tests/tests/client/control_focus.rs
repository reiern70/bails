//! The focus an Ajax answer gives to a widget that draws around a form control (#1843), in a browser: the part the user
//! types in, or opens, gets it, not the element around it, which takes none.

use antilia_widgets::{Autocomplete, Chips, ChoiceProvider, DatePicker, Dropdown, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{App, BoxFuture, Component, Form, Link, Mode, Page, PageContext, Result, Texts, lens, template};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, by_path};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The widgets, in the order they get the focus, each with the id of the part of it that has it then.
const FIELDS: [(&str, &str); 4] = [
    ("kind", "bails-form:kind-control-toggle"),
    ("day", "bails-form:day-control-text"),
    ("buyer", "bails-form:buyer-control-text"),
    ("tags", "bails-form:tags-control-text"),
];

#[template("control_focus.html")]
struct FocusView;

#[derive(Default, Serialize, Deserialize)]
struct Sale {
    turn: usize,
    kind: String,
    day: Option<NaiveDate>,
    buyer: Option<String>,
    tags: Vec<String>,
}

/// The one customer there is.
struct Customers;

impl ChoiceProvider<Sale> for Customers {
    type Choice = String;

    fn search<'a>(
        &'a self,
        _term: &'a str,
        _max: usize,
        _state: &'a Sale,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<String>>> {
        Box::pin(async { Ok(vec!["Ana".to_owned()]) })
    }

    fn key(&self, customer: &String) -> String {
        customer.clone()
    }

    fn label(&self, customer: &String) -> String {
        customer.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a Sale, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move { Some(key.to_owned()) })
    }
}

fn kinds(_: &Sale) -> Vec<String> {
    vec!["A".to_owned(), "B".to_owned()]
}

struct FocusPage;

impl Page for FocusPage {
    type Params = ();
    type State = Sale;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Sale> {
        Ok(Sale::default())
    }

    fn build(_sale: &Sale) -> Box<dyn Component<Sale>> {
        Box::new(FocusView {
            next: Link::new(|sale: &mut Sale, cx| {
                let path = format!("form:{}", FIELDS[sale.turn].0);
                // Drawn anew too, as a form that points at the field it refuses.
                cx.add_path(&path);
                cx.focus_path(&path);
                sale.turn += 1;
            }),
            form: Form::new(focus_view::Form {
                kind: Dropdown::new(lens!(Sale => kind), kinds),
                day: DatePicker::new(lens!(Sale => day)),
                buyer: Autocomplete::new(lens!(Sale => buyer), Customers),
                tags: Chips::new(lens!(Sale => tags)),
            }),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_part_the_user_works_with_gets_the_focus() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<FocusPage>("/")
        .texts(texts)
        .widgets()
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/")).await;
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         document.querySelector('select.antilia-dropdown-native').getAttribute('aria-hidden') === 'true'",
    )
    .await;
    for (_, focused) in FIELDS {
        tab.click(&by_path("next")).await;
        tab.wait_for(&format!("document.activeElement?.id === {focused:?}"))
            .await;
    }
    browser.close().await;
}

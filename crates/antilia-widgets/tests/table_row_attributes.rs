//! The rows of a table get classes and attributes from their data (#1839).

use antilia_widgets::table::{AntiliaTable, Column, JsonRows, Reading, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, fields};
use bails::data::{DataProvider, Query};
use bails::table::{TableTextsExt, TagAttributes};
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize)]
struct Message {
    id: u32,
    error: Option<&'static str>,
}

impl Keyed for Message {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

struct Messages;

const MESSAGES: [Message; 2] = [
    Message { id: 1, error: None },
    Message {
        id: 2,
        error: Some("<no answer>"),
    },
];

impl DataProvider for Messages {
    type Row = Message;
    type Filter = String;

    async fn count(&self, _filter: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(2)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Message>> {
        Ok(query.slice(&MESSAGES).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Message>> {
        Ok(MESSAGES.into_iter().find(|message| message.id == *id))
    }
}

#[template("templates/row_attributes.html")]
struct MessagesView;

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    messages: TableState<String>,
}

struct Data {
    messages: TableData<Message>,
}

type View = Loaded<Shown, Data>;

const CLASS: u8 = 0;
const KEY: u8 = 1;
const JSON: u8 = 2;

/// The messages, whose failed ones say so in their row; with an attribute the table writes itself, or rows as JSON.
struct MessagesPage<const CASE: u8>;

impl<const CASE: u8> DataPage for MessagesPage<CASE> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown::default())
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            messages: Reading::new().load(&Messages, &shown.messages, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = AntiliaTable::new(InState(lens!(Shown => messages)), |page: &View| &page.data().messages)
            .columns(messages_view::Messages {
                id: Column::new(fields!(Message: id)),
            })
            .row_attributes(|message: &Message| match message.error {
                Some(_) if CASE == KEY => TagAttributes::new().attribute("data-key", "3"),
                Some(error) => TagAttributes::new().class("failed").attribute("title", error),
                None => TagAttributes::new(),
            });
        Box::new(MessagesView {
            messages: if CASE == JSON {
                table.json_rows(JsonRows::new(Reading::new(), Messages))
            } else {
                table
            },
        })
    }
}

async fn page<const CASE: u8>() -> Tester {
    let texts = Texts::builder()
        .add("en", "id = Number\n")
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<MessagesPage<CASE>>("/")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<MessagesPage<CASE>>(()).await;
    tester
}

/// The start tag of the row `key`.
fn row(tester: &Tester, key: u32) -> String {
    let start = format!("<tr id=\"bails-messages-row-{key}\"");
    let html = tester.html();
    let at = html.find(&start).expect("the row is there");
    html[at..].split_inclusive('>').next().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn a_row_has_the_classes_and_attributes_of_its_data_after_its_own_escaped() {
    let tester = page::<CLASS>().await;
    tester.assert_status(StatusCode::OK);
    assert!(
        row(&tester, 1).ends_with("data-number=\"1\" class=\"even\">"),
        "{}",
        row(&tester, 1)
    );
    assert!(
        row(&tester, 2).ends_with("data-number=\"2\" class=\"odd failed\" title=\"&lt;no answer&gt;\">"),
        "{}",
        row(&tester, 2)
    );
}

#[tokio::test]
async fn an_attribute_the_table_writes_and_rows_as_json_render_an_error() {
    page::<KEY>()
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("a row of a table takes no attribute");
    page::<JSON>()
        .await
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_contains("row_attributes");
}

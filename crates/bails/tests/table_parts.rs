//! What an application adds to the data table's own markup (#1389): the attributes of its rows and cells, toolbars and
//! headers of its components, a caption, and the attributes of its columns (#1597).

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::table::{
    DataTable, PanelColumn, PropertyColumn, TableRows, TableState, TableTextsExt, TagAttributes, Toolbar,
};
use bails::{
    App, Component, ComponentExt, Constant, DataPage, EventContext, Handle, InState, Keyed, Label, Link, Loaded, Mode,
    PageContext, Result, Text, Texts, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const INVOICES_HANDLE: Handle = Handle::new();
const PICKED: Handle = Handle::new();

#[derive(Clone)]
struct Invoice {
    id: u32,
    amount: u32,
    note: &'static str,
}

impl Keyed for Invoice {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Three invoices; the second is of a hundred, and its note holds what must be escaped.
struct Invoices;

const INVOICES: [Invoice; 3] = [
    Invoice {
        id: 1,
        amount: 20,
        note: "",
    },
    Invoice {
        id: 2,
        amount: 100,
        note: "\"><b>",
    },
    Invoice {
        id: 3,
        amount: 30,
        note: "",
    },
];

impl DataProvider for Invoices {
    type Row = Invoice;
    type Filter = ();

    async fn count(&self, _: &(), _: &PageContext<'_>) -> Result<u64> {
        Ok(3)
    }

    async fn rows(&self, query: &Query<'_, ()>, _: &PageContext<'_>) -> Result<Vec<Invoice>> {
        let mut rows = INVOICES.to_vec();
        if let Some(Sort { order, .. }) = query.sort {
            rows.sort_by_key(|invoice| invoice.amount);
            if *order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, _: &PageContext<'_>) -> Result<Option<Invoice>> {
        Ok(INVOICES.into_iter().find(|invoice| invoice.id == *id))
    }
}

#[template("templates/invoices.html")]
struct InvoicesView;

#[template("templates/invoices_title.html")]
struct Title;

#[template("templates/invoices_total.html")]
struct Total;

#[template("templates/invoices_header.html")]
struct PickHeader;

/// The attribute the page of a test gives its rows, and the one it gives its last column.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Start {
    #[serde(default)]
    attribute: String,
    #[serde(default)]
    col: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    invoices: TableState,
    attribute: String,
    col: String,
    raised: u32,
    picked: String,
}

struct Data {
    invoices: TableRows<Invoice>,
}

type View = Loaded<Shown, Data>;

struct InvoicesPage;

impl DataPage for InvoicesPage {
    type Params = Start;
    type State = Shown;
    type Data = Data;

    async fn init(start: Start, _: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            attribute: start.attribute,
            col: start.col,
            ..Shown::default()
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            invoices: TableRows::load(&Invoices, &shown.invoices, 20, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let attribute = page.attribute.clone();
        let last = match page.col.as_str() {
            "" => TagAttributes::new(),
            name => TagAttributes::new().attribute(name.to_owned(), "2"),
        };
        let table = DataTable::new(InState(lens!(Shown => invoices)), |page: &View| &page.data().invoices)
            .caption(Label::new(|page: &View| {
                Text::new("caption").with("count", page.data().invoices.count())
            }))
            .row_attributes(move |invoice: &Invoice| {
                let attributes = TagAttributes::new()
                    .class_when("large", invoice.amount >= 100)
                    .attribute("data-note", "replaced")
                    .attribute("data-note", invoice.note);
                if attribute.is_empty() {
                    attributes
                } else {
                    attributes.attribute(attribute.clone(), "x")
                }
            })
            .column(PropertyColumn::new("number", |invoice: &Invoice| invoice.id))
            .column(
                PropertyColumn::new("amount", |invoice: &Invoice| invoice.amount)
                    .class("money")
                    .col_attributes(TagAttributes::new().class("narrow").attribute("title", "\"><b>"))
                    .sortable("amount")
                    .header_component(Label::new(|page: &View| format!("Amount +{}", page.raised)))
                    .cell_attributes(|invoice: &Invoice| {
                        TagAttributes::new()
                            .class_when("high", invoice.amount >= 100)
                            .attribute("title", invoice.note)
                    }),
            )
            .column(
                PanelColumn::new("pick", |invoice: &Invoice| Label::new(Constant(invoice.id)))
                    .header_component(PickHeader {
                        all: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                            page.picked = "all".into();
                            cx.add(&PICKED);
                        }),
                    })
                    .col_attributes(last),
            )
            .top_toolbar_before(
                Toolbar::Headers,
                Title {
                    year: Label::new(Constant(2026)),
                },
            )
            .bottom_toolbar(Total {
                sum: Label::new(|page: &View| {
                    let amounts = page.data().invoices.rows().iter().map(|invoice| invoice.amount);
                    amounts.sum::<u32>() + page.raised
                }),
                raise: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                    page.raised += 1;
                    cx.add(&INVOICES_HANDLE);
                }),
            })
            .handle(INVOICES_HANDLE);
        Box::new(InvoicesView {
            invoices: table,
            picked: Label::new(InState(lens!(Shown => picked))).handle(PICKED),
        })
    }
}

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", "number = Number\ncaption = { $count } invoices")
        .table_texts(&["en"])
        .default_language("en")
        .build()
        .unwrap();
    Tester::new(
        App::builder()
            .mount::<InvoicesPage>("/invoices")
            .texts(texts)
            .mode(Mode::Development)
            .build(),
    )
}

#[tokio::test]
async fn a_row_and_its_cells_get_the_attributes_of_its_data() {
    let mut tester = tester();
    tester.start::<InvoicesPage>(Start::default()).await;

    tester
        .assert_status(StatusCode::OK)
        .assert_attribute("invoices:rows:1", "class", "even")
        .assert_attribute("invoices:rows:2", "class", "odd large")
        .assert_attribute("invoices:rows:1", "data-note", "")
        .assert_contains("data-note=\"&quot;&gt;&lt;b&gt;\"")
        .assert_contains("<td class=\"money high\" title=\"&quot;&gt;&lt;b&gt;\">")
        .assert_contains("<td class=\"money\" title=\"\">")
        .assert_contains("<th class=\"money wicket_orderNone\"");
}

#[tokio::test]
async fn an_attribute_that_is_code_or_bails_own_fails_the_render() {
    for name in ["onclick", "style", "id", "data-bails-on-click", "a b"] {
        let mut tester = tester();
        let start = Start {
            attribute: name.into(),
            ..Start::default()
        };
        tester.start::<InvoicesPage>(start).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains("a row, a cell or a column of a DataTable takes no attribute");
    }
}

#[tokio::test]
async fn the_caption_comes_first_and_the_toolbars_in_the_order_given() {
    let mut tester = tester();
    tester.start::<InvoicesPage>(Start::default()).await;
    tester
        .assert_text("invoices:caption", "3 invoices")
        .assert_text("invoices:top:toolbar0:year", "2026")
        .assert_text("invoices:bottom:toolbar0:sum", "150");

    let html = tester.html();
    let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("no {text}: {html}"));
    let order = [
        at("<caption"),
        at("<colgroup"),
        at("<thead"),
        at("bails:path=\"invoices:top:toolbar0\""),
        at("bails:path=\"invoices:top:headers\""),
        at("<tbody"),
        at("<tfoot"),
        at("bails:path=\"invoices:bottom:toolbar0\""),
    ];
    assert!(order.is_sorted(), "{order:?}: {html}");
    assert_eq!(html.matches("bails:path=\"invoices:top:headers\"").count(), 1);
}

#[tokio::test]
async fn the_components_of_toolbars_and_headers_take_their_events() {
    let mut tester = tester();
    tester.start::<InvoicesPage>(Start::default()).await;

    tester.click("invoices:bottom:toolbar0:raise").await;
    tester
        .assert_updated("invoices")
        .assert_text("invoices:bottom:toolbar0:sum", "151")
        .assert_text("invoices:top:headers:amount:title", "Amount +1");

    tester.click("invoices:top:headers:pick:all").await;
    tester.assert_updated("picked").assert_text("picked", "all");
}

#[tokio::test]
async fn a_header_made_of_a_component_still_sorts_the_rows() {
    let mut tester = tester();
    tester.start::<InvoicesPage>(Start::default()).await;

    tester.click("invoices:top:headers:amount").await;
    tester
        .assert_updated("invoices")
        .assert_contains("aria-sort=\"ascending\"")
        .assert_attribute("invoices:rows:3", "class", "odd")
        .assert_attribute("invoices:rows:2", "class", "even large");
}

#[tokio::test]
async fn the_colgroup_has_a_col_for_each_column() {
    let mut tester = tester();
    tester.start::<InvoicesPage>(Start::default()).await;
    let colgroup = "<colgroup><col><col class=\"narrow\" title=\"&quot;&gt;&lt;b&gt;\"><col></colgroup>";
    tester.assert_contains(colgroup);

    tester.click("invoices:bottom:toolbar0:raise").await;
    tester.assert_updated("invoices").assert_contains(colgroup);
}

#[tokio::test]
async fn a_col_takes_no_style_and_no_span() {
    for (name, why) in [
        ("style", "a row, a cell or a column of a DataTable takes no attribute"),
        ("span", "takes no `span`"),
    ] {
        let mut tester = tester();
        let start = Start {
            col: name.into(),
            ..Start::default()
        };
        tester.start::<InvoicesPage>(start).await;
        tester
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_contains(why);
    }
}

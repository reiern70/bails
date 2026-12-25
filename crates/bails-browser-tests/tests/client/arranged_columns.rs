//! The columns of a table the application writes itself (#1189): resized and moved with the mouse and the keys, kept as the
//! table is rendered again, and reset.

use antilia_widgets::arranged_columns::COLUMN_ATTRIBUTE;
use antilia_widgets::table::{ColumnsState, Resizing};
use antilia_widgets::{ArrangedColumns, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Container, Handle, Label, Markup, Mode, Page, PageContext, RenderContext, Result,
    lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab};
use serde::{Deserialize, Serialize};

const FILL: Handle = Handle::new();
const FIT: Handle = Handle::new();
const FREE: Handle = Handle::new();
const TOLD: Handle = Handle::new();

#[template("arranged_columns.html")]
struct CitiesView;

#[derive(Default, Serialize, Deserialize)]
struct State {
    free: ColumnsState,
    fit: ColumnsState,
    rows: usize,
}

/// The application's table, its cells in the order its columns have; its last column is not arranged.
struct Cities(fn(&State) -> &ColumnsState);

impl Component<State> for Cities {
    fn render(&self, markup: &Markup, state: &State, cx: &mut RenderContext<'_>) -> Result<()> {
        let shown = (self.0)(state).shown(&COLUMNS);
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<thead><tr>");
        for id in &shown {
            out.markup("<th");
            out.attribute(COLUMN_ATTRIBUTE, id);
            out.markup(">");
            out.text(id);
            out.markup("</th>");
        }
        out.markup("<th></th></tr></thead><tbody>");
        for row in ROWS.iter().take(state.rows) {
            out.markup("<tr>");
            for id in &shown {
                out.markup("<td>");
                out.text(row[COLUMNS.iter().position(|column| column == id).unwrap_or_default()]);
                out.markup("</td>");
            }
            out.markup("<td>x</td></tr>");
        }
        out.markup("</tbody>");
        cx.close_tag(markup);
        Ok(())
    }
}

const COLUMNS: [&str; 3] = ["name", "country", "river"];

const ROWS: [[&str; 3]; 2] = [
    ["Porto", "Portugal", "Douro"],
    ["Villa Bartolomea di sopra", "Italy", "Adige"],
];

struct CitiesPage;

impl Page for CitiesPage {
    type Params = ();
    type State = State;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<State> {
        Ok(State {
            rows: 1,
            ..State::default()
        })
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(CitiesView {
            free: ArrangedColumns::new(Cities(|state| &state.free), COLUMNS, lens!(State => free))
                .resizable(Resizing::Stretch)
                .min_width(40)
                .movable()
                .fixed(["river"])
                .on_resize(|_: &mut State, cx| cx.add(&TOLD))
                .handle(FREE),
            fit: ArrangedColumns::new(Cities(|state| &state.fit), COLUMNS, lens!(State => fit))
                .resizable(Resizing::Fit)
                .keep_widths()
                .on_resize(|_: &mut State, cx| cx.add(&TOLD))
                .handle(FIT),
            more: Container::empty().on("click", |state: &mut State, cx| {
                state.rows += 1;
                cx.add(&FREE);
                cx.add(&FIT);
            }),
            reset: Container::empty().on("click", |state: &mut State, cx| {
                state.free = ColumnsState::default();
                cx.add(&FREE);
            }),
            told: Label::new(|state: &State| format!("{:?} {:?}", state.free.widths, state.fit.widths)).handle(TOLD),
        })
    }
}

async fn page() -> (Server, Browser, Tab) {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<CitiesPage>("/cities")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/cities")).await;
    tab.wait_for("document.querySelectorAll('.antilia-col-resizer').length === 5")
        .await;
    (server, browser, tab)
}

/// The width of the column `id` of the table `table`, in whole pixels.
async fn width(tab: &Tab, table: &str, id: &str) -> i64 {
    tab.eval(&format!(
        "Math.round({}.getBoundingClientRect().width)",
        cell(table, id)
    ))
    .await
}

fn cell(table: &str, id: &str) -> String {
    format!("document.querySelector('#bails-{table} th[{COLUMN_ATTRIBUTE}={id}]')")
}

fn part(table: &str, id: &str, part: &str) -> String {
    format!("#bails-{table} th[{COLUMN_ATTRIBUTE}={id}] > {part}")
}

const RESIZER: &str = ".antilia-col-resizer";
const MOVER: &str = ".antilia-col-mover";

fn order(is: &str) -> String {
    format!(
        "[...document.querySelectorAll('#bails-free th[{COLUMN_ATTRIBUTE}]')].map((cell) => cell.textContent).join() === '{is}'"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_stretching_tables_columns_keep_the_widths_the_user_gave_as_it_is_rendered_again_until_reset() {
    let (_server, browser, tab) = page().await;
    let (name, country) = (width(&tab, "free", "name").await, width(&tab, "free", "country").await);
    tab.drag(&part("free", "name", RESIZER), 70.0, 0.0).await;
    let wide = name + 70;
    tab.wait_for(&format!("document.body.textContent.includes('\"name\": {wide}')"))
        .await;
    assert_eq!(width(&tab, "free", "name").await, wide);
    assert_eq!(width(&tab, "free", "country").await, country);
    tab.run(&format!(
        "document.querySelector('{}').focus()",
        part("free", "name", RESIZER)
    ))
    .await;
    tab.press("ArrowRight").await;
    let wide = wide + 10;
    tab.wait_for(&format!("document.body.textContent.includes('\"name\": {wide}')"))
        .await;
    tab.click("body > button:nth-of-type(1)").await;
    tab.wait_for("document.querySelectorAll('#bails-free tbody tr').length === 2")
        .await;
    tab.wait_for(&format!(
        "Math.round({}.getBoundingClientRect().width) === {wide}",
        cell("free", "name")
    ))
    .await;
    assert_eq!(width(&tab, "free", "country").await, country);
    assert_eq!(
        tab.eval::<u32>("document.querySelectorAll('.antilia-col-resizer').length")
            .await,
        5
    );
    tab.click("body > button:nth-of-type(2)").await;
    tab.wait_for("!document.querySelector('#bails-free').hasAttribute('data-antilia-widths')")
        .await;
    // The second row's name is what the column is as wide as by its content.
    tab.wait_for(&format!(
        "Math.round({}.getBoundingClientRect().width) !== {wide} && \
         document.querySelector('#bails-free tbody tr:nth-child(2) td').scrollWidth <= \
         Math.ceil({}.getBoundingClientRect().width)",
        cell("free", "name"),
        cell("free", "name")
    ))
    .await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_fitting_table_keeps_its_width_and_its_last_column_has_no_edge() {
    let (_server, browser, tab) = page().await;
    let table = "Math.round(document.querySelector('#bails-fit').getBoundingClientRect().width)";
    let whole: i64 = tab.eval(table).await;
    let (name, country) = (width(&tab, "fit", "name").await, width(&tab, "fit", "country").await);
    tab.click("body > button:nth-of-type(1)").await;
    tab.wait_for("document.querySelectorAll('#bails-fit tbody tr').length === 2")
        .await;
    tab.wait_for(&format!(
        "Math.round({}.getBoundingClientRect().width) === {name}",
        cell("fit", "name")
    ))
    .await;
    tab.drag(&part("fit", "name", RESIZER), 30.0, 0.0).await;
    tab.wait_for(&format!(
        "document.body.textContent.includes('\"name\": {}')",
        name + 30
    ))
    .await;
    assert_eq!(width(&tab, "fit", "name").await, name + 30);
    assert_eq!(width(&tab, "fit", "country").await, country - 30);
    assert_eq!(tab.eval::<i64>(table).await, whole);
    let none = format!("document.querySelector('{}') === null", part("fit", "river", RESIZER));
    assert!(tab.eval::<bool>(&none).await);
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn columns_move_with_the_keys_and_the_mouse_but_for_the_fixed_one() {
    let (_server, browser, tab) = page().await;
    let mover = part("free", "name", MOVER);
    assert!(
        tab.eval::<bool>(&format!(
            "document.querySelector('{}') === null",
            part("free", "river", MOVER)
        ))
        .await
    );
    tab.run(&format!("document.querySelector('{mover}').focus()")).await;
    tab.press("ArrowRight").await;
    tab.wait_for(&order("country,name,river")).await;
    tab.wait_for(&format!("document.activeElement === document.querySelector('{mover}')"))
        .await;
    let place: f64 = tab
        .eval(&format!(
            "{}.getBoundingClientRect().left - document.querySelector('{mover}').getBoundingClientRect().left",
            cell("free", "country")
        ))
        .await;
    tab.drag(&mover, place, 0.0).await;
    tab.wait_for(&order("name,country,river")).await;
    browser.close().await;
}

#[template("shared_columns.html")]
struct SharesView;

#[derive(Default, Serialize, Deserialize)]
struct Shares {
    fill: ColumnsState,
    fit: ColumnsState,
    free: ColumnsState,
    more: bool,
}

/// A table of the columns of [`COLUMNS`] and one that is not arranged, its second row the longest.
struct Rows;

impl Component<Shares> for Rows {
    fn render(&self, markup: &Markup, state: &Shares, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<thead><tr>");
        for id in COLUMNS {
            out.markup("<th");
            out.attribute(COLUMN_ATTRIBUTE, id);
            out.markup(">");
            out.text(id);
            out.markup("</th>");
        }
        out.markup("<th></th></tr></thead><tbody>");
        for row in ROWS.iter().take(1 + usize::from(state.more)) {
            out.markup("<tr>");
            for text in row {
                out.markup("<td>");
                out.text(text);
                out.markup("</td>");
            }
            out.markup("<td>x</td></tr>");
        }
        out.markup("</tbody>");
        cx.close_tag(markup);
        Ok(())
    }
}

struct SharesPage;

impl Page for SharesPage {
    type Params = ();
    type State = Shares;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shares> {
        Ok(Shares::default())
    }

    fn build(_state: &Shares) -> Box<dyn Component<Shares>> {
        let given = [("name", 2.0)];
        Box::new(SharesView {
            fill: ArrangedColumns::new(Rows, COLUMNS, lens!(Shares => fill))
                .resizable(Resizing::Stretch)
                .fill()
                .proportions(given)
                .on_resize(|_: &mut Shares, cx| cx.add(&TOLD))
                .handle(FILL),
            fit: ArrangedColumns::new(Rows, COLUMNS, lens!(Shares => fit))
                .resizable(Resizing::Fit)
                .proportions(given)
                .handle(FIT),
            free: ArrangedColumns::new(Rows, COLUMNS, lens!(Shares => free))
                .resizable(Resizing::Stretch)
                .proportions(given)
                .handle(FREE),
            more: Container::empty().on("click", |state: &mut Shares, cx| {
                state.more = true;
                cx.add(&FILL);
                cx.add(&FIT);
                cx.add(&FREE);
            }),
            told: Label::new(|state: &Shares| format!("{:?}", state.fill.widths)).handle(TOLD),
        })
    }
}

/// Whether the columns of `table` have their shares, twice as wide the first as the others, and the table is `whole`
/// pixels wide.
fn shared(table: &str, whole: u32) -> String {
    let wide = |id: &str| format!("{}.getBoundingClientRect().width", cell(table, id));
    let (name, country, river) = (wide("name"), wide("country"), wide("river"));
    format!(
        "Math.abs({name} - 2 * {country}) <= 3 && Math.abs({country} - {river}) <= 1.5 && \
         Math.abs(document.querySelector('#bails-{table}').getBoundingClientRect().width - {whole}) <= 2"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn columns_share_the_tables_width_until_the_user_resizes_one() {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<SharesPage>("/shares")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/shares")).await;
    tab.run("document.querySelector('#room').style.width = '800px'").await;
    for (table, whole) in [("fill", 800), ("fit", 800), ("free", 600)] {
        tab.wait_for(&shared(table, whole)).await;
    }
    tab.click("body > button").await;
    tab.wait_for("document.querySelectorAll('tbody tr').length === 6").await;
    for (table, whole) in [("fill", 800), ("fit", 800), ("free", 600)] {
        tab.wait_for(&shared(table, whole)).await;
    }
    tab.run("document.querySelector('#room').style.width = '700px'").await;
    for (table, whole) in [("fill", 700), ("fit", 700), ("free", 600)] {
        tab.wait_for(&shared(table, whole)).await;
    }
    let (name, country) = (width(&tab, "fill", "name").await, width(&tab, "fill", "country").await);
    tab.drag(&part("fill", "name", RESIZER), 40.0, 0.0).await;
    tab.wait_for(&format!(
        "document.body.textContent.includes('\"name\": {}')",
        name + 40
    ))
    .await;
    tab.run("document.querySelector('#room').style.width = '800px'").await;
    tab.wait_for(&shared("fit", 800)).await;
    assert_eq!(width(&tab, "fill", "name").await, name + 40);
    assert_eq!(width(&tab, "fill", "country").await, country);
    browser.close().await;
}

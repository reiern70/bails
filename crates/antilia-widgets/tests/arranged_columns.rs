//! The columns of a table of the application's own (#1189): what the server writes for the module, the widths and moves
//! it keeps in the page state, and what it refuses.

use antilia_widgets::arranged_columns::COLUMN_ATTRIBUTE;
use antilia_widgets::table::{ColumnsState, MOVE_COLUMN_ACTION, RESIZE_COLUMNS_ACTION, Resizing};
use antilia_widgets::{ArrangedColumns, WidgetTextsExt};
use bails::text::Texts;
use bails::{
    App, Component, ComponentExt, Handle, Label, Markup, Mode, Page, PageContext, RenderContext, Result, lens, template,
};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

const TOLD: Handle = Handle::new();

#[template("templates/arranged_columns.html")]
struct CitiesView;

#[derive(Default, Serialize, Deserialize)]
struct State {
    cities: ColumnsState,
    locked: ColumnsState,
    rows: usize,
    heard: String,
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

struct CitiesPage<const BROKEN: bool>;

impl<const BROKEN: bool> Page for CitiesPage<BROKEN> {
    type Params = ();
    type State = State;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<State> {
        Ok(State {
            rows: 2,
            ..State::default()
        })
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        let columns = if BROKEN { ["name", "name", "river"] } else { COLUMNS };
        Box::new(CitiesView {
            cities: ArrangedColumns::new(Cities(|state| &state.cities), columns, lens!(State => cities))
                .resizable(Resizing::Stretch)
                .min_width(50)
                .keep_widths()
                .movable()
                .fixed(["river"])
                .on_resize(|state: &mut State, cx| {
                    state.heard.push_str("resized ");
                    cx.add(&TOLD);
                })
                .on_move(|state: &mut State, cx| {
                    state.heard.push_str("moved ");
                    cx.add(&TOLD);
                }),
            locked: ArrangedColumns::new(Cities(|state| &state.locked), COLUMNS, lens!(State => locked)),
            told: Label::new(|state: &State| state.heard.clone()).handle(TOLD),
        })
    }
}

async fn page() -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<CitiesPage<false>>("/cities")
        .mount::<CitiesPage<true>>("/broken")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<CitiesPage<false>>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

async fn act(tester: &mut Tester, path: &str, action: &str, value: &str) -> StatusCode {
    tester
        .fire_with(path, "action", &[("action", action), ("value", value)])
        .await;
    tester.status()
}

fn written(tester: &Tester, path: &str) -> String {
    tester.element(path).expect("the element is there").html().to_owned()
}

#[tokio::test]
async fn the_table_tells_the_module_how_its_columns_are_arranged() {
    let tester = page().await;
    let table = written(&tester, "cities");
    for part in [
        r#"class="plain antilia-resizable-columns""#,
        r#"data-antilia-columns="own""#,
        r#"data-dt-resize="stretch""#,
        r#"data-dt-min-width="50""#,
        r#"data-antilia-keep-widths="""#,
        r#"data-antilia-resize-label="Resize column""#,
        r#"data-antilia-move-label="Move the column"#,
        r#"data-antilia-fixed="river""#,
        r#"data-bails-on-action="/cities?e=cities.action""#,
    ] {
        assert!(table.contains(part), "{part} in {table}");
    }
    assert!(!table.contains("data-antilia-widths"), "{table}");
    tester.assert_contains("widgets/modules/columns");
}

#[tokio::test]
async fn the_widths_and_the_order_are_kept_and_the_handlers_hear_of_them() {
    let mut tester = page().await;
    assert_eq!(
        act(&mut tester, "cities", RESIZE_COLUMNS_ACTION, "name:210,river:90").await,
        StatusCode::OK
    );
    tester.assert_updated("told");
    assert_eq!(
        act(&mut tester, "cities", MOVE_COLUMN_ACTION, "1,0").await,
        StatusCode::OK
    );
    tester.assert_updated("cities");
    tester.reload().await;
    let table = written(&tester, "cities");
    assert!(table.contains(r#"data-antilia-widths="name:210,river:90""#), "{table}");
    let at = |id: &str| {
        table
            .find(&format!(r#"{COLUMN_ATTRIBUTE}="{id}""#))
            .expect("the column")
    };
    assert!(at("country") < at("name") && at("name") < at("river"), "{table}");
    tester.assert_contains("resized moved");
}

#[tokio::test]
async fn what_no_module_sends_is_refused() {
    let long = format!("name:{}", "1".repeat(5000));
    for (path, action, value) in [
        ("cities", RESIZE_COLUMNS_ACTION, ""),
        ("cities", RESIZE_COLUMNS_ACTION, "name"),
        ("cities", RESIZE_COLUMNS_ACTION, "name:0"),
        ("cities", RESIZE_COLUMNS_ACTION, "name:10000"),
        ("cities", RESIZE_COLUMNS_ACTION, "nobody:100"),
        ("cities", RESIZE_COLUMNS_ACTION, &long),
        ("cities", MOVE_COLUMN_ACTION, "2,0"),
        ("cities", MOVE_COLUMN_ACTION, "0,3"),
        ("cities", MOVE_COLUMN_ACTION, "0,1"),
        ("cities", MOVE_COLUMN_ACTION, "0"),
        ("locked", RESIZE_COLUMNS_ACTION, "name:100"),
        ("locked", MOVE_COLUMN_ACTION, "1,0"),
    ] {
        let mut tester = page().await;
        assert_eq!(
            act(&mut tester, path, action, value).await,
            StatusCode::BAD_REQUEST,
            "{path} {action} {value}"
        );
    }
}

#[tokio::test]
async fn two_columns_of_one_id_do_not_render() {
    let mut tester = page().await;
    tester.start::<CitiesPage<true>>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

const SHARES: [&[(&str, f64)]; 5] = [
    &[("name", 2.0), ("river", 1.0)],
    &[("nobody", 1.0)],
    &[("name", 0.0)],
    &[("name", f64::NAN)],
    &[("name", 1.0), ("name", 2.0)],
];

struct SharesPage<const GIVEN: usize>;

impl<const GIVEN: usize> Page for SharesPage<GIVEN> {
    type Params = ();
    type State = State;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<State> {
        Ok(State::default())
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(CitiesView {
            cities: ArrangedColumns::new(Cities(|state| &state.cities), COLUMNS, lens!(State => cities))
                .resizable(Resizing::Stretch)
                .proportions(SHARES[GIVEN].iter().copied()),
            locked: ArrangedColumns::new(Cities(|state| &state.locked), COLUMNS, lens!(State => locked))
                .resizable(Resizing::Fit),
            told: Label::new(|state: &State| state.heard.clone()).with_markup_id(),
        })
    }
}

async fn shares<const GIVEN: usize>() -> Tester {
    let texts = Texts::builder().widget_texts(&["en"]).build().expect("the texts read");
    let app = App::builder()
        .mount::<SharesPage<GIVEN>>("/shares")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<SharesPage<GIVEN>>(()).await;
    tester
}

#[tokio::test]
async fn the_shares_of_the_columns_are_written_as_percents() {
    let tester = shares::<0>().await;
    tester.assert_status(StatusCode::OK);
    let table = written(&tester, "cities");
    assert!(
        table.contains(r#"data-antilia-shares="name:50.0000,country:25.0000,river:25.0000""#),
        "{table}"
    );
    assert!(!written(&tester, "locked").contains("data-antilia-shares"));
}

#[tokio::test]
async fn shares_of_no_column_or_no_positive_number_do_not_render() {
    shares::<1>().await.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    shares::<2>().await.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    shares::<3>().await.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    shares::<4>().await.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

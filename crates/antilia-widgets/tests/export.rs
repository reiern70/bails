//! The data table's rows exported as CSV and Excel (#412): those the filter keeps in the table's sort, or those
//! selected, in the columns shown, with the footer, by Ajax or by the link without JavaScript.

use std::io::Read;
use std::sync::LazyLock;

use antilia_widgets::WidgetTextsExt;
use antilia_widgets::fields;
use antilia_widgets::table::{
    ACTION_EVENT, AntiliaTable, Column, Export, ExportValue, Footer, Reading, SELECT_ACTION, SELECT_ALL_ACTION,
    SHOW_COLUMNS_ACTION, Selection, TableData, TableState,
};
use bails::data::MemoryCrud;
use bails::{App, Component, DataPage, InState, Keyed, Loaded, Mode, PageContext, Result, Texts, lens, template};
use bails_test::{StatusCode, Tester};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Person {
    id: u64,
    name: String,
    city: String,
    born: Option<String>,
    score: f64,
    tags: Vec<String>,
}

impl Keyed for Person {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

static PEOPLE: LazyLock<MemoryCrud<Person>> = LazyLock::new(|| {
    let person = |name: &str, city: &str, born: Option<&str>, score: f64, tags: &[&str]| Person {
        name: name.into(),
        city: city.into(),
        born: born.map(Into::into),
        score,
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        ..Person::default()
    };
    MemoryCrud::builder(|person: &mut Person, id| person.id = id)
        .filter(|person: &Person, name: &String| person.name.contains(name.as_str()))
        .sort("name", |a: &Person, b: &Person| a.name.cmp(&b.name))
        .record(person("Ana", "Lima", Some("1957-10-17"), 7.5, &["x", "y"]))
        .record(person("Ben", "Oslo", None, -2.0, &[]))
        .record(person("=Cid", "Rome", Some("1890-01-01"), 10.0, &[]))
        .build()
});

struct PeopleFooter;

impl Footer<String> for PeopleFooter {
    async fn footer(&self, _filter: &String, count: u64, _cx: &PageContext<'_>) -> Result<Value> {
        Ok(json!({ "people": format!("{count} people") }))
    }
}

/// The day of `born`, `1957-10-17`.
fn day(born: &str) -> Option<ExportValue> {
    let mut parts = born.splitn(3, '-');
    Some(ExportValue::Date {
        year: parts.next()?.parse().ok()?,
        month: parts.next()?.parse().ok()?,
        day: parts.next()?.parse().ok()?,
    })
}

#[template("templates/exported.html")]
struct ExportedView;

#[derive(Serialize, Deserialize)]
struct Shown {
    people: TableState<String>,
}

struct Data {
    people: TableData<Person>,
}

type View = Loaded<Shown, Data>;

/// A page of the people, exported as CSV and Excel, `MOST` rows at most.
struct ExportedPage<const MOST: u64>;

impl<const MOST: u64> DataPage for ExportedPage<MOST> {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: TableState::default(),
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        Ok(Data {
            people: Reading::new()
                .sortable(["name"])
                .load_with_footer(&*PEOPLE, &shown.people, &PeopleFooter, cx)
                .await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
            .columns(exported_view::People {
                number: Column::new(fields!(Person: id)).header("number").not_exported(),
                name: Column::new(fields!(Person: name))
                    .header("name")
                    .sortable("name")
                    .footer_export("people"),
                city: Column::new(fields!(Person: city)).header("city").hidden(),
                born: Column::new(fields!(Person: born))
                    .header("born")
                    .export(|person: &Person| person.born.as_deref().and_then(day)),
                score: Column::new(fields!(Person: score)).header("score").export_format("0.0"),
                tags: Column::new(fields!(Person: tags)).header("tags"),
            })
            .selection(Selection::Many)
            .column_chooser()
            .export(
                Export::csv(PEOPLE.clone())
                    .file_name("people.csv")
                    .with_footer()
                    .most(MOST),
            )
            .export(
                Export::xlsx(PEOPLE.clone())
                    .file_name("people.xlsx")
                    .with_footer()
                    .most(MOST),
            );
        Box::new(ExportedView { people: table })
    }
}

type AllPage = ExportedPage<100>;

/// The page of an export of one row at most, whose filter keeps Ana alone, with Cid, Ana and a person who is gone
/// selected.
struct SelectedPage;

impl DataPage for SelectedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        let mut people = TableState::new("Ana".to_owned());
        for id in [3, 99, 1] {
            people.select(&id);
        }
        Ok(Shown { people })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        ExportedPage::<1>::load(shown, cx).await
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        ExportedPage::<1>::build(page)
    }
}

/// The page of an Excel export with a title and a caption, whose filter keeps the names with an `n`.
struct CaptionedPage;

impl DataPage for CaptionedPage {
    type Params = ();
    type State = Shown;
    type Data = Data;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: TableState::new("n".to_owned()),
        })
    }

    async fn load(shown: &Shown, cx: &PageContext<'_>) -> Result<Data> {
        AllPage::load(shown, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let table = AntiliaTable::new(InState(lens!(Shown => people)), |page: &View| &page.data().people)
            .columns(exported_view::People {
                number: Column::new(fields!(Person: id)).header("number"),
                name: Column::new(fields!(Person: name)).header("name"),
                city: Column::new(fields!(Person: city)).header("city"),
                born: Column::new(fields!(Person: born)).header("born"),
                score: Column::new(fields!(Person: score)).header("score"),
                tags: Column::new(fields!(Person: tags)).header("tags"),
            })
            .export(
                Export::xlsx(PEOPLE.clone())
                    .title(|filter, cx| Ok(format!("{}: {filter}", cx.text("name")?)))
                    .caption(|filter, _| {
                        Ok(vec![
                            "=People".to_owned(),
                            String::new(),
                            format!("Names with {filter}"),
                        ])
                    }),
            );
        Box::new(ExportedView { people: table })
    }
}

const TEXTS: &str = "
name = Name
number = Number
city = City
born = Born
score = Score
tags = Tags
";

fn tester() -> Tester {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<AllPage>("/people")
        .mount::<ExportedPage<2>>("/two")
        .mount::<SelectedPage>("/selected")
        .mount::<CaptionedPage>("/captioned")
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Tester::new(app)
}

fn select<'a>(html: &'a Html, selector: &str) -> Vec<scraper::ElementRef<'a>> {
    html.select(&Selector::parse(selector).expect("a selector")).collect()
}

async fn act(tester: &mut Tester, fields: &[(&str, &str)]) {
    tester.fire_with("people", ACTION_EVENT, fields).await;
    tester.assert_status(StatusCode::OK);
}

/// The file the export of `format`, `csv` or `xlsx`, downloads by Ajax.
async fn export(tester: &mut Tester, format: &str) -> (Option<String>, Option<String>, Vec<u8>) {
    act(tester, &[("action", &format!("_antilia-export-{format}"))]).await;
    let file = tester.downloaded().expect("the export downloads its file");
    assert_eq!(file.status(), StatusCode::OK);
    (
        file.file_name(),
        file.content_type().map(str::to_owned),
        file.bytes().to_vec(),
    )
}

async fn csv(tester: &mut Tester) -> String {
    let (name, content_type, bytes) = export(tester, "csv").await;
    assert_eq!(name.as_deref(), Some("people.csv"));
    assert_eq!(content_type.as_deref(), Some("text/csv; charset=utf-8"));
    String::from_utf8(bytes).expect("a CSV file in UTF-8")
}

/// The files of the Excel workbook `bytes` that a test reads.
fn unzipped(bytes: &[u8]) -> (String, String, String, String) {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("an Excel workbook is a zip");
    let mut read = |name: &str| {
        let mut text = String::new();
        archive
            .by_name(name)
            .unwrap_or_else(|error| panic!("the workbook holds {name}: {error}"))
            .read_to_string(&mut text)
            .expect("an XML file");
        text
    };
    (
        read("xl/workbook.xml"),
        read("xl/worksheets/sheet1.xml"),
        read("xl/sharedStrings.xml"),
        read("xl/styles.xml"),
    )
}

#[tokio::test]
async fn the_navigation_links_its_exports() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;

    let html = Html::parse_document(tester.html());
    for (format, label) in [("csv", "Export to CSV"), ("xlsx", "Export to Excel")] {
        let links = select(
            &html,
            &format!("#bails-people .ant-data-table-actions a.ant-data-table-action.ant-data-table-export-{format}"),
        );
        assert_eq!(links.len(), 1, "{format}");
        let link = links[0];
        assert_eq!(
            link.attr("data-dt-action"),
            Some(format!("_antilia-export-{format}").as_str())
        );
        assert_eq!(link.attr("title"), Some(label));
        assert_eq!(link.attr("aria-label"), Some(label));
        assert_eq!(link.attr("role"), Some("button"));
        assert!(link.attr("href").is_some_and(|href| !href.is_empty()), "{format}");
        assert_eq!(select(&html, &format!("a.ant-data-table-export-{format} svg")).len(), 1);
    }
}

#[tokio::test]
async fn a_csv_holds_every_row_in_the_columns_shown_with_the_footer() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;

    assert_eq!(
        csv(&mut tester).await,
        "\"Name\",\"Born\",\"Score\",\"Tags\"\r\n\
         \"Ana\",\"1957-10-17\",\"7.5\",\"x, y\"\r\n\
         \"Ben\",\"\",\"-2\",\"\"\r\n\
         \"'=Cid\",\"1890-01-01\",\"10\",\"\"\r\n\
         \"3 people\",\"\",\"\",\"\"\r\n"
    );
}

#[tokio::test]
async fn a_csv_follows_the_sort_and_the_columns_shown() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;
    act(&mut tester, &[("action", "_bails-sort:name")]).await;
    act(&mut tester, &[("action", "_bails-sort:name")]).await;
    act(
        &mut tester,
        &[("action", SHOW_COLUMNS_ACTION), ("value", "city,born,score,tags")],
    )
    .await;

    let html = Html::parse_document(tester.html());
    let shown: Vec<String> = select(&html, "#bails-people tr[data-key] > td:nth-child(3)")
        .iter()
        .map(|td| td.text().collect::<String>())
        .collect();
    let text = csv(&mut tester).await;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "\"Name\",\"City\",\"Born\",\"Score\",\"Tags\"");
    let names: Vec<String> = lines[1..4]
        .iter()
        .map(|line| {
            line.split(',')
                .next()
                .unwrap_or_default()
                .trim_matches('"')
                .replace('\'', "")
        })
        .collect();
    assert_eq!(names, shown);
    assert_eq!(names, ["Ben", "Ana", "=Cid"], "sorted down");
    assert!(lines[1..4].iter().any(|line| line.starts_with("\"Ben\",\"Oslo\",")));
}

#[tokio::test]
async fn the_rows_selected_are_exported_alone_without_the_footer() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;
    act(&mut tester, &[("action", SELECT_ACTION), ("key", "2")]).await;

    assert_eq!(
        csv(&mut tester).await,
        "\"Name\",\"Born\",\"Score\",\"Tags\"\r\n\"Ben\",\"\",\"-2\",\"\"\r\n"
    );
}

#[tokio::test]
async fn rows_selected_that_the_filter_or_the_limit_leaves_out_are_exported_as_they_were_selected() {
    let mut tester = tester();
    tester.start::<SelectedPage>(()).await;

    assert_eq!(
        csv(&mut tester).await,
        "\"Name\",\"Born\",\"Score\",\"Tags\"\r\n\
         \"'=Cid\",\"1890-01-01\",\"10\",\"\"\r\n\
         \"Ana\",\"1957-10-17\",\"7.5\",\"x, y\"\r\n"
    );
    let (_, _, bytes) = export(&mut tester, "xlsx").await;
    let (_, sheet, strings, _) = unzipped(&bytes);
    assert_eq!(sheet.matches("<row ").count(), 3, "{sheet}");
    assert!(strings.contains("=Cid"), "{strings}");
}

/// The label of the link of the CSV export.
fn csv_label(tester: &Tester) -> String {
    let html = Html::parse_document(tester.html());
    let link = select(&html, "a.ant-data-table-export-csv")[0];
    assert_eq!(link.attr("title"), link.attr("aria-label"));
    link.attr("title").unwrap_or_default().to_owned()
}

#[tokio::test]
async fn the_link_says_that_its_file_leaves_rows_out() {
    let mut tester = tester();
    tester.start::<ExportedPage<2>>(()).await;
    let limited = "Export to CSV (only the first 2 rows)";
    assert_eq!(csv_label(&tester), limited);

    act(&mut tester, &[("action", SELECT_ACTION), ("key", "2")]).await;
    assert_eq!(csv_label(&tester), "Export to CSV", "the row selected is exported");

    act(&mut tester, &[("action", SELECT_ALL_ACTION)]).await;
    assert_eq!(csv_label(&tester), limited, "every row is selected");
}

#[tokio::test]
async fn an_export_of_more_rows_than_its_most_leaves_them_out_with_the_footer() {
    let mut tester = tester();
    tester.start::<ExportedPage<2>>(()).await;

    let text = csv(&mut tester).await;
    assert_eq!(text.lines().count(), 3, "{text}");
    assert!(!text.contains("people"));
}

#[tokio::test]
async fn an_excel_workbook_types_its_cells_with_a_header_frozen_and_filtering() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;

    let (name, content_type, bytes) = export(&mut tester, "xlsx").await;
    assert_eq!(name.as_deref(), Some("people.xlsx"));
    assert_eq!(
        content_type.as_deref(),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    let (workbook, sheet, strings, styles) = unzipped(&bytes);
    assert!(workbook.contains("name=\"people\""), "{workbook}");
    assert!(sheet.contains("ySplit=\"1\""), "the header is frozen: {sheet}");
    assert!(sheet.contains("<autoFilter ref=\"A1:D4\"/>"), "{sheet}");
    assert!(sheet.contains("<row r=\"5\""), "the footer is the fifth row: {sheet}");
    assert!(!sheet.contains("<f>"), "no formula: {sheet}");
    assert!(sheet.contains("<v>7.5</v>") && sheet.contains("<v>-2</v>"), "{sheet}");
    // 1957-10-17 is day 21110 of Excel's calendar.
    assert!(sheet.contains("<v>21110</v>"), "{sheet}");
    for text in [
        "Name",
        "Born",
        "Score",
        "Tags",
        "Ana",
        "=Cid",
        "1890-01-01",
        "x, y",
        "3 people",
    ] {
        assert!(strings.contains(&format!(">{text}<")), "{text}: {strings}");
    }
    assert!(!strings.contains("'=Cid"), "a text is never escaped in Excel");
    assert!(styles.contains("formatCode=\"0.0\""), "{styles}");
    assert!(styles.contains("<b/>"), "the header and the footer are bold: {styles}");
}

#[tokio::test]
async fn a_title_names_the_sheet_and_a_caption_goes_above_the_header() {
    let mut tester = tester();
    tester.start::<CaptionedPage>(()).await;

    let (_, _, bytes) = export(&mut tester, "xlsx").await;
    let (workbook, sheet, strings, _) = unzipped(&bytes);
    assert!(workbook.contains("name=\"Name  n\""), "{workbook}");
    for text in ["=People", "Names with n"] {
        assert!(strings.contains(&format!(">{text}<")), "{text}: {strings}");
    }
    assert!(!sheet.contains("<f>"), "no formula: {sheet}");
    assert!(sheet.contains("<c r=\"A1\" s="), "the first line has a format: {sheet}");
    assert!(sheet.contains("<c r=\"A3\" t="), "the other lines have none: {sheet}");
    assert!(!sheet.contains("r=\"A2\"") && !sheet.contains("r=\"A4\""), "{sheet}");
    assert!(sheet.contains("ySplit=\"5\""), "the header is frozen: {sheet}");
    assert!(sheet.contains("<autoFilter ref=\"A5:F7\"/>"), "{sheet}");
}

#[tokio::test]
async fn without_javascript_the_link_downloads_the_file() {
    let mut tester = tester();
    tester.set_javascript(false);
    tester.start::<AllPage>(()).await;

    let html = Html::parse_document(tester.html());
    let href = select(&html, "a.ant-data-table-export-csv")[0]
        .attr("href")
        .expect("the export's link")
        .to_owned();
    tester.get(&href).await;
    let file = tester.downloaded().expect("the link's answer is the file");
    assert_eq!(file.file_name().as_deref(), Some("people.csv"));
    assert!(file.text().ends_with("\"3 people\",\"\",\"\",\"\"\r\n"));
}

#[tokio::test]
async fn a_table_without_the_export_refuses_its_action() {
    let mut tester = tester();
    tester.start::<AllPage>(()).await;
    tester
        .fire_with("people", ACTION_EVENT, &[("action", "_antilia-export-pdf")])
        .await;
    tester.assert_status(StatusCode::NOT_FOUND);
}

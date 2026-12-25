//! A thousand people in the data table of Advanced Widgets (#62), rendered on the server (#229): the page's `load`
//! reads the rows the table shows, a page at a time, and the server writes them with the table's headers and
//! navigation, from the page's HTML and the columns the code gives it.
//!
//! The headers of the name and the city sort the rows, up and then down; the buttons of the navigation turn the pages;
//! the form keeps the people whose name or city holds what the user typed; the rows' check boxes select them, kept in
//! the page's state; a row's button greets its person. The footer tells how many people the search keeps. The export
//! downloads the people the search keeps as a spreadsheet without leaving the page (#179), and says how it went.
//!
//! The same people are at `/table` too, rendered on the server by Bails' own data table (#32), without a script of
//! their own: [`server`].
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with those of the widgets and of Bails' table,
//! in the language the browser's `Accept-Language` chooses (#224): the pages', the columns' headers, the footer, the
//! greeting and what the export says. The people's names and cities are data, as a database would hold them, and so is
//! the CSV the export writes. The link to the other table ends its sentence, as a text holds no link yet (#263).
//!
//! `main.rs` serves the application on Axum, and `tests/people.rs` and `tests/table.rs` drive it with the tester.

use std::sync::LazyLock;

use antilia_widgets::table::{self, AntiliaTable, Column, Footer, Reading, Selection, TableData, TableState};
use antilia_widgets::{WidgetTextsExt, WidgetsExt, fields};
use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::form::FormTextsExt;
use bails::table::TableTextsExt;
use bails::{
    Answer, App, AppBuilder, Args, Button, Component, ComponentExt, ComponentPath, DataPage, Download, EventContext,
    Form, Handle, InState, Keyed, Label, Link, Loaded, Mode, PageContext, ResourceName, Result, Text, TextField, Texts,
    current, lens, template, text_key,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

const PEOPLE_TABLE: Handle = Handle::new();
const GREETED: Handle = Handle::new();
const SELECTED: Handle = Handle::new();
const EXPORTED: Handle = Handle::new();

pub mod server;

#[template("page.html")]
struct PageView;

/// How many people there are.
pub const COUNT: u32 = 1000;

/// The resource of the people as a spreadsheet, for what has it and what asks for it.
const CSV: ResourceName = ResourceName::new("csv");

const FIRST_NAMES: [&str; 20] = [
    "Ada",
    "Alan",
    "Barbara",
    "Claude",
    "Donald",
    "Edsger",
    "Frances",
    "Grace",
    "Hedy",
    "Ivan",
    "John",
    "Karen",
    "Leslie",
    "Margaret",
    "Niklaus",
    "Ole",
    "Radia",
    "Shafi",
    "Tim",
    "Whitfield",
];

const LAST_NAMES: [&str; 23] = [
    "Allen",
    "Backus",
    "Cerf",
    "Dijkstra",
    "Engelbart",
    "Floyd",
    "Goldberg",
    "Hamilton",
    "Iverson",
    "Jones",
    "Kay",
    "Liskov",
    "McCarthy",
    "Naur",
    "Perlman",
    "Quinlan",
    "Ritchie",
    "Stroustrup",
    "Thompson",
    "Ullman",
    "Van Rossum",
    "Wirth",
    "Yao",
];

const CITIES: [&str; 11] = [
    "Amsterdam",
    "Berlin",
    "Buenos Aires",
    "Cairo",
    "Lima",
    "Lisbon",
    "Madrid",
    "Montreal",
    "Panama",
    "Paris",
    "Tokyo",
];

/// A person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// The person's number, from 1 to [`COUNT`].
    pub id: u32,
    /// The person's name.
    pub name: String,
    /// The city the person lives in.
    pub city: String,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// Person `id`, of the thousand: their first name, last name and city repeat in cycles of different lengths, so the
/// order of their names and of their cities is not that of their numbers.
pub fn person(id: u32) -> Person {
    let at = |cycle: usize, step: u32| usize::try_from(id * step).expect("a thousand people fit") % cycle;
    Person {
        id,
        name: format!(
            "{} {}",
            FIRST_NAMES[at(FIRST_NAMES.len(), 1)],
            LAST_NAMES[at(LAST_NAMES.len(), 7)]
        ),
        city: CITIES[at(CITIES.len(), 3)].to_owned(),
    }
}

/// The thousand people, as a database would hold them.
static PEOPLE: LazyLock<Vec<Person>> = LazyLock::new(|| (1..=COUNT).map(person).collect());

/// The people whose name or city holds `search`, whatever its case, by number.
pub fn found(search: &str) -> Vec<Person> {
    let search = search.trim().to_lowercase();
    PEOPLE
        .iter()
        .filter(|person| person.name.to_lowercase().contains(&search) || person.city.to_lowercase().contains(&search))
        .cloned()
        .collect()
}

/// The people of the table: those the search keeps, by name, by city, or else by number.
pub struct Everyone;

impl DataProvider for Everyone {
    type Row = Person;
    type Filter = String;

    async fn count(&self, search: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(u64::try_from(found(search).len()).expect("a thousand fits"))
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Person>> {
        let mut rows = found(query.filter);
        if let Some(Sort { key, order }) = query.sort {
            match key.as_str() {
                "name" => rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id))),
                "city" => rows.sort_by(|a, b| a.city.cmp(&b.city).then(a.id.cmp(&b.id))),
                _ => {}
            }
            if *order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Person>> {
        Ok(PEOPLE.iter().find(|person| person.id == *id).cloned())
    }
}

/// `people` as CSV: a line of headers, then a line for each person.
pub fn csv(people: &[Person]) -> String {
    let mut csv = String::from("number,name,city\n");
    for person in people {
        csv.push_str(&format!(
            "{},{},{}\n",
            person.id,
            csv_field(&person.name),
            csv_field(&person.city)
        ));
    }
    csv
}

/// `value` as a field of CSV: in quotes, with its quotes doubled, when it holds a comma, a quote or a line's end.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// How many people the search keeps, for the table's footer: their number, and the words that say it, `91 people`,
/// in the request's language.
struct Counted;

impl Footer<String> for Counted {
    async fn footer(&self, _search: &String, count: u64, _cx: &PageContext<'_>) -> Result<serde_json::Value> {
        let said = text("footer", &Args::new().with("count", count));
        Ok(serde_json::json!({ "count": count, "said": said }))
    }
}

/// The application's text `key` with `args`, in the language of the request being answered: what the table's footer
/// says, whose context has no texts (#261). The key itself when there is no such text, which the tests' check of the
/// texts rules out.
pub(crate) fn text(key: &str, args: &Args) -> String {
    current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// What the page says of the last person greeted, `name`, or that nobody is yet, in the language of each render.
pub(crate) fn greeted(name: Option<&str>) -> Text {
    match name {
        Some(name) => Text::new(text_key!("hello")).with("name", name),
        None => Text::new(text_key!("nobody-greeted")),
    }
}

/// The text `key` with `args` in the event's language; the key itself when there is no such text.
fn told(cx: &EventContext<'_>, key: &str, args: &Args) -> String {
    cx.text_with(key, args).unwrap_or_else(|_| key.to_owned())
}

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Directory {
    /// What the table shows: its page, its order, its search and the selected people.
    pub people: TableState<String>,
    /// What the user typed into the search's field.
    pub search: String,
    /// The name of the last person greeted.
    pub greeted: Option<String>,
    /// How the last export went.
    pub exported: Option<String>,
}

/// What the page reads for each request: the people the table shows.
pub struct Shown {
    /// The people of the page shown, how many the search keeps, and the footer.
    pub people: TableData<Person>,
}

type View = Loaded<Directory, Shown>;

fn reading() -> Reading {
    Reading::new().sortable(["name", "city"])
}

/// The page, at `/`.
pub struct PeoplePage;

impl DataPage for PeoplePage {
    type Params = ();
    type State = Directory;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Directory> {
        Ok(Directory::default())
    }

    async fn load(directory: &Directory, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: reading()
                .load_with_footer(&Everyone, &directory.people, &Counted, cx)
                .await?,
        })
    }

    async fn load_for_event(
        directory: &Directory,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<Shown>> {
        // The search, beside the table, sets its filter and reads no rows.
        if target.segments().next() == Some("search") {
            return Ok(Some(Shown {
                people: TableData::default(),
            }));
        }
        let people = reading()
            .load_for_event(&Everyone, &directory.people, "people", target, cx)
            .await?;
        Ok(people.map(|people| Shown { people }))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let export = Handle::new();
        Box::new(PageView {
            site_bar: SiteBar::new(),
            // The search keeps the people it finds, from the first page, whether the button sent it or the Enter
            // key; the table loads its rows again.
            search: Form::new(page_view::Search {
                text: TextField::new(InState(lens!(Directory => search))),
                find: Button::new(|_page: &mut View, _cx| {}),
            })
            .on_submit(|page: &mut View, cx| {
                let search = page.search.trim().to_owned();
                page.people.set_filter(search);
                table::reload(cx, &PEOPLE_TABLE);
            }),
            people: AntiliaTable::new(InState(lens!(Directory => people)), |page: &View| &page.data().people)
                .columns(page_view::People {
                    name: Column::new(fields!(Person: name)).sortable("name"),
                    city: Column::new(fields!(Person: city)).sortable("city"),
                    id: Column::new(fields!(Person: id)).header("number"),
                    greet: Column::new(fields!(Person: name)).header("actions"),
                })
                .selection(Selection::Many)
                .action("greet", |page: &mut View, person: &Person, cx| {
                    page.greeted = Some(person.name.clone());
                    cx.add(&GREETED);
                })
                .handle(PEOPLE_TABLE),
            greeted: Label::new(|page: &View| greeted(page.greeted.as_deref())).handle(GREETED),
            count: Link::new(|_page: &mut View, cx| cx.add(&SELECTED)),
            selected: Label::new(|page: &View| page.people.selected().len()).handle(SELECTED),
            // The people the search keeps, as a spreadsheet the browser saves without leaving the page (#179).
            export: Link::new(move |_page: &mut View, cx| {
                cx.download(Download::resource(&export, CSV))
                    .expect("the export has its resource");
            })
            .handle(export)
            .with_resource(CSV, |_params, page: &mut View, _cx| {
                let people = found(page.people.filter());
                Ok(Answer::bytes("text/csv; charset=utf-8", csv(&people)).download("people.csv"))
            })
            .on_downloaded(|page: &mut View, cx| {
                let count = found(page.people.filter()).len();
                let args = Args::new().with("count", count).with("file", "people.csv");
                page.exported = Some(told(cx, "exported", &args));
                cx.add(&EXPORTED);
            })
            .on_download_failed(|page: &mut View, cx, failure| {
                let args = Args::new().with("reason", failure.text().to_owned());
                page.exported = Some(told(cx, "export-failed", &args));
                cx.add(&EXPORTED);
            }),
            exported: Label::new(|page: &View| page.exported.clone().unwrap_or_default()).handle(EXPORTED),
        })
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the people at `/`, in Advanced Widgets' table, and at `/table`, in Bails' own;
/// the widgets' scripts and style sheets; and the texts of the widgets and of Bails' table with the pages'.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// The application's texts, in English, Spanish, French and German, English being the default: the tables' headers,
/// buttons and filter, what the pages say, the pages' own, and those of the widgets and of Bails' table.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .add_template("table", "en", include_str!("../texts/en/table.ftl"))
        .add_template("table", "es", include_str!("../texts/es/table.ftl"))
        .add_template("table", "fr", include_str!("../texts/fr/table.ftl"))
        .add_template("table", "de", include_str!("../texts/de/table.ftl"))
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .table_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the people's texts read")
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<PeoplePage>("/")
        .mount::<server::TablePage>("/table")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .texts(texts())
        .mode(mode)
}

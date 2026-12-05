//! The same thousand people, rendered on the server (#32): Bails' own [`DataTable`] writes the rows of the page shown
//! into the page, with the navigation, the headers that sort them by name or city, and a filter row whose field keeps
//! the people whose name or city holds what the user typed. Each row has a link that greets its person.
//!
//! No script draws the table: with the JavaScript client, its links and the filter's buttons update the table alone
//! by Ajax; without it, they work by `POST`, and the browser loads the page's new version. Only the page shown is
//! read, for each request, by the same provider as the browser's table at `/`, [`Everyone`].

use antilia_widgets::Widget;
use bails::table::{DataTable, LinkColumn, PropertyColumn, TableRows, TableState, TextFilter, Toolbar};
use bails::{
    Component, DataPage, Head, InState, Label, Loaded, Markup, PageContext, RenderContext, Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::{Everyone, Person};

#[template("table.html")]
struct TableView;

/// How many people a page of the table shows.
pub const PER_PAGE: u64 = 20;

/// What the page keeps between requests: never its rows.
#[derive(Default, Serialize, Deserialize)]
pub struct Listing {
    /// What the table shows: its page, its order and its filter, the text a name or city holds.
    pub people: TableState<String>,
    /// The name of the last person greeted.
    pub greeted: Option<String>,
}

/// What the page reads for each request: the people of the page the table shows.
pub struct Shown {
    /// The people of the page shown, and how many the filter keeps.
    pub people: TableRows<Person>,
}

type View = Loaded<Listing, Shown>;

/// The page, at `/table`.
pub struct TablePage;

impl DataPage for TablePage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing::default())
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            people: TableRows::load(&Everyone, &listing.people, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let people = DataTable::new(InState(lens!(Listing => people)), |page: &View| &page.data().people)
            .column(
                PropertyColumn::new("name", lens!(Person => name))
                    .sortable("name")
                    .filter(TextFilter::new(InState(lens!(Listing => people.filter))).label("search")),
            )
            .column(PropertyColumn::new("city", lens!(Person => city)).sortable("city"))
            .column(PropertyColumn::new("number", |person: &Person| person.id).class("number"))
            .column(
                LinkColumn::new("greet", |page: &mut View, person: &Person, cx| {
                    page.greeted = Some(person.name.clone());
                    cx.add("greeted");
                })
                .header("actions")
                .text("greet")
                .filter_buttons(),
            )
            .top_toolbars([Toolbar::Navigation, Toolbar::Headers, Toolbar::Filters])
            .bottom_toolbars([Toolbar::NoRecords, Toolbar::Navigation]);
        Box::new(TableView {
            look: Look,
            form: bails::Form::new(table_view::Form { people }),
            greeted: Label::new(|page: &View| match &page.greeted {
                Some(name) => format!("Hello, {name}!"),
                None => "Nobody greeted yet.".to_owned(),
            }),
        })
    }
}

/// Asks for the style sheets of Advanced Widgets' data table, whose classes Bails' table writes, and of their looks;
/// it writes nothing.
struct Look;

impl<S> Component<S> for Look {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in <antilia_widgets::table::DataTable as Widget>::styles() {
            head.style(style.url());
        }
        Ok(())
    }
}

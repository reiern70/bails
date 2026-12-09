//! Master and Detail, `/master-detail`: the countries the users live in, on the data table of templates, and the users
//! of the country selected there, or all of them, in Bails' own table.

use antilia_widgets::Dropdown;
use antilia_widgets::fields;
use antilia_widgets::table::{AntiliaTable, Column, Reading, Selection, TableData, TableState};
use bails::data::{DataProvider, Query};
use bails::table::{DataTable, PropertyColumn, TableRows, Toolbar};
use bails::{
    Args, Component, ComponentExt, Container, DataPage, EventContext, Form, InState, Keyed, Label, Loaded, PageContext,
    Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::lists::TableStyles;
use crate::names;
use crate::users::{User, UserRecords};

#[template("master_detail.html")]
struct MasterDetailView;

/// The rows a page of either table shows.
const PER_PAGE: u64 = 10;

/// The widths of the tables: the page's, or their content's.
const WIDTHS: [&str; 2] = ["parent", "content"];

/// The places of the tables: one under the other, or side by side.
const LAYOUTS: [&str; 2] = ["stacked", "sideBySide"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MasterDetail {
    pub frame: Frame,
    pub countries: TableState,
    /// The users' table, whose filter is the code of the country chosen, empty for all.
    pub users: bails::table::TableState<String>,
    pub width: String,
    pub layout: String,
}

/// A country the users live in, with how many of them do and whether it is the one chosen.
#[derive(Clone, Debug, Serialize)]
pub struct Country {
    pub code: String,
    pub name: String,
    pub users: usize,
    pub chosen: bool,
    /// What the action that shows its users says to those who hear it.
    pub show: String,
}

impl Keyed for Country {
    type Key = String;

    fn key(&self) -> String {
        self.code.clone()
    }
}

/// A user of the country chosen, with their place among them.
#[derive(Clone, Debug)]
pub struct Resident {
    pub number: u64,
    pub user: User,
}

impl Keyed for Resident {
    type Key = u32;

    fn key(&self) -> u32 {
        self.user.id
    }
}

pub struct Shown {
    pub countries: TableData<Country>,
    pub users: TableRows<Resident>,
}

type View = Loaded<MasterDetail, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The countries the users live in, by name in the language of the page, `chosen` marked.
struct Countries {
    chosen: String,
}

impl Countries {
    fn all(&self) -> Vec<Country> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for user in UserRecords::shared().found("", None) {
            match counts.iter_mut().find(|(code, _)| *code == user.country) {
                Some((_, count)) => *count += 1,
                None => counts.push((user.country, 1)),
            }
        }
        let mut countries: Vec<Country> = counts
            .into_iter()
            .map(|(code, users)| {
                let name = names::country(&code);
                Country {
                    show: text_with("master-detail-show-users", &Args::new().with("country", name.clone())),
                    chosen: code == self.chosen,
                    name,
                    code,
                    users,
                }
            })
            .collect();
        countries.sort_by_cached_key(|country| (names::fold(&country.name), country.name.clone()));
        countries
    }
}

impl DataProvider for Countries {
    type Row = Country;
    type Filter = ();

    async fn count(&self, _filter: &(), _cx: &PageContext<'_>) -> Result<u64> {
        Ok(self.all().len() as u64)
    }

    async fn rows(&self, query: &Query<'_, ()>, _cx: &PageContext<'_>) -> Result<Vec<Country>> {
        Ok(query.slice(&self.all()).to_vec())
    }

    async fn row(&self, code: &String, _cx: &PageContext<'_>) -> Result<Option<Country>> {
        Ok(self.all().into_iter().find(|country| country.code == *code))
    }
}

/// The users of the country the filter names, of every country when it names none, numbered.
struct Residents;

impl Residents {
    fn of(country: &str, sort: Option<&bails::data::Sort>) -> Vec<User> {
        let mut users = UserRecords::shared().found("", sort);
        if !country.is_empty() {
            users.retain(|user| user.country == country);
        }
        users
    }
}

impl DataProvider for Residents {
    type Row = Resident;
    type Filter = String;

    async fn count(&self, country: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(Self::of(country, None).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<Resident>> {
        let users = Self::of(query.filter, query.sort);
        Ok(query
            .slice(&users)
            .iter()
            .cloned()
            .zip(query.first + 1..)
            .map(|(user, number)| Resident { number, user })
            .collect())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<Resident>> {
        Ok(UserRecords::shared().read(*id).map(|versioned| Resident {
            number: 0,
            user: versioned.record,
        }))
    }
}

impl MasterDetail {
    /// Shows the users of the country selected, or all of them when none is.
    fn selected(&mut self, cx: &mut EventContext<'_>) {
        let chosen = self.countries.selected().first().cloned().unwrap_or_default();
        self.users.set_filter(chosen);
        cx.add("tables");
    }

    /// Selects `country`, or none when it was the one selected: the choice of a browser without JavaScript, whose
    /// table selects no row.
    fn choose(&mut self, country: &Country, cx: &mut EventContext<'_>) {
        self.countries.clear_selection();
        if !country.chosen {
            self.countries.select(&country.code);
        }
        self.selected(cx);
    }
}

/// The title of the users' table: all of them, or those of the country chosen.
fn users_title(page: &View) -> String {
    let chosen = page.users.filter();
    if chosen.is_empty() {
        text("master-detail-users-all")
    } else {
        text_with(
            "master-detail-users-of",
            &Args::new().with("country", names::country(chosen)),
        )
    }
}

/// The Master and Detail page.
pub struct MasterDetailPage;

impl DataPage for MasterDetailPage {
    type Params = ();
    type State = MasterDetail;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<MasterDetail> {
        let mut users = bails::table::TableState::default();
        users.sort_by("first_name");
        Ok(MasterDetail {
            frame: Frame::of(cx),
            users,
            width: WIDTHS[0].to_owned(),
            layout: LAYOUTS[0].to_owned(),
            ..MasterDetail::default()
        })
    }

    async fn load(page: &MasterDetail, cx: &PageContext<'_>) -> Result<Shown> {
        let countries = Countries {
            chosen: page.users.filter().clone(),
        };
        Ok(Shown {
            countries: Reading::new()
                .per_page(PER_PAGE)
                .load(&countries, &page.countries, cx)
                .await?,
            users: TableRows::load(&Residents, &page.users, PER_PAGE, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(MasterDetailView {
            layout: demo(page.frame.notifications, Demo::shown_by("master_detail.rs")),
            options: Form::new(master_detail_view::Options {
                width: choice(lens!(MasterDetail => width), &WIDTHS, "master-detail-width"),
                layout: choice(lens!(MasterDetail => layout), &LAYOUTS, "master-detail-layout"),
            }),
            table_styles: TableStyles,
            tables: Container::new(master_detail_view::Tables {
                countries: AntiliaTable::new(InState(lens!(MasterDetail => countries)), |page: &View| {
                    &page.data().countries
                })
                .columns(master_detail_view::tables::Countries {
                    choose: Column::new(fields!(Country: chosen, show)).header("master-detail-choose"),
                    name: Column::new(fields!(Country: name)).header("master-detail-country"),
                    code: Column::new(fields!(Country: code)).header("master-detail-code"),
                    users: Column::new(fields!(Country: users)).header("master-detail-count"),
                })
                .selection(Selection::One)
                .on_selection(|page: &mut View, cx| page.selected(cx))
                .action("choose", |page: &mut View, country: &Country, cx| {
                    page.choose(country, cx)
                }),
                users_title: Label::new(users_title),
                users: DataTable::new(InState(lens!(MasterDetail => users)), |page: &View| &page.data().users)
                    .column(
                        PropertyColumn::new("number", |row: &Resident| row.number.to_string()).header("grid-number"),
                    )
                    .column(
                        PropertyColumn::new("first_name", |row: &Resident| row.user.first_name.clone())
                            .header("grid-field-first-name")
                            .sortable("first_name"),
                    )
                    .column(
                        PropertyColumn::new("last_name", |row: &Resident| row.user.last_name.clone())
                            .header("grid-field-last-name")
                            .sortable("last_name"),
                    )
                    .column(
                        PropertyColumn::new("born", |row: &Resident| {
                            row.user.born.map(|born| born.to_string()).unwrap_or_default()
                        })
                        .header("grid-born"),
                    )
                    .column(
                        PropertyColumn::new("city", |row: &Resident| row.user.city.clone()).header("grid-field-city"),
                    )
                    .column(
                        PropertyColumn::new("phones", |row: &Resident| {
                            format!("{} / {}", row.user.home_phone, row.user.cell_phone)
                        })
                        .header("grid-phones"),
                    )
                    .top_toolbars([Toolbar::Navigation, Toolbar::Headers])
                    .bottom_toolbars([Toolbar::NoRecords]),
            })
            .append_attribute(
                "class",
                |page: &View| Some(format!("master-detail--{}", page.layout)),
                " ",
            )
            .append_attribute(
                "class",
                |page: &View| Some(format!("master-detail--{}", page.width)),
                " ",
            )
            .with_markup_id(),
        })
    }
}

/// A drop-down of a setting of both tables, `values` named by the texts `<key>-<value>`, which renders them again
/// when changed.
fn choice(
    lens: impl bails::Lens<MasterDetail, Target = String> + 'static,
    values: &'static [&'static str],
    key: &'static str,
) -> impl Component<View> {
    Dropdown::new(InState(lens), move |_: &View| {
        values.iter().map(|value| (*value).to_owned()).collect()
    })
    .renderer((
        |value: &String| value.clone(),
        move |value: &String| text(&format!("{key}-{value}")),
    ))
    .required()
    .on_update("change", |_: &mut View, cx| cx.add("tables"))
}

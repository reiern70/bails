//! Master and Detail, `/master-detail`: the countries the users live in, on the data table of templates, and the users
//! of the country chosen there, or all of them, on the same table with cells of components, as Advanced Widgets' bean
//! table.

use antilia_widgets::Dropdown;
use antilia_widgets::fields;
use antilia_widgets::table::{
    AntiliaTable, BodyHeight, Column, Place, Reading, Resizing, Selection, TableData, TableState,
};
use bails::data::{DataProvider, Query};
use bails::{
    Args, Component, ComponentExt, ComponentPath, Constant, Container, DataPage, EventContext, Form, Handle, InState,
    Keyed, Label, Loaded, PageContext, Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names;
use crate::users::{User, UserRecords};

const USERS: Handle = Handle::new();
const USERS_TITLE: Handle = Handle::new();
const TABLES: Handle = Handle::new();

#[template("master_detail.html")]
struct MasterDetailView;

/// The rows a page of either table shows.
const PER_PAGE: u64 = 10;

/// The height of the bodies of both tables, which scroll under their headers.
const BODY_HEIGHT: BodyHeight = BodyHeight::Pixels(320);

/// How the user resizes the columns of both tables: not, or as [`resizing`] names.
const RESIZING: [&str; 3] = ["none", "fit", "stretch"];

/// The widths of the tables: the page's, or their content's.
const WIDTHS: [&str; 2] = ["parent", "content"];

/// The places of the tables: one under the other, or side by side.
const LAYOUTS: [&str; 2] = ["stacked", "sideBySide"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MasterDetail {
    pub frame: Frame,
    pub countries: TableState,
    /// The users' table, whose filter is the code of the country chosen, empty for all.
    pub users: TableState<String>,
    pub resize: String,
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

#[derive(Default)]
pub struct Shown {
    pub countries: TableData<Country>,
    pub users: TableData<User>,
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

/// The users of the country the filter names, of every country when it names none.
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
    type Row = User;
    type Filter = String;

    async fn count(&self, country: &String, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(Self::of(country, None).len() as u64)
    }

    async fn rows(&self, query: &Query<'_, String>, _cx: &PageContext<'_>) -> Result<Vec<User>> {
        Ok(query.slice(&Self::of(query.filter, query.sort)).to_vec())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<User>> {
        Ok(UserRecords::shared().read(*id).map(|versioned| versioned.record))
    }
}

impl MasterDetail {
    /// Selects `country`, or none when it was the one chosen: what its link does without JavaScript.
    fn choose(&mut self, country: &Country, cx: &mut EventContext<'_>) {
        self.countries.clear_selection();
        if !country.chosen {
            self.countries.select(&country.code);
        }
        self.show_selected(cx);
    }

    /// Shows the users of the country selected, or all of them when none is.
    fn show_selected(&mut self, cx: &mut EventContext<'_>) {
        let chosen = self.countries.selected().first().cloned().unwrap_or_default();
        self.users.set_filter(chosen);
        self.users.set_page(0);
        cx.add(&USERS_TITLE);
        cx.add(&USERS);
    }

    /// Forgets the widths the user gave the columns of both tables, once a setting of theirs changed.
    fn forget_widths(&mut self) {
        self.countries.reset_columns();
        self.users.reset_columns();
    }
}

/// How the user resizes the columns of both tables, by the name `resize` of [`RESIZING`].
fn resizing(resize: &str) -> Option<Resizing> {
    match resize {
        "fit" => Some(Resizing::Fit),
        "stretch" => Some(Resizing::Stretch),
        _ => None,
    }
}

/// A cell of the users' table: a label of what `value` reads from its user, built when the table renders.
fn cell(value: fn(&User) -> String) -> impl Fn(&User) -> Label<Constant<String>> + Send + Sync + 'static {
    move |user: &User| Label::new(Constant(value(user)))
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
        Ok(MasterDetail {
            frame: Frame::of(cx),
            resize: RESIZING[2].to_owned(),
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
            users: Reading::new()
                .per_page(PER_PAGE)
                .load(&Residents, &page.users, cx)
                .await?,
        })
    }

    async fn load_for_event(
        page: &MasterDetail,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<Shown>> {
        let records = Countries {
            chosen: page.users.filter().clone(),
        };
        let countries = Reading::new()
            .per_page(PER_PAGE)
            .load_for_event(&records, &page.countries, "tables:countries", target, cx)
            .await?;
        if let Some(countries) = countries {
            return Ok(Some(Shown {
                countries,
                ..Shown::default()
            }));
        }
        let users = Reading::new()
            .per_page(PER_PAGE)
            .load_for_event(&Residents, &page.users, "tables:users", target, cx)
            .await?;
        Ok(users.map(|users| Shown {
            users,
            ..Shown::default()
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(MasterDetailView {
            layout: demo(page.frame.notifications, Demo::shown_by("master_detail.rs")),
            options: Form::new(master_detail_view::Options {
                resize: choice(lens!(MasterDetail => resize), &RESIZING, "master-detail-resize"),
                width: choice(lens!(MasterDetail => width), &WIDTHS, "master-detail-width"),
                layout: choice(lens!(MasterDetail => layout), &LAYOUTS, "master-detail-layout"),
            }),
            tables: Container::new(master_detail_view::Tables {
                countries: AntiliaTable::new(InState(lens!(MasterDetail => countries)), |page: &View| {
                    &page.data().countries
                })
                .columns(master_detail_view::tables::Countries {
                    name: Column::new(fields!(Country: name, chosen, show)).header("master-detail-country"),
                    code: Column::new(fields!(Country: code)).header("master-detail-code"),
                    users: Column::new(fields!(Country: users)).header("master-detail-count"),
                })
                .selection(Selection::One)
                .on_selection(|page: &mut View, cx| page.show_selected(cx))
                .action("choose", |page: &mut View, country: &Country, cx| {
                    page.choose(country, cx)
                })
                .navigation(Place::Top)
                .body_height(Some(BODY_HEIGHT))
                .resizable_columns(resizing(&page.resize))
                .full_width(page.width == WIDTHS[0]),
                users_title: Label::new(users_title).handle(USERS_TITLE),
                users: AntiliaTable::new(InState(lens!(MasterDetail => users)), |page: &View| &page.data().users)
                    .columns(master_detail_view::tables::Users {
                        number: Column::new(fields!(User: id)).header("grid-number").fixed_width(),
                        first_name: Column::new(fields!(User: first_name))
                            .header("grid-field-first-name")
                            .sortable("first_name"),
                        last_name: Column::new(fields!(User: last_name))
                            .header("grid-field-last-name")
                            .sortable("last_name"),
                        born: Column::new(fields!(User: born)).header("grid-born"),
                        city: Column::new(fields!(User: city)).header("grid-field-city"),
                        phones: Column::new(fields!(User: home_phone, cell_phone)).header("grid-phones"),
                    })
                    .component_cells("first_name", cell(|user| user.first_name.clone()))
                    .component_cells("last_name", cell(|user| user.last_name.clone()))
                    .component_cells(
                        "born",
                        cell(|user| user.born.map(|born| born.to_string()).unwrap_or_default()),
                    )
                    .component_cells("city", cell(|user| user.city.clone()))
                    .component_cells(
                        "phones",
                        cell(|user| format!("{} / {}", user.home_phone, user.cell_phone)),
                    )
                    .navigation(Place::Top)
                    .body_height(Some(BODY_HEIGHT))
                    .resizable_columns(resizing(&page.resize))
                    .full_width(page.width == WIDTHS[0])
                    .handle(USERS),
            })
            .append_attribute(
                "class",
                |page: &View| Some(format!("master-detail--{}", page.layout)),
                " ",
            )
            .handle(TABLES),
        })
    }
}

/// A drop-down of a setting of both tables, `values` named by the texts `<key>-<value>`, which renders them again
/// when changed, forgetting the widths the user gave their columns.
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
    .on_update("change", |page: &mut View, cx| {
        page.forget_widths();
        cx.add(&TABLES);
    })
}

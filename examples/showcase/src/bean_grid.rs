//! The Bean grid, `/bean-dynamic-data-table`: the same users in the same CRUD panel as the JSON grid's (#541), whose
//! cells are components the server renders for each row, the last name a link that edits, the form and the question
//! before a delete in a floating panel over the table or over the page, as its option says.

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState, Fields};
use antilia_widgets::table::{DOWNLOAD, TableData, TableState};
use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, Placement, font_awesome};
use bails::model::Constant;
use bails::{
    Component, ComponentExt, ComponentPath, DataPage, EventContext, Form, Handle, InState, Label, Loaded, PageContext,
    Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};
use crate::grid_options::{self, Settings};
use crate::json_grid::{GridOptions, HeightUnit, JCARD_ACTION, PER_PAGE, checked, search_look};
use crate::tree_grid::FontAwesomeStyle;
use crate::user_details;
use crate::users::{User, UserRecords, UsersFooter};
use crate::users_grid;

const USERS: Handle = Handle::new();
const DETAILS: Handle = Handle::new();

#[template("bean_grid.html")]
struct BeanGridView;

#[template("bean_phones.html")]
struct BeanPhones;

/// The key the grid's columns are kept under, in either store.
pub const COLUMNS_KEY: &str = "bean-grid-users";

/// The longest search, in characters; the server refuses a longer one.
pub(crate) const MAX_SEARCH: usize = 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BeanGrid {
    pub frame: Frame,
    pub users: CrudState<User>,
    #[serde(default)]
    pub options: GridOptions,
    /// Where the form and the question show.
    pub placement: Placement,
    /// The user whose details show below the table.
    pub shown: Option<u32>,
}

pub struct Shown {
    pub users: TableData<User>,
}

type View = Loaded<BeanGrid, Shown>;

impl Settings for BeanGrid {
    const GRID: Handle = USERS;
    const COLUMNS_KEY: &'static str = COLUMNS_KEY;
    const OVERLAYS: &'static [&'static str] = &["users:edit", "users:delete"];

    fn options(&self) -> &GridOptions {
        &self.options
    }

    fn options_mut(&mut self) -> &mut GridOptions {
        &mut self.options
    }

    fn table_mut(&mut self) -> &mut TableState<String> {
        self.users.table_mut()
    }

    fn placement(&self) -> Option<&Placement> {
        Some(&self.placement)
    }

    fn placement_mut(&mut self) -> Option<&mut Placement> {
        Some(&mut self.placement)
    }
}

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The Bean grid's page.
pub struct BeanGridPage;

impl DataPage for BeanGridPage {
    type Params = ();
    type State = BeanGrid;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<BeanGrid> {
        let mut grid = BeanGrid {
            frame: Frame::of(cx),
            placement: Placement::Page,
            ..BeanGrid::default()
        };
        grid_options::restore(&mut grid, cx);
        Ok(grid)
    }

    async fn load(grid: &BeanGrid, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: grid
                .options
                .reading()
                .load_with_footer(&UserRecords::shared(), grid.users.table(), &UsersFooter, cx)
                .await?,
        })
    }

    async fn load_for_event(grid: &BeanGrid, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Shown>> {
        let users = grid.options.rows_for_event(&grid.users, "users", target, cx).await?;
        Ok(users.map(|users| Shown { users }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let options = page.options;
        let share = move |value: f64| options.share(value);
        let mut users = Crud::new(
            UserRecords::shared(),
            InState(lens!(BeanGrid => users)),
            |page: &View| &page.data().users,
        )
        .rows_per_page(PER_PAGE)
        .floating(|page: &View| page.placement)
        .with_children(bean_grid_view::Users {
            columns: Columns::new(bean_grid_view::users::Columns {
                number: users_grid::number(share(0.4)),
                id: users_grid::id(share(0.5)),
                first_name: users_grid::first_name(share(1.1)),
                last_name: users_grid::last_name(share(1.1)),
                born: users_grid::born(share(0.9)),
                address: users_grid::address(share(2.0)),
                phones: users_grid::phones(share(2.4)),
                progress: users_grid::progress_filled(share(1.3)).progress_bar(),
                home_phone: users_grid::home_phone(share(1.1)),
                cell_phone: users_grid::cell_phone(share(1.1)),
                city: users_grid::city(share(1.0)),
                country: users_grid::country(share(1.0)),
            }),
            form: Fields::new(users_grid::fields()),
        })
        .in_navigation()
        .search_look(search_look())
        .table(move |table| {
            users_grid::grid(table, &options)
                .keep_columns(options.kept.columns_under(COLUMNS_KEY))
                .component_cells("first_name", cell(|user| user.first_name.clone()))
                .component_cells(
                    "born",
                    cell(|user| user.born.map(|born| born.to_string()).unwrap_or_default()),
                )
                .component_cells(
                    "address",
                    cell(|user| format!("{}, {}, {}", user.address, user.city, user.country_name)),
                )
                .component_cells("phones", phones)
                .component_cells("home_phone", cell(|user| user.home_phone.clone()))
                .component_cells("cell_phone", cell(|user| user.cell_phone.clone()))
                .component_cells("city", cell(|user| user.city.clone()))
                .component_cells("country", cell(|user| user.country_name.clone()))
        })
        .actions_after("number")
        .row_action(JCARD_ACTION, DOWNLOAD, |_: &mut View, user: &User, cx| {
            users_grid::download_jcard(&USERS, user.id, cx);
        })
        .on_edit(|page: &mut View, user: &User, cx| {
            page.shown = Some(user.id);
            cx.add(&DETAILS);
        })
        .describe(|user: &User| format!("{} {}", user.first_name, user.last_name))
        .validator(checked);
        for (action, icon) in options.icons.panel() {
            users = users.action_icon(action, icon);
        }
        Box::new(BeanGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("bean_grid.rs")),
            font_awesome: FontAwesomeStyle,
            options: Form::new(bean_grid_view::Options {
                settings: grid_options::panel(),
            }),
            reset_columns: grid_options::button("grid-reset-columns", font_awesome::ROTATE_LEFT).on(
                "click",
                |page: &mut View, cx: &mut EventContext<'_>| {
                    let kept = page.options.kept.columns_under(COLUMNS_KEY);
                    kept.reset(page.users.table_mut(), cx);
                    cx.add(&USERS);
                },
            ),
            users: users
                .with_resource(users_grid::JCARD, |params, _: &mut View, _| users_grid::jcard(params))
                .append_attribute(
                    "class",
                    |page: &View| (page.options.unit == HeightUnit::Parent).then_some("ant-dataview-sized"),
                    " ",
                )
                .handle(USERS),
            details: user_details::details(|page: &View| page.shown)
                .on_announce(|changed: &Changed<User>, page: &mut View, cx| {
                    user_details::follow(&mut page.shown, changed);
                    cx.add_self();
                })
                .handle(DETAILS),
        })
    }
}

/// A cell of what `value` reads from its user.
fn cell(value: fn(&User) -> String) -> impl Fn(&User) -> Label<Constant<String>> + Send + Sync + 'static {
    move |user: &User| Label::new(Constant(value(user)))
}

/// A row's phones, each a component that copies it on a double click.
fn phones(user: &User) -> impl Component<View> + use<> {
    let (home, cell) = (user.home_phone.clone(), user.cell_phone.clone());
    let (home_shown, cell_shown) = (home.clone(), cell.clone());
    BeanPhones {
        home: Clipboard::new(move |_: &View| copied(&home)).with_children(bean_phones::Home {
            number: Label::new(move |_: &View| home_shown.clone()),
        }),
        cell: Clipboard::new(move |_: &View| copied(&cell)).with_children(bean_phones::Cell {
            number: Label::new(move |_: &View| cell_shown.clone()),
        }),
    }
}

fn copied(phone: &str) -> ClipboardOptions {
    ClipboardOptions::new(phone)
        .on(CopyOn::DoubleClick)
        .copied(text("grid-copied"))
}

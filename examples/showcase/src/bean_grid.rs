//! The Bean grid, `/bean-dynamic-data-table`: the same users in the same grid as the JSON grid's (#541), whose last
//! name, phones and actions are components the server renders for each row, the last name a link that edits, the form
//! and the question before a delete in a floating panel over the table or over the page, as its option says.

use antilia_widgets::table::{AntiliaTable, Column, PLUS, TableData, TableState, ToolbarAction};
use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, DialogState, Dropdown, FloatingPanel, Placement, fields};
use bails::data::Written;
use bails::{
    Args, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, InState, Label, Link, Loaded,
    PageContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::grid_options::{self, Settings};
use crate::json_grid::{GridOptions, HeightUnit, checked};
use crate::names;
use crate::progress;
use crate::user_details;
use crate::users::{MAX_LENGTH, User, UserRecords, UsersFooter, countries};
use crate::users_grid;

#[template("bean_grid.html")]
struct BeanGridView;

#[template("bean_actions.html")]
struct BeanActions;

#[template("bean_phones.html")]
struct BeanPhones;

#[template("bean_name.html")]
struct BeanName;

/// The key the grid's columns are kept under, in either store.
pub const COLUMNS_KEY: &str = "bean-grid-users";

/// The longest search, in characters; the server refuses a longer one.
const MAX_SEARCH: usize = 60;

/// The action of the table's navigation that opens the form on a new user.
const NEW_ACTION: &str = "new";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BeanGrid {
    pub frame: Frame,
    pub users: TableState<String>,
    #[serde(default)]
    pub options: GridOptions,
    pub draft: User,
    /// Where the form and the question show.
    pub placement: Placement,
    /// The user the dialog edits and the version it was read at; `None` for a new one.
    pub editing: Option<(u32, u64)>,
    pub user_dialog: DialogState,
    /// The user the question deletes, the version it was read at and their name.
    pub deleting: Option<(u32, u64, String)>,
    pub delete_dialog: DialogState,
    /// The user whose details show below the table.
    pub shown: Option<u32>,
}

pub struct Shown {
    pub users: TableData<User>,
}

type View = Loaded<BeanGrid, Shown>;

impl Settings for BeanGrid {
    const GRID: &'static str = "grid";
    const COLUMNS_KEY: &'static str = COLUMNS_KEY;

    fn options(&self) -> &GridOptions {
        &self.options
    }

    fn options_mut(&mut self) -> &mut GridOptions {
        &mut self.options
    }

    fn table_mut(&mut self) -> &mut TableState<String> {
        &mut self.users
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

fn name_of(user: &User) -> String {
    format!("{} {}", user.first_name, user.last_name)
}

impl BeanGrid {
    fn gone(cx: &mut EventContext<'_>) {
        cx.warning(text("grid-gone"));
        cx.add("grid");
        cx.add("details");
        cx.add("notifications");
    }

    fn create(&mut self, cx: &mut EventContext<'_>) {
        self.draft = User {
            country: countries().first().cloned().unwrap_or_default(),
            ..User::default()
        };
        self.editing = None;
        self.user_dialog.open(cx, "user_dialog");
    }

    fn edit(&mut self, id: u32, cx: &mut EventContext<'_>) {
        match UserRecords::shared().read(id) {
            Some(versioned) => {
                self.draft = versioned.record;
                self.editing = Some((id, versioned.version));
                self.shown = Some(id);
                cx.add("details");
                self.user_dialog.open(cx, "user_dialog");
            }
            None => Self::gone(cx),
        }
    }

    fn ask(&mut self, id: u32, cx: &mut EventContext<'_>) {
        match UserRecords::shared().read(id) {
            Some(versioned) => {
                self.deleting = Some((id, versioned.version, name_of(&versioned.record)));
                self.delete_dialog.open(cx, "delete_dialog");
            }
            None => Self::gone(cx),
        }
    }

    fn save(&mut self, cx: &mut EventContext<'_>) {
        let records = UserRecords::shared();
        let mut draft = self.draft.clone();
        draft.id = self.editing.map_or(0, |(id, _)| id);
        if let Err(error) = checked(&draft) {
            cx.error(text(error.key().unwrap_or("grid-full")));
            cx.add("notifications");
            return;
        }
        let name = name_of(&draft);
        let written = match self.editing {
            None => records.add(&draft).map(|id| (id, "grid-added")),
            Some((id, version)) => match records.update(id, version, &draft) {
                Written::Done => Some((id, "grid-saved")),
                Written::Changed => {
                    cx.warning(text("grid-changed"));
                    cx.add("notifications");
                    return;
                }
                _ => None,
            },
        };
        self.user_dialog.close(cx, "user_dialog");
        match written {
            Some((id, key)) => {
                self.shown = Some(id);
                cx.info(text_with(key, &Args::new().with("name", name)));
                cx.add("grid");
                cx.add("details");
                cx.add("notifications");
            }
            None => Self::gone(cx),
        }
    }

    fn delete(&mut self, cx: &mut EventContext<'_>) {
        self.delete_dialog.close(cx, "delete_dialog");
        let Some((id, version, name)) = self.deleting.take() else {
            return;
        };
        match UserRecords::shared().remove(id, version) {
            Written::Done => {
                if self.shown == Some(id) {
                    self.shown = None;
                }
                cx.info(text_with("grid-deleted", &Args::new().with("name", name)));
                cx.add("grid");
                cx.add("details");
                cx.add("notifications");
            }
            Written::Changed => {
                cx.warning(text("grid-changed"));
                cx.add("notifications");
            }
            _ => Self::gone(cx),
        }
    }

    fn cancel(&mut self, cx: &mut EventContext<'_>) {
        self.user_dialog.close(cx, "user_dialog");
    }

    fn keep(&mut self, cx: &mut EventContext<'_>) {
        self.deleting = None;
        self.delete_dialog.close(cx, "delete_dialog");
    }
}

/// The Bean grid's page.
pub struct BeanGridPage;

impl DataPage for BeanGridPage {
    type Params = ();
    type State = BeanGrid;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<BeanGrid> {
        let mut users = TableState::default();
        users.sort_by("first_name");
        Ok(BeanGrid {
            frame: Frame::of(cx),
            users,
            placement: Placement::Page,
            ..BeanGrid::default()
        })
    }

    async fn load(grid: &BeanGrid, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: grid
                .options
                .reading()
                .load_with_footer(&UserRecords::shared(), &grid.users, &UsersFooter, cx)
                .await?,
        })
        .inspect(|shown| progress::shown(shown.users.rows().iter().map(|user| user.id), cx))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let options = page.options;
        let share = move |value: f64| options.share(value);
        Box::new(BeanGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("bean_grid.rs")),
            reset_columns: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                page.options.kept.columns_under(COLUMNS_KEY).reset(&mut page.users, cx);
                cx.add("grid");
            }),
            push_rows: Link::new(|page: &mut View, cx: &mut EventContext<'_>| {
                progress::push_reversed(page.data().users.rows().iter().map(|user| user.id), cx);
            }),
            options: Form::new(bean_grid_view::Options {
                settings: grid_options::panel(),
                overlay: Dropdown::new(InState(lens!(BeanGrid => placement)), |_: &View| {
                    vec![Placement::Container, Placement::Page]
                })
                .renderer((
                    |placement: &Placement| placement_name(*placement).to_owned(),
                    |placement: &Placement| text(&format!("grid-option-overlay-{}", placement_name(*placement))),
                ))
                .required()
                .on_update("change", |_: &mut View, cx: &mut EventContext<'_>| {
                    cx.add("user_dialog");
                    cx.add("delete_dialog");
                }),
            }),
            grid: Container::new(bean_grid_view::Grid {
                table: users_grid::grid(
                    AntiliaTable::new(InState(lens!(BeanGrid => users)), |page: &View| &page.data().users)
                        .columns(bean_grid_view::grid::Table {
                            number: users_grid::number(share(0.4)),
                            id: users_grid::id(share(0.5)),
                            first_name: users_grid::first_name(share(1.1)),
                            last_name: users_grid::last_name(share(1.1)),
                            born: users_grid::born(share(0.9)),
                            address: users_grid::address(share(2.0)),
                            phones: users_grid::phones(share(2.4)),
                            progress: users_grid::progress(share(1.2)),
                            actions: Column::new(fields!(User: id))
                                .header("grid-actions")
                                .fixed_width()
                                .not_exported()
                                .proportion(share(1.65))
                                .min_width(112),
                            home_phone: users_grid::home_phone(share(1.1)),
                            cell_phone: users_grid::cell_phone(share(1.1)),
                            city: users_grid::city(share(1.0)),
                            country: users_grid::country(share(1.0)),
                        })
                        .component_cells("last_name", last_name)
                        .component_cells("phones", phones)
                        .component_cells("actions", actions)
                        .search(MAX_SEARCH)
                        .pushed_rows(progress::TOPIC)
                        .toolbar_action(
                            ToolbarAction::new(NEW_ACTION, "grid-new", PLUS),
                            |page: &mut View, cx: &mut EventContext<'_>| page.create(cx),
                        ),
                    &options,
                    options.kept.columns_under(COLUMNS_KEY),
                ),
            })
            .with_markup_id()
            .append_attribute(
                "class",
                |page: &View| (page.options.unit == HeightUnit::Parent).then_some("ant-dataview-sized"),
                " ",
            ),
            user_dialog: FloatingPanel::new(InState(lens!(BeanGrid => user_dialog)), |page: &View| {
                text(if page.editing.is_some() {
                    "grid-edit-title"
                } else {
                    "grid-new-title"
                })
            })
            .placement(|page: &View| page.placement)
            .with_children(bean_grid_view::UserDialog {
                user_form: Form::new(bean_grid_view::user_dialog::UserForm {
                    first_name: TextField::new(InState(lens!(BeanGrid => draft.first_name)))
                        .required()
                        .max_length(MAX_LENGTH),
                    last_name: TextField::new(InState(lens!(BeanGrid => draft.last_name)))
                        .required()
                        .max_length(MAX_LENGTH),
                    country: Dropdown::new(InState(lens!(BeanGrid => draft.country)), |_: &View| countries())
                        .renderer((|code: &String| code.clone(), |code: &String| names::country(code)))
                        .required(),
                    city: TextField::new(InState(lens!(BeanGrid => draft.city)))
                        .required()
                        .max_length(MAX_LENGTH),
                    address: TextField::new(InState(lens!(BeanGrid => draft.address)))
                        .required()
                        .max_length(MAX_LENGTH),
                    cancel: Link::new(|page: &mut View, cx| page.cancel(cx)),
                    save: Button::new(|page: &mut View, cx| page.save(cx)),
                })
                .on_error(|_: &mut View, cx| {
                    cx.add("user_dialog:user_form");
                    cx.add("notifications");
                }),
            }),
            delete_dialog: FloatingPanel::new(InState(lens!(BeanGrid => delete_dialog)), |_: &View| {
                text("grid-delete-title")
            })
            .placement(|page: &View| page.placement)
            .on_close(|page: &mut View, _| page.deleting = None)
            .with_children(bean_grid_view::DeleteDialog {
                question: Label::new(|page: &View| {
                    let name = page
                        .deleting
                        .as_ref()
                        .map(|(_, _, name)| name.clone())
                        .unwrap_or_default();
                    text_with("grid-delete-question", &Args::new().with("name", name))
                }),
                cancel: Link::new(|page: &mut View, cx| page.keep(cx)),
                confirm: Link::new(|page: &mut View, cx| page.delete(cx)),
            }),
            details: user_details::details(|page: &View| page.shown),
        })
    }
}

/// The name of a place of the form and the question, as their option's texts end.
pub(crate) fn placement_name(placement: Placement) -> &'static str {
    match placement {
        Placement::Container => "table",
        Placement::Page => "page",
    }
}

/// A row's last name, a link that edits the user.
fn last_name(user: &User) -> impl Component<View> + use<> {
    let id = user.id;
    let name = user.last_name.clone();
    BeanName {
        edit: Link::new(move |page: &mut View, cx| page.edit(id, cx)).with_children(bean_name::Edit {
            name: Label::new(move |_: &View| name.clone()),
        }),
    }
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

/// A row's actions: edit, delete and the download of the jCard, each told whose.
fn actions(user: &User) -> impl Component<View> + use<> {
    let id = user.id;
    let name = name_of(user);
    let edit_name = name.clone();
    let card_name = name.clone();
    BeanActions {
        edit: Link::new(move |page: &mut View, cx| page.edit(id, cx))
            .set_attribute("aria-label", move |_: &View| {
                text_with("grid-edit-user", &Args::new().with("name", edit_name.clone()))
            })
            .set_attribute("title", |_: &View| text("grid-edit")),
        delete: Link::new(move |page: &mut View, cx| page.ask(id, cx))
            .set_attribute("aria-label", move |_: &View| {
                text_with("grid-delete-user", &Args::new().with("name", name.clone()))
            })
            .set_attribute("title", |_: &View| text("grid-delete")),
        jcard: Link::new(move |_: &mut View, cx: &mut EventContext<'_>| {
            let path = cx.path().as_str().to_owned();
            users_grid::download_jcard(&path, id, cx);
        })
        .with_resource(users_grid::JCARD, |params, _: &mut View, _| users_grid::jcard(params))
        .set_attribute("aria-label", move |_: &View| {
            text_with("grid-jcard-user", &Args::new().with("name", card_name.clone()))
        })
        .set_attribute("title", |_: &View| text("grid-jcard")),
    }
}

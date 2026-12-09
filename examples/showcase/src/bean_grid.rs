//! The Bean grid, `/bean-dynamic-data-table`: the same users in Bails' own table, each cell a component the server
//! renders, the last name a link that edits, the form and the question before a delete in a floating panel over the
//! table or over the page, as its option says.

use antilia_widgets::{Clipboard, ClipboardOptions, CopyOn, DialogState, Dropdown, FloatingPanel, Placement};
use bails::data::Written;
use bails::table::{DataTable, LinkColumn, PanelColumn, PropertyColumn, TableRows, TableState, Toolbar};
use bails::{
    Args, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, InState, Label, Link, Loaded,
    PageContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::json_grid::{PER_PAGE, checked};
use crate::lists::TableStyles;
use crate::names;
use crate::users::{MAX_LENGTH, User, UserRecords, countries};

#[template("bean_grid.html")]
struct BeanGridView;

#[template("bean_actions.html")]
struct BeanActions;

#[template("bean_phones.html")]
struct BeanPhones;

/// The longest search.
const MAX_SEARCH: usize = 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BeanGrid {
    pub frame: Frame,
    pub users: TableState<String>,
    pub search: String,
    pub draft: User,
    /// Where the form and the question show.
    pub placement: Placement,
    /// The user the dialog edits and the version it was read at; `None` for a new one.
    pub editing: Option<(u32, u64)>,
    pub user_dialog: DialogState,
    /// The user the question deletes, the version it was read at and their name.
    pub deleting: Option<(u32, u64, String)>,
    pub delete_dialog: DialogState,
}

pub struct Shown {
    pub users: TableRows<User>,
}

type View = Loaded<BeanGrid, Shown>;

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
            None => records.add(&draft).map(|_| "grid-added"),
            Some((id, version)) => match records.save(id, version, &draft) {
                Written::Done => Some("grid-saved"),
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
            Some(key) => {
                cx.info(text_with(key, &Args::new().with("name", name)));
                cx.add("grid");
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
                cx.info(text_with("grid-deleted", &Args::new().with("name", name)));
                cx.add("grid");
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

    fn find(&mut self, cx: &mut EventContext<'_>) {
        let search: String = self.search.trim().chars().take(MAX_SEARCH).collect();
        self.users.set_filter(search);
        self.users.set_page(0);
        cx.add("grid");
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
            users: TableRows::load(&UserRecords::shared(), &grid.users, PER_PAGE, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(BeanGridView {
            layout: demo(page.frame.notifications, Demo::shown_by("bean_grid.rs")),
            search: Form::new(bean_grid_view::Search {
                text: TextField::new(InState(lens!(BeanGrid => search))).max_length(MAX_SEARCH),
                find: Button::new(|page: &mut View, cx| page.find(cx)),
            }),
            add: Link::new(|page: &mut View, cx| page.create(cx)),
            options: Form::new(bean_grid_view::Options {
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
            table_styles: TableStyles,
            grid: Container::new(bean_grid_view::Grid {
                table: DataTable::new(InState(lens!(BeanGrid => users)), |page: &View| &page.data().users)
                    .column(PropertyColumn::new("id", |user: &User| user.id.to_string()).header("grid-id"))
                    .column(
                        PropertyColumn::new("first_name", |user: &User| user.first_name.clone())
                            .header("grid-first-name")
                            .sortable("first_name"),
                    )
                    .column(
                        LinkColumn::new("last_name", |page: &mut View, user: &User, cx| page.edit(user.id, cx))
                            .label(|user: &User| user.last_name.clone())
                            .header("grid-last-name")
                            .sortable("last_name"),
                    )
                    .column(
                        PropertyColumn::new("born", |user: &User| {
                            user.born.map(|born| born.to_string()).unwrap_or_default()
                        })
                        .header("grid-born")
                        .sortable("born"),
                    )
                    .column(
                        PropertyColumn::new("address", |user: &User| {
                            format!("{}, {}, {}", user.address, user.city, user.country_name)
                        })
                        .header("grid-address"),
                    )
                    .column(PanelColumn::new("phones", phones).header("grid-phones"))
                    .column(PanelColumn::new("actions", actions).header("grid-actions"))
                    .top_toolbars([Toolbar::Navigation, Toolbar::Headers])
                    .bottom_toolbars([Toolbar::NoRecords]),
            })
            .with_markup_id(),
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
        })
    }
}

/// The name of a place of the form and the question, as their option's texts end.
fn placement_name(placement: Placement) -> &'static str {
    match placement {
        Placement::Container => "table",
        Placement::Page => "page",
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

/// A row's actions: edit and delete, each told whose.
fn actions(user: &User) -> impl Component<View> + use<> {
    let id = user.id;
    let name = name_of(user);
    let edit_name = name.clone();
    BeanActions {
        edit: Link::new(move |page: &mut View, cx| page.edit(id, cx)).set_attribute("aria-label", move |_: &View| {
            text_with("grid-edit-user", &Args::new().with("name", edit_name.clone()))
        }),
        delete: Link::new(move |page: &mut View, cx| page.ask(id, cx)).set_attribute("aria-label", move |_: &View| {
            text_with("grid-delete-user", &Args::new().with("name", name.clone()))
        }),
    }
}

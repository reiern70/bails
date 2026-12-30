//! The JSON infinite list, `/json-infinite-list`: the users as cards of a template, 24 at a time as the list scrolls,
//! with a filter, a sort, their details, an edit and a delete in dialogs, and their progress pushed (#116).

use std::time::Duration;

use antilia_widgets::infinite_list::{self, InfiniteList, remove_entry, repaint_entry};
use antilia_widgets::table::{self, BodyHeight, Reading, TableData, TableState};
use antilia_widgets::{Dialog, DialogState, Dropdown};
use bails::ajax::AjaxAttributes;
use bails::data::{DataProvider, Query, Sort, Written};
use bails::{
    Args, Button, Component, ComponentExt, Container, DataPage, EventContext, Form, Handle, Head, InState, Keyed,
    Label, Link, Loaded, Markup, PageContext, RenderContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};
use crate::progress;
use crate::user_details;
use crate::users::{ADDRESS_MAX_LENGTH, MAX_LENGTH, User, UserRecords, countries, country_label};

const USERS: Handle = Handle::new();
const DETAILS: Handle = Handle::new();
const EDIT_DIALOG: Handle = Handle::new();
const DELETE_DIALOG: Handle = Handle::new();
const EDIT_FORM: Handle = Handle::new();

#[template("json_list.html")]
struct JsonListView;

/// The users the list reads at a time.
pub const PER_PAGE: u64 = 24;

/// The keys the list sorts by.
pub const SORTS: [&str; 3] = ["first_name", "last_name", "born"];

/// How long the filter waits for the typing to stop.
const TYPING: Duration = Duration::from_millis(300);

/// A user as a card shows them: with their initials.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    #[serde(flatten)]
    pub user: User,
    pub initials: String,
}

impl From<User> for Card {
    fn from(user: User) -> Self {
        let initials = [&user.first_name, &user.last_name]
            .iter()
            .filter_map(|name| name.chars().next())
            .flat_map(char::to_uppercase)
            .collect();
        Card { user, initials }
    }
}

impl Keyed for Card {
    type Key = u32;

    fn key(&self) -> u32 {
        self.user.id
    }
}

/// The users of the grids, as cards.
pub struct Cards;

impl DataProvider for Cards {
    type Row = Card;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        UserRecords::shared().count(filter, cx).await
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Card>> {
        let users = UserRecords::shared().rows(query, cx).await?;
        Ok(users.into_iter().map(Card::from).collect())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Card>> {
        Ok(UserRecords::shared().row(id, cx).await?.map(Card::from))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JsonList {
    pub frame: Frame,
    pub users: TableState<String>,
    /// The filter typed, which the list's state takes as it changes.
    pub filter: String,
    /// The key the users are sorted by, one of [`SORTS`].
    pub sort: String,
    /// The user whose details show next to the list.
    pub selected: Option<u32>,
    /// The user the dialog edits, a new one when its id is 0.
    pub draft: User,
    /// The version the edited user was read at.
    pub version: u64,
    pub edit_dialog: DialogState,
    /// The user the dialog asks to delete, and the version they were read at.
    pub deleting: (u32, u64),
    pub delete_dialog: DialogState,
}

pub struct Shown {
    pub users: TableData<Card>,
}

type View = Loaded<JsonList, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The name of the user `id`, as the dialogs tell it.
fn name_of(id: u32) -> String {
    UserRecords::shared()
        .read(id)
        .map(|user| format!("{} {}", user.record.first_name, user.record.last_name))
        .unwrap_or_default()
}

impl JsonList {
    /// Starts the list over at its top, for its filter and sort.
    fn start_over(&mut self, cx: &mut EventContext<'_>) {
        self.users.set_filter(self.filter.trim().to_owned());
        let sort = SORTS.iter().find(|sort| **sort == self.sort).unwrap_or(&SORTS[0]);
        self.users.set_sort(Some(Sort::ascending(*sort)));
        infinite_list::reload(cx, &USERS);
    }

    fn show(&mut self, id: u32, cx: &mut EventContext<'_>) {
        self.selected = Some(id);
        cx.add(&DETAILS);
    }

    fn edit(&mut self, id: u32, cx: &mut EventContext<'_>) {
        let Some(read) = UserRecords::shared().read(id) else {
            gone(cx);
            return;
        };
        self.draft = read.record;
        self.version = read.version;
        self.show(id, cx);
        self.edit_dialog.open(cx, &EDIT_DIALOG);
    }

    fn save(&mut self, cx: &mut EventContext<'_>) {
        let records = UserRecords::shared();
        let draft = User {
            first_name: self.draft.first_name.trim().to_owned(),
            last_name: self.draft.last_name.trim().to_owned(),
            city: self.draft.city.trim().to_owned(),
            address: self.draft.address.trim().to_owned(),
            ..self.draft.clone()
        };
        let name = Args::new().with("name", format!("{} {}", draft.first_name, draft.last_name));
        if draft.id == 0 {
            let Some(id) = records.add(&draft) else {
                cx.error(text("grid-full"));
                cx.add(&NOTIFICATIONS);
                return;
            };
            cx.info(text_with("grid-added", &name));
            cx.add(&USERS);
            self.show(id, cx);
        } else {
            match records.update(draft.id, self.version, &draft) {
                Written::Done => {
                    repaint_entry(cx, &USERS, &draft.id);
                    self.show(draft.id, cx);
                }
                Written::Changed | Written::Refused(_) => cx.error(text("grid-changed")),
                Written::Gone => {
                    gone(cx);
                    remove_entry(cx, &USERS, &draft.id);
                }
            }
        }
        self.edit_dialog.close(cx, &EDIT_DIALOG);
        cx.add(&NOTIFICATIONS);
    }

    fn delete(&mut self, cx: &mut EventContext<'_>) {
        self.delete_dialog.close(cx, &DELETE_DIALOG);
        let (id, version) = self.deleting;
        let name = Args::new().with("name", name_of(id));
        match UserRecords::shared().remove(id, version) {
            Written::Done => {
                cx.info(text_with("grid-deleted", &name));
                if self.selected == Some(id) {
                    self.selected = None;
                    cx.add(&DETAILS);
                }
                remove_entry(cx, &USERS, &id);
            }
            Written::Changed | Written::Refused(_) => {
                cx.error(text("grid-changed"));
                cx.add(&USERS);
            }
            Written::Gone => {
                gone(cx);
                remove_entry(cx, &USERS, &id);
            }
        }
        cx.add(&NOTIFICATIONS);
    }
}

/// Tells that the user is gone.
fn gone(cx: &mut EventContext<'_>) {
    cx.warning(text("grid-gone"));
    cx.add(&NOTIFICATIONS);
}

/// The JSON infinite list's page.
pub struct JsonListPage;

impl DataPage for JsonListPage {
    type Params = ();
    type State = JsonList;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<JsonList> {
        let mut users = TableState::new(String::new());
        users.set_sort(Some(Sort::ascending(SORTS[0])));
        Ok(JsonList {
            frame: Frame::of(cx),
            users,
            sort: SORTS[0].to_owned(),
            ..JsonList::default()
        })
    }

    async fn load(list: &JsonList, cx: &PageContext<'_>) -> Result<Shown> {
        let users = Reading::new()
            .per_page(PER_PAGE)
            .infinite()
            .sortable(SORTS)
            .load(&Cards, &list.users, cx)
            .await?;
        progress::shown(users.rows().iter().map(|card| card.user.id), cx);
        Ok(Shown { users })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(JsonListView {
            layout: demo(page.frame.notifications, Demo::shown_by("json_list.rs")),
            styles: CardStyles,
            options: Form::new(json_list_view::Options {
                filter: TextField::new(InState(lens!(JsonList => filter)))
                    .max_length(MAX_LENGTH)
                    .on_update("input", |page: &mut View, cx| page.start_over(cx))
                    .ajax_attributes("input", AjaxAttributes::new().debounce(TYPING).veil("bails-users"))
                    .set_attribute("placeholder", |_: &View| text("list-filter-placeholder")),
                sort: Dropdown::new(InState(lens!(JsonList => sort)), |_: &View| {
                    SORTS.map(str::to_owned).to_vec()
                })
                .renderer((
                    |sort: &String| sort.clone(),
                    |sort: &String| text(&format!("list-sort-{sort}")),
                ))
                .required()
                .on_update("change", |page: &mut View, cx| page.start_over(cx)),
                apply: Button::new(|_: &mut View, _: &mut EventContext<'_>| {}),
                add: Link::new(|page: &mut View, cx| {
                    page.draft = User::default();
                    page.version = 0;
                    page.edit_dialog.open(cx, &EDIT_DIALOG);
                }),
            })
            .on_submit(|page: &mut View, cx| page.start_over(cx)),
            users: InfiniteList::new(InState(lens!(JsonList => users)), |page: &View| &page.data().users)
                .label("list-users")
                .height(BodyHeight::Window(70))
                .rows_topic(progress::TOPIC)
                .entry_action("details")
                .action("details", |page: &mut View, card: &Card, cx| {
                    page.show(card.user.id, cx)
                })
                .action("edit", |page: &mut View, card: &Card, cx| page.edit(card.user.id, cx))
                .action(
                    "delete",
                    |page: &mut View, card: &Card, cx| match UserRecords::shared().read(card.user.id) {
                        Some(read) => {
                            page.deleting = (card.user.id, read.version);
                            page.delete_dialog.open(cx, &DELETE_DIALOG);
                        }
                        None => {
                            gone(cx);
                            cx.add(&USERS);
                        }
                    },
                )
                .on_not_found(|_: &mut View, _, _, cx| gone(cx))
                .handle(USERS),
            details: Container::new(json_list_view::Details {
                user: user_details::details(|page: &View| page.selected),
                none: Container::empty().visible_when(|page: &View| page.selected.is_none()),
            })
            .handle(DETAILS),
            edit_dialog: Dialog::new(InState(lens!(JsonList => edit_dialog)))
                .labelled_by("edit-dialog-title")
                .with_children(json_list_view::EditDialog {
                    edit_title: Label::new(|page: &View| {
                        if page.draft.id == 0 {
                            text("grid-new-title")
                        } else {
                            text_with("grid-edit-user", &Args::new().with("name", name_of(page.draft.id)))
                        }
                    }),
                    edit_form: Form::new(json_list_view::edit_dialog::EditForm {
                        first_name: TextField::new(InState(lens!(JsonList => draft.first_name)))
                            .required()
                            .max_length(MAX_LENGTH),
                        last_name: TextField::new(InState(lens!(JsonList => draft.last_name)))
                            .required()
                            .max_length(MAX_LENGTH),
                        country: Dropdown::new(InState(lens!(JsonList => draft.country)), |page: &View| {
                            countries(&page.draft.country)
                        })
                        .renderer((|code: &String| code.clone(), |code: &String| country_label(code)))
                        .required(),
                        city: TextField::new(InState(lens!(JsonList => draft.city)))
                            .required()
                            .max_length(MAX_LENGTH),
                        address: TextField::new(InState(lens!(JsonList => draft.address)))
                            .required()
                            .max_length(ADDRESS_MAX_LENGTH),
                        save: Button::new(|page: &mut View, cx| page.save(cx)),
                    })
                    .on_error(|_: &mut View, cx| {
                        cx.add(&EDIT_FORM);
                        cx.add(&NOTIFICATIONS);
                    })
                    .handle(EDIT_FORM),
                })
                .handle(EDIT_DIALOG),
            delete_dialog: Dialog::new(InState(lens!(JsonList => delete_dialog)))
                .labelled_by("delete-dialog-title")
                .with_children(json_list_view::DeleteDialog {
                    question: Label::new(|page: &View| {
                        text_with(
                            "grid-delete-question",
                            &Args::new().with("name", name_of(page.deleting.0)),
                        )
                    }),
                    confirm: Link::new(|page: &mut View, cx| page.delete(cx)),
                })
                .handle(DELETE_DIALOG),
        })
    }
}

/// Asks for the style sheets of the progress bars the cards' template writes and of the buttons; it writes nothing.
struct CardStyles;

impl<S> Component<S> for CardStyles {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        antilia_widgets::progress_styles(head);
        for style in table::styles() {
            head.style(style.url());
        }
        Ok(())
    }
}

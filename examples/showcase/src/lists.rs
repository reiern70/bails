//! The lists and repeaters, `/lists`.

use bails::table::{DataView, GridView, PagingNavigator, TableRows, TableState};
use bails::{
    Button, Component, ComponentExt, Constant, Container, DataPage, Form, Handle, Head, InState, Label, Link, ListView,
    Loaded, Markup, PageContext, RenderContext, RepeatingView, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text};
use crate::users::{User, Users};

const SHOPPING: Handle = Handle::new();

#[template("lists.html")]
struct ListsView;

/// The users a page of the list shows.
pub const PER_PAGE: u64 = 8;

/// The users a page of the grid shows, and the grid's columns.
pub const GRID_PER_PAGE: u64 = 10;
pub const GRID_COLUMNS: usize = 4;

/// An item of the list, kept by its id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Lists {
    pub frame: Frame,
    pub items: Vec<Item>,
    pub next_id: u32,
    pub new_item: String,
    pub users: TableState<String>,
    pub gallery: TableState<String>,
}

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Lists {
    fn item(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    fn position(&self, id: u32) -> Option<usize> {
        self.items.iter().position(|item| item.id == id)
    }

    fn moved(&mut self, id: u32, up: bool) {
        if let Some(at) = self.position(id) {
            let to = if up { at.checked_sub(1) } else { Some(at + 1) };
            if let Some(to) = to.filter(|to| *to < self.items.len()) {
                self.items.swap(at, to);
            }
        }
    }
}

/// What a request reads: the users of the pages the list and the grid show.
pub struct Shown {
    pub users: TableRows<User>,
    pub gallery: TableRows<User>,
}

type View = Loaded<Lists, Shown>;

/// The most items the list takes.
const MOST_ITEMS: usize = 20;

/// The lists' page.
pub struct ListsPage;

impl DataPage for ListsPage {
    type Params = ();
    type State = Lists;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Lists> {
        let items: Vec<Item> = ["lists-sample-bread", "lists-sample-cheese", "lists-sample-apples"]
            .into_iter()
            .zip(1..)
            .map(|(key, id)| Item { id, name: text(key) })
            .collect();
        Ok(Lists {
            frame: Frame::of(cx),
            next_id: u32::try_from(items.len()).unwrap_or_default() + 1,
            items,
            ..Lists::default()
        })
    }

    async fn load(lists: &Lists, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            users: TableRows::load(&Users, &lists.users, PER_PAGE, cx).await?,
            gallery: TableRows::load(&Users, &lists.gallery, GRID_PER_PAGE, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(ListsView {
            layout: demo(page.frame.notifications, Demo::shown_by("lists.rs")),
            shopping: Container::new(lists_view::Shopping {
                items: ListView::new(
                    |page: &View| page.items.iter().map(|item| item.id).collect::<Vec<_>>(),
                    |id: u32| lists_view::shopping::Items {
                        name: Label::new(move |page: &View| {
                            page.item(id).map(|item| item.name.clone()).unwrap_or_default()
                        }),
                        position: Label::new(move |page: &View| page.position(id).map_or(0, |at| at + 1)),
                        up: Link::new(move |page: &mut View, cx| {
                            page.moved(id, true);
                            cx.add(&SHOPPING);
                        })
                        .enabled_when(move |page: &View| page.position(id).is_some_and(|at| at > 0)),
                        down: Link::new(move |page: &mut View, cx| {
                            page.moved(id, false);
                            cx.add(&SHOPPING);
                        })
                        .enabled_when(move |page: &View| page.position(id).is_some_and(|at| at + 1 < page.items.len())),
                        remove: Link::new(move |page: &mut View, cx| {
                            page.items.retain(|item| item.id != id);
                            cx.add(&SHOPPING);
                        }),
                    },
                ),
                empty: Container::empty().visible_when(|page: &View| page.items.is_empty()),
                add: Form::new(lists_view::shopping::Add {
                    new_item: TextField::new(InState(lens!(Lists => new_item)))
                        .required()
                        .max_length(40),
                    add_item: Button::new(|page: &mut View, cx| {
                        if page.items.len() < MOST_ITEMS {
                            let id = page.next_id;
                            page.next_id = page.next_id.saturating_add(1);
                            let name = std::mem::take(&mut page.new_item);
                            page.items.push(Item { id, name });
                        } else {
                            cx.error(text("lists-full"));
                            cx.add(&NOTIFICATIONS);
                        }
                        cx.add(&SHOPPING);
                    }),
                })
                .on_error(|_: &mut View, cx| {
                    cx.add(&SHOPPING);
                    cx.add(&NOTIFICATIONS);
                }),
            })
            .handle(SHOPPING),
            days: weekdays(),
            users: Container::new(lists_view::Users {
                rows: DataView::new(
                    |page: &View| &page.data().users,
                    |user: &User| lists_view::users::Rows {
                        name: Label::new(Constant(format!("{} {}", user.first_name, user.last_name))),
                        place: Label::new(Constant(format!("{}, {}", user.city, user.country_name))),
                    },
                ),
                navigator: PagingNavigator::new(InState(lens!(Lists => users)), |page: &View| &page.data().users),
            })
            .with_markup_id(),
            gallery: Container::new(lists_view::Gallery {
                grid: GridView::new(
                    |page: &View| &page.data().gallery,
                    |cells| lists_view::gallery::Grid { cells },
                    |user: &User| lists_view::gallery::grid::Cells {
                        name: Label::new(Constant(format!("{} {}", user.first_name, user.last_name))),
                        city: Label::new(Constant(user.city.clone())),
                    },
                )
                .columns(GRID_COLUMNS),
                navigator: PagingNavigator::new(InState(lens!(Lists => gallery)), |page: &View| &page.data().gallery),
            })
            .with_markup_id(),
            table_styles: TableStyles,
        })
    }
}

/// The days of the week, a child each, added in code.
fn weekdays() -> RepeatingView<View> {
    let mut days = RepeatingView::new();
    for day in [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ] {
        let weekend = matches!(day, "saturday" | "sunday");
        days.push(
            day,
            Label::new(move |_: &View| text(&format!("lists-{day}"))).set_attribute(
                "class",
                Constant(if weekend {
                    "lists-demo__day lists-demo__day--weekend"
                } else {
                    "lists-demo__day"
                }),
            ),
        );
    }
    days
}

/// Asks for the style sheets of Advanced Widgets' data table, whose classes Bails' table writes; it writes nothing.
pub struct TableStyles;

impl<S> Component<S> for TableStyles {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        for style in antilia_widgets::table::styles() {
            head.style(style.url());
        }
        Ok(())
    }
}

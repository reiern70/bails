//! The panel of the settings of the users' grid, the same on the JSON grid and the Bean grid (#593).

use antilia_widgets::table::{Place, Resizing, Selection, TableState};
use antilia_widgets::{Button, ButtonOptions, ButtonSize, Dropdown, Icon, Placement};
use bails::form::Range;
use bails::{
    Component, ComponentExt, Container, EventContext, Handle, InState, Lens, Loaded, PageContext, TextField, lens,
    template,
};

use crate::frame::text;
use crate::json_grid::{ActionIcons, GridOptions, HeightUnit, KeptIn, MOST_HEIGHT, ROWS_PER_PAGE, RowsFrom};

const BODY_HEIGHT: Handle = Handle::new();

#[template("grid_options.html")]
struct GridOptionsPanel;

/// A page's state with a grid the panel sets.
pub trait Settings: Send + Sync + 'static {
    /// The component drawn again when a setting changes.
    const GRID: Handle;
    /// The key the grid's columns are kept under.
    const COLUMNS_KEY: &'static str;
    /// The paths of the edit form and of the delete confirmation, drawn again when their place changes; none for a grid
    /// that shows them in dialogs. Paths, as the grid makes both itself and no handle can be given to them.
    const OVERLAYS: &'static [&'static str] = &[];
    /// Whether the browser renders the rows from JSON, which may scroll infinitely and come from elsewhere.
    const JSON: bool = false;

    fn options(&self) -> &GridOptions;
    fn options_mut(&mut self) -> &mut GridOptions;
    fn table_mut(&mut self) -> &mut TableState<String>;

    /// Where the grid's overlays show, if it has any.
    fn placement(&self) -> Option<&Placement> {
        None
    }

    fn placement_mut(&mut self) -> Option<&mut Placement> {
        None
    }
}

/// Gives the page's grid the columns, the rows a page and the sort kept where its options say.
pub fn restore<S: Settings>(page: &mut S, cx: &PageContext<'_>) {
    let options = *page.options();
    let kept = options.kept.columns_under(S::COLUMNS_KEY);
    kept.restore(page.table_mut(), &options.reading(), &ROWS_PER_PAGE, cx);
}

/// The page's options.
struct Options;

impl<S: Settings> Lens<S> for Options {
    type Target = GridOptions;

    fn get<'s>(&self, state: &'s S) -> Option<&'s GridOptions> {
        Some(state.options())
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut GridOptions> {
        Some(state.options_mut())
    }
}

/// Where the page's edit form and delete confirmation show.
struct Overlay;

impl<S: Settings> Lens<S> for Overlay {
    type Target = Placement;

    fn get<'s>(&self, state: &'s S) -> Option<&'s Placement> {
        state.placement()
    }

    fn get_mut<'s>(&self, state: &'s mut S) -> Option<&'s mut Placement> {
        state.placement_mut()
    }
}

pub(crate) fn setting<S, D, L>(lens: L) -> impl Lens<Loaded<S, D>, Target = L::Target>
where
    S: Settings,
    L: Lens<GridOptions>,
{
    InState(Lens::<S>::then(Options, lens))
}

/// The panel's fields, inside the page's form `options` under the id `settings`.
pub fn panel<S, D>() -> impl Component<Loaded<S, D>>
where
    S: Settings,
    D: Send + Sync + 'static,
{
    GridOptionsPanel {
        navigation: choice(setting(lens!(GridOptions => navigation)), PLACES.to_vec(), place)
            .on_update("change", redrawn::<S, D>),
        infinite_option: Container::new(grid_options_panel::InfiniteOption {
            infinite: choice(
                setting(lens!(GridOptions => infinite)),
                vec![false, true],
                |infinite: &bool| {
                    if *infinite { "infinite-on" } else { "infinite-off" }
                },
            )
            .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
                page.table_mut().set_page(0);
                cx.add(&S::GRID);
            }),
        })
        .visible_when(|_: &Loaded<S, D>| S::JSON),
        rows_option: Container::new(grid_options_panel::RowsOption {
            rows: choice(
                setting(lens!(GridOptions => rows)),
                vec![RowsFrom::Page, RowsFrom::Mounted],
                |rows: &RowsFrom| rows.name(),
            )
            .on_update("change", redrawn::<S, D>),
        })
        .visible_when(|_: &Loaded<S, D>| S::JSON),
        selection: choice(
            setting(lens!(GridOptions => selection)),
            SELECTIONS.to_vec(),
            |selection: &Selection| match selection {
                Selection::None => "none",
                Selection::One => "one",
                Selection::Many => "many",
            },
        )
        .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
            page.table_mut().clear_selection();
            cx.add(&S::GRID);
        }),
        count: choice(
            setting(lens!(GridOptions => count)),
            vec![true, false],
            |shown: &bool| {
                if *shown { "count-shown" } else { "count-hidden" }
            },
        )
        .on_update("change", redrawn::<S, D>),
        clear: choice(
            setting(lens!(GridOptions => clear)),
            vec![false, true],
            |clear: &bool| {
                if *clear { "clear-on" } else { "clear-off" }
            },
        )
        .on_update("change", redrawn::<S, D>),
        bar: choice(setting(lens!(GridOptions => bar)), PLACES.to_vec(), place).on_update("change", redrawn::<S, D>),
        unit: choice(
            setting(lens!(GridOptions => unit)),
            HeightUnit::ALL.to_vec(),
            |unit: &HeightUnit| unit.name(),
        )
        .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
            let height = page.options().unit.first_height();
            page.options_mut().height = height;
            cx.add(&BODY_HEIGHT);
            cx.add(&S::GRID);
        }),
        body_height: TextField::new(setting(lens!(GridOptions => height)))
            .required()
            .validator(Range::between(-MOST_HEIGHT, MOST_HEIGHT))
            .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
                if page.options().height == 0 {
                    page.options_mut().height = -1;
                    cx.add(&BODY_HEIGHT);
                }
                cx.add(&S::GRID);
            })
            .handle(BODY_HEIGHT),
        resize: choice(
            setting(lens!(GridOptions => resize)),
            vec![None, Some(Resizing::Stretch)],
            |resize: &Option<Resizing>| match resize {
                None => "resize-none",
                Some(Resizing::Fit) => "resize-fit",
                Some(Resizing::Stretch) => "resize-stretch",
            },
        )
        .on_update("change", resized::<S, D>),
        width: choice(setting(lens!(GridOptions => full)), vec![false, true], |full: &bool| {
            if *full { "width-parent" } else { "width-content" }
        })
        .on_update("change", resized::<S, D>),
        proportions: choice(
            setting(lens!(GridOptions => proportions)),
            vec![false, true],
            |set: &bool| {
                if *set { "proportions-set" } else { "proportions-content" }
            },
        )
        .on_update("change", resized::<S, D>),
        overlay_option: Container::new(grid_options_panel::OverlayOption {
            overlay: choice(
                InState(Overlay),
                vec![Placement::Container, Placement::Page],
                |placement: &Placement| match placement {
                    Placement::Container => "overlay-table",
                    Placement::Page | Placement::Inline => "overlay-page",
                },
            )
            .on_update("change", |_: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
                for dialog in S::OVERLAYS {
                    cx.add(*dialog);
                }
            }),
        })
        .visible_when(|_: &Loaded<S, D>| !S::OVERLAYS.is_empty()),
        icons: choice(
            setting(lens!(GridOptions => icons)),
            ActionIcons::ALL.to_vec(),
            |icons: &ActionIcons| icons.name(),
        )
        .on_update("change", redrawn::<S, D>),
        state: choice(
            setting(lens!(GridOptions => kept)),
            vec![KeptIn::Session, KeptIn::File],
            |kept: &KeptIn| match kept {
                KeptIn::Session => "state-session",
                KeptIn::File => "state-file",
            },
        )
        .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
            page.table_mut().set_columns(None);
            restore::<S>(page, &cx.page_context());
            cx.add(&S::GRID);
        }),
    }
}

/// The places of the navigation and of the bar of the selection.
const PLACES: [Place; 3] = [Place::Top, Place::Bottom, Place::Both];

/// The ways users may be selected.
const SELECTIONS: [Selection; 3] = [Selection::None, Selection::One, Selection::Many];

fn place(place: &Place) -> &'static str {
    match place {
        Place::Top => "top",
        Place::Bottom => "bottom",
        Place::Both => "both",
    }
}

/// A drop-down of an option of the grid among `choices`, each named by `name` and labelled by the text
/// `grid-option-<name>`.
pub(crate) fn choice<S, D, L, T>(lens: L, choices: Vec<T>, name: fn(&T) -> &'static str) -> impl Component<Loaded<S, D>>
where
    S: Settings,
    D: Send + Sync + 'static,
    L: Lens<Loaded<S, D>, Target = T> + 'static,
    T: Clone + Send + Sync + 'static,
{
    Dropdown::new(lens, move |_: &Loaded<S, D>| choices.clone())
        .renderer((
            move |value: &T| name(value).to_owned(),
            move |value: &T| text(&format!("grid-option-{}", name(value))),
        ))
        .required()
}

/// Draws the grid again after the way its columns are sized changed, which forgets the widths they were resized to.
fn resized<S: Settings, D>(page: &mut Loaded<S, D>, cx: &mut EventContext<'_>) {
    let kept = page.options().kept.columns_under(S::COLUMNS_KEY);
    let session = cx.page_context().session_key();
    let columns = page
        .table_mut()
        .columns()
        .cloned()
        .or_else(|| kept.load(session.as_ref()));
    if let Some(mut columns) = columns {
        columns.widths.clear();
        kept.save(session.as_ref(), &columns);
        page.table_mut().set_columns(Some(columns));
    }
    cx.add(&S::GRID);
}

/// Draws the grid again after one of its options changed.
fn redrawn<S: Settings, D>(_page: &mut Loaded<S, D>, cx: &mut EventContext<'_>) {
    cx.add(&S::GRID);
}

/// A small button over a grid, named by the text `key` and drawn with `icon`.
pub fn button<S: 'static>(key: &'static str, icon: Icon) -> impl Component<S> {
    Button::new(move |_: &S| ButtonOptions::new(text(key)).size(ButtonSize::Small).icon(icon))
}

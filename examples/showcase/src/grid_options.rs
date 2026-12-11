//! The panel of the settings of the users' grid, the same on the JSON grid and the Bean grid (#593).

use antilia_widgets::Dropdown;
use antilia_widgets::table::{Place, Resizing, Selection, TableState};
use bails::form::Range;
use bails::{Component, ComponentExt, EventContext, InState, Lens, Loaded, TextField, lens, template};

use crate::frame::text;
use crate::json_grid::{GridOptions, HeightUnit, KeptIn, MOST_HEIGHT};

#[template("grid_options.html")]
struct GridOptionsPanel;

/// A page's state with a grid the panel sets.
pub trait Settings: Send + Sync + 'static {
    /// The id of the component drawn again when a setting changes.
    const GRID: &'static str;
    /// The key the grid's columns are kept under.
    const COLUMNS_KEY: &'static str;

    fn options(&self) -> &GridOptions;
    fn options_mut(&mut self) -> &mut GridOptions;
    fn table_mut(&mut self) -> &mut TableState<String>;

    /// Follows the choice of infinite scroll, which the page's other options may not take; nothing by default.
    fn infinite_chosen(&mut self, _cx: &mut EventContext<'_>) {}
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
        infinite: choice(
            setting(lens!(GridOptions => infinite)),
            vec![false, true],
            |infinite: &bool| {
                if *infinite { "infinite-on" } else { "infinite-off" }
            },
        )
        .on_update("change", |page: &mut Loaded<S, D>, cx: &mut EventContext<'_>| {
            page.table_mut().set_page(0);
            page.infinite_chosen(cx);
            cx.add(S::GRID);
        }),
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
            cx.add(S::GRID);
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
            cx.add("options:settings:body_height");
            cx.add(S::GRID);
        }),
        body_height: TextField::new(setting(lens!(GridOptions => height)))
            .required()
            .validator(Range::between(-MOST_HEIGHT, MOST_HEIGHT))
            .on_update("change", redrawn::<S, D>),
        resize: choice(
            setting(lens!(GridOptions => resize)),
            vec![None, Some(Resizing::Fit), Some(Resizing::Stretch)],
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
            cx.add(S::GRID);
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
    cx.add(S::GRID);
}

/// Draws the grid again after one of its options changed.
fn redrawn<S: Settings, D>(_page: &mut Loaded<S, D>, cx: &mut EventContext<'_>) {
    cx.add(S::GRID);
}

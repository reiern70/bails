//! The tree grid, `/tree-grid`: the tree of life rendered on the server and loaded as JSON, a pill each, with the card
//! of the group or the species selected beside them.

use antilia_widgets::table::{Column, Resizing};
use antilia_widgets::tabs::{Design, Tabs};
use antilia_widgets::{Dropdown, Icon, TreeGrid, TreeGridState, TreeIcons, fields, font_awesome};
use bails::form::ChoiceRenderer;
use bails::head::Head;
use bails::{
    Component, ComponentExt, Container, EventContext, Form, Handle, Label, ListView, Markup, Page, PageContext,
    RenderContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::tree_of_life::{Card, EXPANDED, Taxon, TreeOfLife, TreeOfLifeProvider, name};

const DETAILS: Handle = Handle::new();

#[template("tree_grid.html")]
struct TreeGridView;

const RESIZING: [&str; 3] = ["none", "fit", "stretch"];

pub(crate) const ICONS: [&str; 3] = ["built-in", "svg", "font"];

pub const HEIGHT: u32 = 384;

/// The path of the tree grid rendered on the server.
const SERVER_GRID: Handle = Handle::new();

/// The path of the tree grid rendered from JSON.
const JSON_GRID: Handle = Handle::new();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TreeGridDemo {
    pub frame: Frame,
    pub case: String,
    pub taxa: TreeGridState,
    pub json: TreeGridState,
    pub selected: Option<String>,
    pub resize: String,
    pub icons: String,
}

impl Framed for TreeGridDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl TreeGridDemo {
    fn selected(&self) -> Option<&'static Taxon> {
        self.selected.as_deref().and_then(|id| TreeOfLife::get().by_id(id))
    }

    /// The group selected, or the group of the species selected.
    fn group(&self) -> Option<&'static Taxon> {
        let selected = self.selected()?;
        if selected.is_leaf() {
            TreeOfLife::get().parent(selected)
        } else {
            Some(selected)
        }
    }

    fn species(&self) -> Option<&'static Taxon> {
        self.selected().filter(|taxon| taxon.is_leaf())
    }

    fn lineage(&self) -> Vec<String> {
        self.selected()
            .map(|taxon| {
                TreeOfLife::get()
                    .lineage(taxon)
                    .iter()
                    .map(|each| each.id.to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn resizing(key: &str) -> Option<Resizing> {
    match key {
        "fit" => Some(Resizing::Fit),
        "stretch" => Some(Resizing::Stretch),
        _ => None,
    }
}

pub(crate) fn icons(key: &str) -> TreeIcons {
    match key {
        "svg" => TreeIcons {
            toggle: font_awesome::CHEVRON_RIGHT,
            folder: font_awesome::FOLDER,
            folder_open: font_awesome::FOLDER_OPEN,
            leaf: font_awesome::DNA,
        },
        "font" => TreeIcons {
            toggle: Icon::font("fa-solid fa-chevron-right"),
            folder: Icon::font("fa-solid fa-folder"),
            folder_open: Icon::font("fa-solid fa-folder-open"),
            leaf: Icon::font("fa-solid fa-dna"),
        },
        _ => TreeIcons::BUILT_IN,
    }
}

/// The choices of a drop-down, labelled by the texts `<prefix><choice>`.
pub(crate) struct Labels(pub(crate) &'static str);

impl ChoiceRenderer<String> for Labels {
    fn value(&self, choice: &String) -> String {
        choice.clone()
    }

    fn label(&self, choice: &String, cx: &RenderContext<'_>) -> String {
        cx.text(&format!("{}{choice}", self.0))
            .unwrap_or_else(|_| choice.clone())
    }
}

fn told(
    which: fn(&TreeGridDemo) -> Option<&'static Taxon>,
    field: fn(Card) -> String,
) -> impl Fn(&TreeGridDemo) -> String + Send + Sync {
    move |state: &TreeGridDemo| which(state).map(|taxon| field(Card::of(taxon))).unwrap_or_default()
}

fn scientific(which: fn(&TreeGridDemo) -> Option<&'static Taxon>) -> impl Fn(&TreeGridDemo) -> bool + Send + Sync {
    move |state: &TreeGridDemo| which(state).is_some_and(|taxon| taxon.scientific.is_some())
}

/// Asks for Font Awesome's style sheet, which draws the icons given by their classes; it writes nothing.
pub(crate) struct FontAwesomeStyle;

impl<S> Component<S> for FontAwesomeStyle {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(font_awesome::STYLE.url());
        Ok(())
    }
}

/// The details of what a grid selected, shown again.
fn chosen(state: &mut TreeGridDemo, card: &Card, cx: &mut EventContext<'_>) {
    state.selected = Some(card.id.to_owned());
    cx.add(&DETAILS);
}

fn repaint(cx: &mut EventContext<'_>) {
    cx.add(&SERVER_GRID);
    cx.add(&JSON_GRID);
}

/// The tree grid's page.
pub struct TreeGridPage;

impl Page for TreeGridPage {
    type Params = ();
    type State = TreeGridDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<TreeGridDemo> {
        Ok(TreeGridDemo {
            frame: Frame::of(cx),
            taxa: TreeGridState::expanded(EXPANDED),
            json: TreeGridState::expanded(EXPANDED),
            resize: "fit".to_owned(),
            icons: ICONS[0].to_owned(),
            ..TreeGridDemo::default()
        })
    }

    fn build(state: &TreeGridDemo) -> Box<dyn Component<TreeGridDemo>> {
        Box::new(TreeGridView {
            layout: demo(state.frame.notifications, Demo::shown_by("tree_grid.rs")),
            options: Form::new(tree_grid_view::Options {
                resize: Dropdown::new(bails::lens!(TreeGridDemo => resize), |_: &TreeGridDemo| {
                    RESIZING.map(str::to_owned).to_vec()
                })
                .renderer(Labels("resize-"))
                .required()
                .on_update("change", |_: &mut TreeGridDemo, cx| repaint(cx)),
                icons: Dropdown::new(bails::lens!(TreeGridDemo => icons), |_: &TreeGridDemo| {
                    ICONS.map(str::to_owned).to_vec()
                })
                .renderer(Labels("icons-"))
                .required()
                .on_update("change", |_: &mut TreeGridDemo, cx| repaint(cx)),
            }),
            cases: Tabs::new("case", bails::lens!(TreeGridDemo => case))
                .design(Design::Pills)
                .label("cases")
                .with_children(tree_grid_view::Cases {
                    server_case: Container::new(tree_grid_view::cases::ServerCase {
                        taxa: TreeGrid::new(bails::lens!(TreeGridDemo => taxa), TreeOfLifeProvider)
                            .columns(tree_grid_view::cases::server_case::Taxa {
                                name: Column::new(fields!(Card: name)).header("name"),
                                scientific: Column::new(fields!(Card: scientific)).header("scientific"),
                                rank: Column::new(fields!(Card: rank)).header("rank"),
                                period: Column::new(fields!(Card: period)).header("period"),
                                lived: Column::new(fields!(Card: lived)).header("lived"),
                            })
                            .label("tree-of-life")
                            .select_branches()
                            .open_on_select()
                            .height(HEIGHT)
                            .resizable(resizing(&state.resize))
                            .icons(|state: &TreeGridDemo| icons(&state.icons))
                            .on_select(chosen)
                            .handle(SERVER_GRID),
                    }),
                    json_case: Container::new(tree_grid_view::cases::JsonCase {
                        json: TreeGrid::new(bails::lens!(TreeGridDemo => json), TreeOfLifeProvider)
                            .columns(tree_grid_view::cases::json_case::Json {
                                name: Column::new(fields!(Card: name)).header("name"),
                                scientific: Column::new(fields!(Card: scientific)).header("scientific"),
                                rank: Column::new(fields!(Card: rank)).header("rank"),
                                period: Column::new(fields!(Card: period)).header("period"),
                                lived: Column::new(fields!(Card: lived)).header("lived"),
                            })
                            .json()
                            .label("tree-of-life")
                            .select_branches()
                            .open_on_select()
                            .height(HEIGHT)
                            .resizable(resizing(&state.resize))
                            .icons(|state: &TreeGridDemo| icons(&state.icons))
                            .on_select(chosen)
                            .handle(JSON_GRID),
                    }),
                }),
            details: Container::new(tree_grid_view::Details {
                lineage: Container::new(tree_grid_view::details::Lineage {
                    taxa: ListView::new(
                        |state: &TreeGridDemo| state.lineage(),
                        |id: String| tree_grid_view::details::lineage::Taxa {
                            name: Label::new({
                                let id = id.clone();
                                move |_: &TreeGridDemo| TreeOfLife::get().by_id(&id).map(name).unwrap_or_default()
                            })
                            .set_attribute("aria-current", move |state: &TreeGridDemo| {
                                (state.selected.as_deref() == Some(id.as_str())).then_some("true")
                            }),
                        },
                    ),
                })
                .visible_when(|state: &TreeGridDemo| state.selected().is_some()),
                group: Container::new(tree_grid_view::details::Group {
                    rank: Label::new(told(TreeGridDemo::group, |card| card.rank)),
                    name: Label::new(told(TreeGridDemo::group, |card| card.name)),
                    scientific: Label::new(told(TreeGridDemo::group, |card| card.scientific))
                        .visible_when(scientific(TreeGridDemo::group)),
                    description: Label::new(told(TreeGridDemo::group, |card| card.description)),
                    period: Label::new(told(TreeGridDemo::group, |card| card.period)),
                    lived: Label::new(told(TreeGridDemo::group, |card| card.lived)),
                })
                .visible_when(|state: &TreeGridDemo| state.group().is_some()),
                species: Container::new(tree_grid_view::details::Species {
                    rank: Label::new(told(TreeGridDemo::species, |card| card.rank)),
                    name: Label::new(told(TreeGridDemo::species, |card| card.name)),
                    scientific: Label::new(told(TreeGridDemo::species, |card| card.scientific))
                        .visible_when(scientific(TreeGridDemo::species)),
                    description: Label::new(told(TreeGridDemo::species, |card| card.description)),
                    period: Label::new(told(TreeGridDemo::species, |card| card.period)),
                    lived: Label::new(told(TreeGridDemo::species, |card| card.lived)),
                })
                .visible_when(|state: &TreeGridDemo| state.species().is_some()),
                none: Container::empty().visible_when(|state: &TreeGridDemo| state.selected().is_none()),
            })
            .handle(DETAILS),
            font_awesome: FontAwesomeStyle,
        })
    }
}

//! The tree, `/tree`: the tree of life rendered on the server and loaded as JSON, side by side, with the card of the
//! group or the species selected beside them.

use antilia_widgets::{Dropdown, Tree, TreeState};
use bails::{Component, ComponentExt, Container, Form, Handle, Label, ListView, Page, PageContext, Result, template};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::tree_grid::{FontAwesomeStyle, ICONS, Labels, icons};
use crate::tree_of_life::{Card, EXPANDED, Taxon, TreeOfLife, TreeOfLifeProvider, name};

const SERVER: Handle = Handle::new();
const JSON: Handle = Handle::new();
const DETAILS: Handle = Handle::new();

#[template("tree.html")]
struct TreeView;

pub const HEIGHT: u32 = 480;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TreeDemo {
    pub frame: Frame,
    pub server: TreeState,
    pub json: TreeState,
    pub selected: Option<String>,
    pub icons: String,
}

impl Framed for TreeDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl TreeDemo {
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

fn told(
    which: fn(&TreeDemo) -> Option<&'static Taxon>,
    field: fn(Card) -> String,
) -> impl Fn(&TreeDemo) -> String + Send + Sync {
    move |state: &TreeDemo| which(state).map(|taxon| field(Card::of(taxon))).unwrap_or_default()
}

fn scientific(which: fn(&TreeDemo) -> Option<&'static Taxon>) -> impl Fn(&TreeDemo) -> bool + Send + Sync {
    move |state: &TreeDemo| which(state).is_some_and(|taxon| taxon.scientific.is_some())
}

/// The details of what a tree selected, shown again.
fn chosen(state: &mut TreeDemo, card: &Card, cx: &mut bails::EventContext<'_>) {
    state.selected = Some(card.id.to_owned());
    cx.add(&DETAILS);
}

/// The tree's page.
pub struct TreePage;

impl Page for TreePage {
    type Params = ();
    type State = TreeDemo;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<TreeDemo> {
        Ok(TreeDemo {
            frame: Frame::of(cx),
            server: TreeState::expanded(EXPANDED),
            json: TreeState::expanded(EXPANDED),
            selected: None,
            icons: ICONS[0].to_owned(),
        })
    }

    fn build(state: &TreeDemo) -> Box<dyn Component<TreeDemo>> {
        Box::new(TreeView {
            layout: demo(state.frame.notifications, Demo::shown_by("tree.rs")),
            options: Form::new(tree_view::Options {
                icons: Dropdown::new(bails::lens!(TreeDemo => icons), |_: &TreeDemo| {
                    ICONS.map(str::to_owned).to_vec()
                })
                .renderer(Labels("icons-"))
                .required()
                .on_update("change", |_: &mut TreeDemo, cx| {
                    cx.add(&SERVER);
                    cx.add(&JSON);
                }),
            }),
            server: Tree::new(bails::lens!(TreeDemo => server), TreeOfLifeProvider)
                .label("tree-of-life")
                .select_branches()
                .open_on_select()
                .height(HEIGHT)
                .icons(|state: &TreeDemo| icons(&state.icons))
                .on_select(chosen)
                .handle(SERVER),
            json: Tree::new(bails::lens!(TreeDemo => json), TreeOfLifeProvider)
                .json()
                .label("tree-of-life")
                .select_branches()
                .open_on_select()
                .height(HEIGHT)
                .icons(|state: &TreeDemo| icons(&state.icons))
                .on_select(chosen)
                .handle(JSON),
            details: Container::new(tree_view::Details {
                lineage: Container::new(tree_view::details::Lineage {
                    taxa: ListView::new(
                        |state: &TreeDemo| state.lineage(),
                        |id: String| tree_view::details::lineage::Taxa {
                            name: Label::new({
                                let id = id.clone();
                                move |_: &TreeDemo| TreeOfLife::get().by_id(&id).map(name).unwrap_or_default()
                            })
                            .set_attribute("aria-current", move |state: &TreeDemo| {
                                (state.selected.as_deref() == Some(id.as_str())).then_some("true")
                            }),
                        },
                    ),
                })
                .visible_when(|state: &TreeDemo| state.selected().is_some()),
                group: Container::new(tree_view::details::Group {
                    rank: Label::new(told(TreeDemo::group, |card| card.rank)),
                    name: Label::new(told(TreeDemo::group, |card| card.name)),
                    scientific: Label::new(told(TreeDemo::group, |card| card.scientific))
                        .visible_when(scientific(TreeDemo::group)),
                    description: Label::new(told(TreeDemo::group, |card| card.description)),
                    period: Label::new(told(TreeDemo::group, |card| card.period)),
                    lived: Label::new(told(TreeDemo::group, |card| card.lived)),
                })
                .visible_when(|state: &TreeDemo| state.group().is_some()),
                species: Container::new(tree_view::details::Species {
                    rank: Label::new(told(TreeDemo::species, |card| card.rank)),
                    name: Label::new(told(TreeDemo::species, |card| card.name)),
                    scientific: Label::new(told(TreeDemo::species, |card| card.scientific))
                        .visible_when(scientific(TreeDemo::species)),
                    description: Label::new(told(TreeDemo::species, |card| card.description)),
                    period: Label::new(told(TreeDemo::species, |card| card.period)),
                    lived: Label::new(told(TreeDemo::species, |card| card.lived)),
                })
                .visible_when(|state: &TreeDemo| state.species().is_some()),
                none: Container::empty().visible_when(|state: &TreeDemo| state.selected().is_none()),
            })
            .handle(DETAILS),
            font_awesome: FontAwesomeStyle,
        })
    }
}

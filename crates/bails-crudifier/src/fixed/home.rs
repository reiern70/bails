//! The home page, at `/`: a link to the page of each table the user may read, the time zone the forms' moments are on,
//! and the tables changed since the project was written, which have no pages.

use antilia_widgets::{Button, ButtonOptions, ButtonVariant, CollapsiblePanel, Dropdown};
use bails::model::Constant;
use bails::{Component, ComponentExt, Container, Form, Label, Lens, ListView, PageContext, lens, template};
use serde::{Deserialize, Serialize};

#[template("home.html")]
struct View;

/// The home page.
pub struct Page;

/// The home page's state: the time zone chosen, by its IANA name, the tables changed, and whether the panel
/// of each schema of the menu is expanded.
#[derive(Serialize, Deserialize)]
pub struct State {
    zone: String,
    changed: Vec<String>,
    expanded: Vec<bool>,
}

/// Whether the panel of the schema at a place of the menu is expanded.
struct Expanded(usize);

impl Lens<State> for Expanded {
    type Target = bool;

    fn get<'s>(&self, state: &'s State) -> Option<&'s bool> {
        state.expanded.get(self.0)
    }

    fn get_mut<'s>(&self, state: &'s mut State) -> Option<&'s mut bool> {
        state.expanded.get_mut(self.0)
    }
}

/// The schemas with a table the user may read, by their places in the menu.
fn schemas() -> Vec<usize> {
    (0..crate::MENU.len()).filter(|n| !tables(*n).is_empty()).collect()
}

/// The tables of the schema at `n` of the menu that the user may read, by their places in it.
fn tables(n: usize) -> Vec<usize> {
    let (_, tables) = crate::MENU[n];
    (0..tables.len())
        .filter(|m| crate::access::reads(tables[*m].0))
        .collect()
}

impl bails::Page for Page {
    type Params = ();
    type State = State;

    async fn init((): (), cx: &PageContext<'_>) -> bails::Result<State> {
        Ok(State {
            zone: crate::zone().name().to_owned(),
            changed: cx
                .extension::<crate::access::Changed>()
                .map(|changed| changed.0.clone())
                .unwrap_or_default(),
            expanded: vec![true; crate::MENU.len()],
        })
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(View {
            layout: crate::layout::layout(),
            drift: Container::new(view::Drift {
                tables: Label::new(|state: &State| state.changed.join(", ")),
            })
            .visible_when(|state: &State| !state.changed.is_empty()),
            schemas: ListView::new(
                |_: &State| schemas(),
                |n: usize| view::Schemas {
                    schema: CollapsiblePanel::new(Expanded(n), move |_: &State| crate::layout::text(crate::MENU[n].0))
                        .remember()
                        .with_children(view::schemas::Schema {
                            links: ListView::new(
                                move |_: &State| tables(n),
                                move |m: usize| {
                                    let (path, caption) = crate::MENU[n].1[m];
                                    view::schemas::schema::Links {
                                        link: Button::new(move |_: &State| {
                                            ButtonOptions::new(crate::layout::text(caption)).variant(ButtonVariant::Ghost)
                                        })
                                        .set_attribute("href", Constant(path.to_owned())),
                                    }
                                },
                            ),
                        }),
                },
            ),
            settings: Form::new(view::Settings {
                zone: Dropdown::new(lens!(State => zone), |_: &State| {
                    chrono_tz::TZ_VARIANTS
                        .iter()
                        .map(|zone| zone.name().to_owned())
                        .collect::<Vec<_>>()
                })
                .required(),
                choose: crate::layout::submit("choose-zone"),
            })
            .on_submit(|state: &mut State, cx| {
                if let Ok(mut visit) = cx.session::<crate::Visit>() {
                    visit.zone = Some(state.zone.clone());
                }
            }),
        })
    }
}

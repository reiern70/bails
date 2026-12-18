//! The home page, at `/`: a link to the page of each table the user may read, the time zone the forms' moments are on,
//! and the tables changed since the project was written, which have no pages.

use antilia_widgets::Dropdown;
use bails::model::Constant;
use bails::{Component, ComponentExt, Container, Form, Label, ListView, PageContext, lens, template};
use serde::{Deserialize, Serialize};

#[template("home.html")]
struct View;

/// The home page.
pub struct Page;

/// The home page's state: the time zone chosen, by its IANA name, and the tables changed.
#[derive(Serialize, Deserialize)]
pub struct State {
    zone: String,
    changed: Vec<String>,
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
                    schema: Label::new(move |_: &State| crate::MENU[n].0.to_owned()),
                    links: ListView::new(
                        move |_: &State| tables(n),
                        move |m: usize| {
                            let (path, caption) = crate::MENU[n].1[m];
                            view::schemas::Links {
                                link: Label::new(move |_: &State| caption.to_owned())
                                    .set_attribute("href", Constant(path.to_owned())),
                            }
                        },
                    ),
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

//! The home page, at `/`: a link to each table's page and to the audit log, the time zone the forms' moments are on,
//! signing out, and the tables changed since the project was written, which have no pages.

use bails::{Component, ComponentExt, Container, DropDownChoice, Form, Label, Link, PageContext, lens, template};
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
            drift: Container::new(view::Drift {
                tables: Label::new(|state: &State| state.changed.join(", ")),
            })
            .visible_when(|state: &State| !state.changed.is_empty()),
            settings: Form::new(view::Settings {
                zone: DropDownChoice::new(lens!(State => zone), |_: &State| {
                    chrono_tz::TZ_VARIANTS.iter().map(|zone| zone.name().to_owned()).collect()
                })
                .required(),
            })
            .on_submit(|state: &mut State, cx| {
                if let Ok(mut visit) = cx.session::<crate::Visit>() {
                    visit.zone = Some(state.zone.clone());
                }
            }),
            sign_out: Link::new(|_: &mut State, cx| {
                if let Ok(mut visit) = cx.session::<crate::Visit>() {
                    *visit = crate::Visit::default();
                }
                cx.renew_session();
                if let Err(error) = cx.redirect::<crate::sign_in::Page>(()) {
                    cx.fail(error);
                }
            }),
        })
    }
}

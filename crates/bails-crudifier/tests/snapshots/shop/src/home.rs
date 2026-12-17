//! The home page, at `/`: a link to each table's page, and the time zone the forms' moments are on.

use bails::{Component, DropDownChoice, Form, PageContext, lens, template};
use serde::{Deserialize, Serialize};

#[template("home.html")]
struct View;

/// The home page.
pub struct Page;

/// The home page's state: the time zone chosen, by its IANA name.
#[derive(Serialize, Deserialize)]
pub struct State {
    zone: String,
}

impl bails::Page for Page {
    type Params = ();
    type State = State;

    async fn init((): (), _cx: &PageContext<'_>) -> bails::Result<State> {
        Ok(State {
            zone: crate::zone().name().to_owned(),
        })
    }

    fn build(_state: &State) -> Box<dyn Component<State>> {
        Box::new(View {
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
        })
    }
}

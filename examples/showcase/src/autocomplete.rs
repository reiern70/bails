//! The auto-completes, `/autocomplete`.

use antilia_widgets::{Autocomplete, ChoiceProvider, MultiAutocomplete};
use bails::{
    Args, BoxFuture, Button, Component, ComponentExt, EventContext, Form, Label, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names::{self, COUNTRIES};
use crate::users::{self, User};

#[template("autocomplete.html")]
pub struct AutocompleteView;

/// The most suggestions a field shows.
const MAX: usize = 10;

/// The reviewer of the disabled field.
const REVIEWER: u32 = 1;

/// The markets of the disabled field.
const MARKETS: [&str; 3] = ["ES", "JP", "BR"];

#[derive(Default, Serialize, Deserialize)]
pub struct Autocompletes {
    pub frame: Frame,
    pub owner: Option<User>,
    pub team: Vec<User>,
    pub countries: Vec<String>,
    pub reviewer: Option<User>,
    pub markets: Vec<String>,
}

impl Framed for Autocompletes {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Autocompletes {
    /// The choices in words.
    pub fn choices(&self) -> String {
        let listed = |names: Vec<String>| {
            if names.is_empty() {
                text("autocomplete-nobody")
            } else {
                names.join(", ")
            }
        };
        let args = Args::new()
            .with("owner", listed(self.owner.iter().map(full_name).collect()))
            .with("team", listed(self.team.iter().map(full_name).collect()))
            .with(
                "countries",
                listed(self.countries.iter().map(|code| names::country(code)).collect()),
            );
        text_with("autocomplete-choices", &args)
    }
}

fn full_name(user: &User) -> String {
    format!("{} {}", user.first_name, user.last_name)
}

/// The users whose first or last name holds what was typed, by id.
struct UserChoices;

impl ChoiceProvider<Autocompletes> for UserChoices {
    type Choice = User;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a Autocompletes,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<User>>> {
        let found = users::found(term).into_iter().take(max).collect();
        Box::pin(async move { Ok(found) })
    }

    fn key(&self, user: &User) -> String {
        user.id.to_string()
    }

    fn label(&self, user: &User) -> String {
        full_name(user)
    }

    fn choice<'a>(
        &'a self,
        key: &'a str,
        _state: &'a Autocompletes,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Option<User>> {
        let found = key.parse().ok().and_then(users::user);
        Box::pin(async move { found })
    }
}

/// The countries whose name in the page's language holds what was typed, by name.
struct CountryChoices;

impl ChoiceProvider<Autocompletes> for CountryChoices {
    type Choice = String;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a Autocompletes,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<String>>> {
        let term = names::fold(term);
        let found = names::by_name(COUNTRIES, names::country)
            .into_iter()
            .filter(|code| names::fold(&names::country(code)).contains(&term))
            .take(max)
            .map(str::to_owned)
            .collect();
        Box::pin(async move { Ok(found) })
    }

    fn key(&self, code: &String) -> String {
        code.clone()
    }

    fn label(&self, code: &String) -> String {
        names::country(code)
    }

    fn choice<'a>(
        &'a self,
        key: &'a str,
        _state: &'a Autocompletes,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Option<String>> {
        let found = COUNTRIES.contains(&key).then(|| key.to_owned());
        Box::pin(async move { found })
    }
}

/// The auto-completes' page.
pub struct AutocompletePage;

impl Page for AutocompletePage {
    type Params = ();
    type State = Autocompletes;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Autocompletes> {
        Ok(Autocompletes {
            frame: Frame::of(cx),
            reviewer: users::user(REVIEWER),
            markets: MARKETS.map(str::to_owned).to_vec(),
            ..Autocompletes::default()
        })
    }

    fn build(state: &Autocompletes) -> Box<dyn Component<Autocompletes>> {
        Box::new(AutocompleteView {
            layout: demo(state.frame.notifications, Demo::shown_by("autocomplete.rs")),
            form: Form::new(autocomplete_view::Form {
                owner: Autocomplete::new(bails::lens!(Autocompletes => owner), UserChoices)
                    .required()
                    .max_choices(MAX)
                    .configure(|options| {
                        options.placeholder = Some(text("autocomplete-owner-placeholder"));
                        options.highlight_match = false;
                    })
                    .on_update("change", told)
                    .on_update_error(refused),
                team: MultiAutocomplete::new(bails::lens!(Autocompletes => team), UserChoices)
                    .max_choices(MAX)
                    .configure(|options| {
                        options.placeholder = Some(text("autocomplete-team-placeholder"));
                        options.highlight_match = false;
                    })
                    .on_update("change", told)
                    .on_update_error(refused),
                countries: MultiAutocomplete::new(bails::lens!(Autocompletes => countries), CountryChoices)
                    .max_choices(MAX)
                    .configure(|options| options.placeholder = Some(text("autocomplete-countries-placeholder")))
                    .on_update("change", told)
                    .on_update_error(refused),
                reviewer: Autocomplete::new(bails::lens!(Autocompletes => reviewer), UserChoices)
                    .enabled_when(|_: &Autocompletes| false),
                markets: MultiAutocomplete::new(bails::lens!(Autocompletes => markets), CountryChoices)
                    .enabled_when(|_: &Autocompletes| false),
                send: Button::new(|state: &mut Autocompletes, cx| {
                    let sent = text_with("sent", &Args::new().with("choices", state.choices()));
                    cx.info(sent);
                }),
            }),
            choices: Label::new(Autocompletes::choices).with_markup_id(),
        })
    }
}

/// Tells the choices by Ajax.
fn told(_state: &mut Autocompletes, cx: &mut EventContext<'_>) {
    cx.add("choices");
}

/// Tells the choices, kept, and why the change was refused.
fn refused(_state: &mut Autocompletes, cx: &mut EventContext<'_>) {
    cx.add("choices");
    cx.add("notifications");
}

//! The auto-completes, `/autocomplete`.

use antilia_widgets::{
    Autocomplete, AutocompleteAction, ChoiceProvider, FindAutocomplete, MultiAutocomplete, SearchAutocomplete,
};
use bails::{
    Args, BoxFuture, Button, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Link, ListView,
    Page, PageContext, Result, TrustedHtml, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};
use crate::names::{self, COUNTRIES};
use crate::tree_grid::FontAwesomeStyle;
use crate::users::{self, User};

const CALLING: Handle = Handle::new();
const VISITS: Handle = Handle::new();
const SEARCHED: Handle = Handle::new();
const CHOICES: Handle = Handle::new();

#[template("autocomplete.html")]
pub struct AutocompleteView;

/// The most suggestions a field shows.
const MAX: usize = 10;

/// The reviewer of the disabled field.
const REVIEWER: u32 = 1;

/// The markets of the disabled field.
const MARKETS: [&str; 3] = ["ES", "JP", "BR"];

/// The most characters of the search box.
pub const SEARCH_MAX_LENGTH: u32 = 40;

/// The row of a suggested user.
const USER_ROW: &str =
    "<span class=\"ac-user\"><b>{{firstName}} {{lastName}}</b><small>{{city}}, {{countryName}}</small></span>";

/// The row of a user the search box suggests, the part that matches marked.
const SEARCH_ROW: &str =
    "<span class=\"ac-user\"><b>{{@labelMatch}}</b><small>{{city}}, {{countryName}}</small></span>";

/// The row of a suggested country, the part that matches marked.
const COUNTRY_ROW: &str = "<span class=\"ac-country\"><span class=\"ac-flag\" aria-hidden=\"true\">{{flag}}</span>\
                           <span>{{@labelMatch}}</span></span>";

const INFO_ICON: &str = "<i class=\"fa-solid fa-circle-info\" aria-hidden=\"true\"></i>";

const CALL_ICON: &str = "<i class=\"fa-solid fa-phone\" aria-hidden=\"true\"></i>";

/// The tooltip of the (i) of a user.
const USER_TOOLTIP: &str = "<span class=\"ac-info\"><b>{{firstName}} {{lastName}}</b>\
     <span>{{address}}, {{city}}, {{countryName}}</span>\
     <span><i class=\"fa-solid fa-mobile-screen\" aria-hidden=\"true\"></i> {{cellPhone}}</span>\
     <span><i class=\"fa-solid fa-phone\" aria-hidden=\"true\"></i> {{homePhone}}</span>\
     <span><i class=\"fa-solid fa-cake-candles\" aria-hidden=\"true\"></i> {{born}}</span></span>";

#[derive(Default, Serialize, Deserialize)]
pub struct Autocompletes {
    pub frame: Frame,
    pub owner: Option<User>,
    pub team: Vec<User>,
    pub countries: Vec<String>,
    pub reviewer: Option<User>,
    pub markets: Vec<String>,
    /// The countries found, in the list below the find bar.
    pub visits: Vec<String>,
    /// The text searched for.
    pub query: String,
    /// The user whose phone was clicked last.
    pub calling: Option<User>,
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

    /// What the search box sent and how many users match it; empty before it sent anything.
    pub fn searched(&self) -> String {
        if self.query.is_empty() {
            return String::new();
        }
        let args = Args::new()
            .with("query", self.query.clone())
            .with("count", users::found(&self.query).len());
        text_with("autocomplete-searched", &args)
    }

    /// Whom the phone at the end of a row calls.
    pub fn called(&self) -> String {
        self.calling.as_ref().map_or_else(String::new, |user| {
            let args = Args::new()
                .with("name", full_name(user))
                .with("phone", user.cell_phone.clone());
            text_with("autocomplete-calling", &args)
        })
    }
}

fn full_name(user: &User) -> String {
    format!("{} {}", user.first_name, user.last_name)
}

/// The flag of the country `code`, as the letters a font draws as one.
fn flag(code: &str) -> String {
    code.bytes()
        .filter_map(|letter| char::from_u32(0x1_F1E6 + u32::from(letter.checked_sub(b'A')?)))
        .collect()
}

/// The (i) at the end of a user's row, whose tooltip tells more of them.
fn info() -> AutocompleteAction {
    AutocompleteAction::new("info", TrustedHtml::trust(INFO_ICON))
        .tooltip(TrustedHtml::trust(USER_TOOLTIP))
        .label(text_with("autocomplete-info", &Args::new().with("name", "{0}")))
}

/// The phone at the end of a user's row, which the server hears.
fn call() -> AutocompleteAction {
    AutocompleteAction::new("call", TrustedHtml::trust(CALL_ICON))
        .label(text_with("autocomplete-call", &Args::new().with("name", "{0}")))
}

/// Tells whom the phone clicked calls.
fn calls(state: &mut Autocompletes, _action: &str, user: User, cx: &mut EventContext<'_>) {
    state.calling = Some(user);
    cx.add(&CALLING);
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

    fn field(&self, user: &User, name: &str) -> Option<String> {
        Some(match name {
            "firstName" => user.first_name.clone(),
            "lastName" => user.last_name.clone(),
            "address" => user.address.clone(),
            "city" => user.city.clone(),
            "countryName" => names::country(&user.country),
            "cellPhone" => user.cell_phone.clone(),
            "homePhone" => user.home_phone.clone(),
            "born" => user.born?.to_string(),
            _ => return None,
        })
    }
}

/// The countries whose name in the page's language holds what was typed, by name, but those `left_out` says.
struct CountryChoices {
    left_out: fn(&Autocompletes) -> &[String],
}

impl CountryChoices {
    fn all() -> Self {
        CountryChoices { left_out: |_| &[] }
    }

    /// The countries not in the list of those to visit yet.
    fn not_listed() -> Self {
        CountryChoices {
            left_out: |state| &state.visits,
        }
    }
}

impl ChoiceProvider<Autocompletes> for CountryChoices {
    type Choice = String;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        state: &'a Autocompletes,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<String>>> {
        let term = names::fold(term);
        let left_out = (self.left_out)(state);
        let found = names::by_name(COUNTRIES, names::country)
            .into_iter()
            .filter(|code| !left_out.iter().any(|left| left == code))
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

    fn field(&self, code: &String, name: &str) -> Option<String> {
        (name == "flag").then(|| flag(code))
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
                    .row(TrustedHtml::trust(USER_ROW))
                    .action(info())
                    .action(call())
                    .on_action(calls)
                    .on_update("change", told)
                    .on_update_error(refused),
                team: MultiAutocomplete::new(bails::lens!(Autocompletes => team), UserChoices)
                    .max_choices(MAX)
                    .configure(|options| {
                        options.placeholder = Some(text("autocomplete-team-placeholder"));
                        options.highlight_match = false;
                    })
                    .row(TrustedHtml::trust(USER_ROW))
                    .action(info())
                    .action(call())
                    .on_action(calls)
                    .on_update("change", told)
                    .on_update_error(refused),
                countries: MultiAutocomplete::new(bails::lens!(Autocompletes => countries), CountryChoices::all())
                    .max_choices(MAX)
                    .configure(|options| {
                        options.placeholder = Some(text("autocomplete-countries-placeholder"));
                        options.highlight_match = true;
                        options.min_length = Some(0);
                    })
                    .row(TrustedHtml::trust(COUNTRY_ROW))
                    .on_update("change", told)
                    .on_update_error(refused),
                reviewer: Autocomplete::new(bails::lens!(Autocompletes => reviewer), UserChoices)
                    .row(TrustedHtml::trust(USER_ROW))
                    .enabled_when(|_: &Autocompletes| false),
                markets: MultiAutocomplete::new(bails::lens!(Autocompletes => markets), CountryChoices::all())
                    .row(TrustedHtml::trust(COUNTRY_ROW))
                    .enabled_when(|_: &Autocompletes| false),
                visit_find: FindAutocomplete::new(
                    CountryChoices::not_listed(),
                    |state: &mut Autocompletes, code: String, cx: &mut EventContext<'_>| {
                        if !state.visits.contains(&code) {
                            state.visits.push(code);
                        }
                        cx.add(&VISITS);
                    },
                )
                .max_choices(MAX)
                .configure(|options| {
                    options.placeholder = Some(text("autocomplete-visits-placeholder"));
                    options.highlight_match = true;
                    options.min_length = Some(0);
                })
                .row(TrustedHtml::trust(COUNTRY_ROW)),
                visits: Container::new(autocomplete_view::form::Visits {
                    visit: ListView::new(
                        |state: &Autocompletes| state.visits.clone(),
                        |code: String| {
                            let (flagged, named, labelled) = (code.clone(), code.clone(), code.clone());
                            autocomplete_view::form::visits::Visit {
                                flag: Label::new(move |_: &Autocompletes| flag(&flagged)),
                                name: Label::new(move |_: &Autocompletes| names::country(&named)),
                                remove: Link::new(move |state: &mut Autocompletes, cx| {
                                    state.visits.retain(|visit| *visit != code);
                                    cx.add(&VISITS);
                                })
                                .set_attribute(
                                    "aria-label",
                                    move |_: &Autocompletes| {
                                        text_with(
                                            "antilia-dropdown-remove",
                                            &Args::new().with("choice", names::country(&labelled)),
                                        )
                                    },
                                ),
                            }
                        },
                    ),
                    none: Container::empty().visible_when(|state: &Autocompletes| state.visits.is_empty()),
                })
                .handle(VISITS),
                send: Button::new(|state: &mut Autocompletes, cx| {
                    let sent = text_with("sent", &Args::new().with("choices", state.choices()));
                    cx.info(sent);
                }),
            }),
            search_form: Form::new(autocomplete_view::SearchForm {
                search: SearchAutocomplete::new(bails::lens!(Autocompletes => query), UserChoices)
                    .max_choices(MAX)
                    .submit_on_choose()
                    .configure(|options| {
                        options.placeholder = Some(text("autocomplete-search-placeholder"));
                        options.highlight_match = true;
                        options.max_length = Some(SEARCH_MAX_LENGTH);
                    })
                    .row(TrustedHtml::trust(SEARCH_ROW))
                    .action(info()),
                search_send: Button::new(|_: &mut Autocompletes, cx| cx.add(&SEARCHED)),
                searched: Label::new(Autocompletes::searched).handle(SEARCHED),
            }),
            choices: Label::new(Autocompletes::choices).handle(CHOICES),
            calling: Label::new(Autocompletes::called)
                .visible_when(|state: &Autocompletes| state.calling.is_some())
                .with_placeholder()
                .handle(CALLING),
            font_awesome: FontAwesomeStyle,
        })
    }
}

/// Tells the choices by Ajax.
fn told(_state: &mut Autocompletes, cx: &mut EventContext<'_>) {
    cx.add(&CHOICES);
}

/// Tells the choices, kept, and why the change was refused.
fn refused(_state: &mut Autocompletes, cx: &mut EventContext<'_>) {
    cx.add(&CHOICES);
    cx.add(&NOTIFICATIONS);
}

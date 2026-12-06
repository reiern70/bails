//! The booking form: a hotel's guests book a room in one form whose inputs are those of Advanced Widgets in Bails
//! (#64), drawn in the browser by `@antilia/core` over the form controls the server writes:
//!
//! - the guest, an auto-complete whose choices the server finds among the hotel's guests as the user types, and the
//!   companions, an auto-complete of several;
//! - the country, a drop-down whose choices are in groups, one per continent, and the room, a drop-down of choices
//!   read from the page's state;
//! - the extras, a drop-down of several, shown as chips;
//! - the arrival, a date picker, which takes no date before the hotel opens, and the airport pickup, a date and time
//!   picker, which tells the summary at once by Ajax;
//! - the wishes, chips typed in or chosen among those suggested.
//!
//! Each converts and checks what it is sent, and shows its error on its control; the form posts with or without the
//! client. The page's theme, one of those of Advanced Widgets or the browser's, is chosen in a `ThemeChoice`, and its
//! look, Antilia's, Bootstrap's or daisyUI's, in a `LookChoice` (#223). Both are kept in the page's state and written
//! on its `<body>`, which an Ajax answer updates whole when they change: the inputs go on in the new theme and look
//! (#104). A theme or a look made of a framework of CSS needs the framework's own style sheet, which the page loads
//! before the others; a choice that needs another framework, or none, loads the page anew, since an Ajax answer adds
//! style sheets after the others and takes none away (`frameworks`).
//!
//! `main.rs` serves the application on Axum, and `tests/booking.rs` drives it with the tester.

use antilia_widgets::{
    Autocomplete, Chips, ChoiceProvider, DatePicker, Dropdown, Look, LookChoice, LookExt, MultiAutocomplete,
    MultiDropdown, Theme, ThemeChoice, WidgetTextsExt, WidgetsExt,
};
use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::form::{Range, ValidationError};
use bails::{
    App, AppBuilder, BoxFuture, Button, Child, Children, Component, ComponentExt, EventContext, FeedbackPanel, Form,
    Head, Label, Markup, Mode, Page, PageContext, RenderContext, Result, Texts, WithChildren, lens, template,
};
use chrono::{NaiveDate, NaiveDateTime};
use frameworks::{Frameworks, FrameworksExt};
use serde::{Deserialize, Serialize};

#[template("page.html")]
struct PageView;

/// The page's style sheet, served by the application with a hash of its content in its URL.
pub static STYLE: Asset = Asset::new(
    "booking/page.css",
    "text/css; charset=utf-8",
    include_bytes!("page.css"),
);

/// A guest of the hotel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    /// Its number, the key the form sends.
    pub id: u32,
    /// Its name.
    pub name: String,
}

/// The names of the hotel's guests, the guest of number `n` the `n`-th.
pub const GUESTS: [&str; 24] = [
    "Ana Pérez",
    "Andrés Gil",
    "Beatriz Soto",
    "Carlos Ruiz",
    "Diana Vega",
    "Eduardo Lima",
    "Elena Castro",
    "Fernando Díaz",
    "Gabriela Ortiz",
    "Héctor Navarro",
    "Inés Molina",
    "Jorge Herrera",
    "Juana Ríos",
    "Laura Méndez",
    "Luis Mora",
    "Mariana Paz",
    "Miguel Rojas",
    "Natalia Cruz",
    "Óscar Romero",
    "Pedro Salas",
    "Rosa Aguilar",
    "Santiago León",
    "Sofía Guerrero",
    "Tomás Rivas",
];

/// The guest of number `id`, if there is one.
pub fn guest(id: u32) -> Option<Guest> {
    let name = GUESTS.get(usize::try_from(id).ok()?.checked_sub(1)?)?;
    Some(Guest {
        id,
        name: (*name).to_owned(),
    })
}

/// `text` without case and accents, as the guests are searched.
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'Á' => 'a',
            'é' | 'É' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'Ó' => 'o',
            'ú' | 'Ú' | 'ü' => 'u',
            'ñ' | 'Ñ' => 'n',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// The hotel's guests, as a database would find them: those whose names have what was typed, regardless of case and
/// accents, and the one of a number.
pub struct Guests;

impl<S: Sync> ChoiceProvider<S> for Guests {
    type Choice = Guest;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        _state: &'a S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<Guest>>> {
        let term = fold(term);
        let found = (1..=GUESTS.len() as u32)
            .filter_map(guest)
            .filter(|guest| fold(&guest.name).contains(&term))
            .take(max)
            .collect();
        Box::pin(async move { Ok(found) })
    }

    fn key(&self, guest: &Guest) -> String {
        guest.id.to_string()
    }

    fn label(&self, guest: &Guest) -> String {
        guest.name.clone()
    }

    fn choice<'a>(&'a self, key: &'a str, _state: &'a S, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<Guest>> {
        let found = key.parse().ok().and_then(guest);
        Box::pin(async move { found })
    }
}

/// A country, in the group of its continent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Country {
    /// Its code, the option's value.
    pub code: &'static str,
    /// Its name.
    pub name: &'static str,
    /// Its continent, its group.
    pub continent: &'static str,
}

/// The countries the drop-down offers, by continent.
pub const COUNTRIES: [Country; 8] = [
    Country {
        code: "AR",
        name: "Argentina",
        continent: "America",
    },
    Country {
        code: "CR",
        name: "Costa Rica",
        continent: "America",
    },
    Country {
        code: "PA",
        name: "Panamá",
        continent: "America",
    },
    Country {
        code: "DE",
        name: "Deutschland",
        continent: "Europe",
    },
    Country {
        code: "ES",
        name: "España",
        continent: "Europe",
    },
    Country {
        code: "FR",
        name: "France",
        continent: "Europe",
    },
    Country {
        code: "JP",
        name: "Japan",
        continent: "Asia",
    },
    Country {
        code: "KR",
        name: "Korea",
        continent: "Asia",
    },
];

/// The country of `code`, if the drop-down offers it.
pub fn country(code: &str) -> Option<Country> {
    COUNTRIES.into_iter().find(|country| country.code == code)
}

/// The day the hotel opens: the arrival is on it or after.
pub fn opening() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, 1).expect("a date")
}

/// The extras the drop-down of several offers.
pub const EXTRAS: [&str; 5] = ["Breakfast", "Parking", "Late check-out", "Spa", "Airport transfer"];

/// The wishes the chips suggest.
pub const WISHES: [&str; 6] = [
    "Quiet room",
    "High floor",
    "Sea view",
    "Extra pillows",
    "Crib",
    "Vegan breakfast",
];

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Booking {
    /// The page's theme.
    pub theme: Theme,
    /// The page's look.
    pub look: Look,
    /// The frameworks of CSS whose style sheets the page loaded, for its theme and its look.
    pub shown: Frameworks,
    /// The rooms free, of which the drop-down offers one.
    pub rooms: Vec<String>,
    /// The guest who books.
    pub guest: Option<Guest>,
    /// The guests who come along.
    pub companions: Vec<Guest>,
    /// The code of the guest's country.
    pub country: Option<String>,
    /// The room.
    pub room: Option<String>,
    /// The extras.
    pub extras: Vec<String>,
    /// The day of arrival.
    pub arrival: Option<NaiveDate>,
    /// When the guest is picked up at the airport.
    pub pickup: Option<NaiveDateTime>,
    /// What the guest wishes.
    pub wishes: Vec<String>,
    /// Whether it is booked.
    pub booked: bool,
}

impl Booking {
    /// What is booked, in a sentence.
    pub fn summary(&self) -> String {
        if !self.booked && self.pickup.is_none() {
            return "Nothing yet.".to_owned();
        }
        let mut parts = Vec::new();
        if let Some(guest) = &self.guest {
            parts.push(guest.name.clone());
        }
        if !self.companions.is_empty() {
            let names: Vec<&str> = self.companions.iter().map(|guest| guest.name.as_str()).collect();
            parts.push(format!("with {}", names.join(", ")));
        }
        if let Some(country) = self.country.as_deref().and_then(country) {
            parts.push(format!("from {}", country.name));
        }
        if let Some(room) = &self.room {
            parts.push(format!("in the {room}"));
        }
        if let Some(arrival) = self.arrival {
            parts.push(format!("arriving {arrival}"));
        }
        if let Some(pickup) = self.pickup {
            parts.push(format!("picked up {}", pickup.format("%Y-%m-%d %H:%M")));
        }
        if !self.extras.is_empty() {
            parts.push(format!("extras: {}", self.extras.join(", ")));
        }
        if !self.wishes.is_empty() {
            parts.push(format!("wishes: {}", self.wishes.join(", ")));
        }
        parts.join("; ")
    }
}

/// The page, at `/`.
pub struct BookingPage;

impl Page for BookingPage {
    type Params = ();
    type State = Booking;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Booking> {
        Ok(Booking {
            theme: Theme::BROWSER,
            look: Look::ANTILIA,
            shown: Frameworks::of(Some(&Theme::BROWSER), Some(&Look::ANTILIA)),
            rooms: vec!["Garden room".into(), "Sea suite".into(), "Attic".into()],
            extras: vec!["Breakfast".into()],
            ..Booking::default()
        })
    }

    fn build(_booking: &Booking) -> Box<dyn Component<Booking>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                theme: ThemeChoice::updating(lens!(Booking => theme), Theme::all(), chosen),
                look: LookChoice::updating(lens!(Booking => look), Look::all(), chosen),
                messages: FeedbackPanel::new(),
                form: Form::new(page_view::page::Form {
                    guest: Autocomplete::new(lens!(Booking => guest), Guests)
                        .required()
                        .max_choices(8),
                    companions: MultiAutocomplete::new(lens!(Booking => companions), Guests),
                    country: Dropdown::new(lens!(Booking => country), |_: &Booking| {
                        let mut codes: Vec<Option<String>> = vec![None];
                        codes.extend(COUNTRIES.iter().map(|country| Some(country.code.to_owned())));
                        codes
                    })
                    .renderer((
                        |code: &Option<String>| code.clone().unwrap_or_default(),
                        |code: &Option<String>| {
                            code.as_deref()
                                .and_then(country)
                                .map_or("", |country| country.name)
                                .to_owned()
                        },
                    ))
                    .groups(|code: &Option<String>| {
                        code.as_deref()
                            .and_then(country)
                            .map(|country| country.continent.to_owned())
                    })
                    .required(),
                    room: Dropdown::new(lens!(Booking => room), |booking: &Booking| {
                        let mut rooms: Vec<Option<String>> = vec![None];
                        rooms.extend(booking.rooms.iter().cloned().map(Some));
                        rooms
                    })
                    .renderer((
                        |room: &Option<String>| room.clone().unwrap_or_default(),
                        |room: &Option<String>| room.clone().unwrap_or_default(),
                    )),
                    extras: MultiDropdown::new(lens!(Booking => extras), |_: &Booking| {
                        EXTRAS.iter().map(|extra| (*extra).to_owned()).collect::<Vec<_>>()
                    }),
                    arrival: DatePicker::new(lens!(Booking => arrival))
                        .required()
                        .validator(Range::min(opening()))
                        .configure(|options| options.min = Some(opening().to_string())),
                    pickup: DatePicker::new(lens!(Booking => pickup))
                        .configure(|options| options.minute_step = Some(15))
                        .on_update("change", |_: &mut Booking, cx| cx.add("page:summary")),
                    wishes: Chips::new(lens!(Booking => wishes))
                        .suggestions(|_: &Booking| WISHES.iter().map(|wish| (*wish).to_owned()).collect::<Vec<_>>())
                        .validator(|wish: &String| {
                            if wish.chars().count() > 30 {
                                Err(ValidationError::new("too-long").with("max", 30))
                            } else {
                                Ok(())
                            }
                        }),
                    book: Button::new(|booking: &mut Booking, cx| {
                        booking.booked = true;
                        cx.success("Booked.");
                    }),
                }),
                summary: Label::new(Booking::summary),
            })
            .look(|booking: &Booking| booking.look)
            .theme(|booking: &Booking| booking.theme.clone())
            .brings(Frameworks::styles),
        })
    }
}

/// Shows the theme or the look chosen: the page loads anew when they need the style sheets of other frameworks than
/// those it loaded, which go before the others; else the answer updates its `<body>` whole.
fn chosen(booking: &mut Booking, cx: &mut EventContext<'_>) {
    if booking.shown.follow(Some(&booking.theme), Some(&booking.look)) {
        cx.add("");
    } else {
        cx.add("page");
    }
}

/// The page's `<body>`, which asks for the page's style sheet; [`LookExt::look`] puts it in the page's look and under
/// its theme. The answer to a theme or a look chosen updates it whole: the client morphs it, and leaves the inputs
/// alone, since their versions stay the same; they go on in the new theme and look.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Booking>> Component<Booking> for Body<C> {
    fn render(&self, markup: &Markup, booking: &Booking, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, booking)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _booking: &Booking, id: &str) -> Option<Child<'a, Booking>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _booking: &Booking,
        visit: &mut dyn FnMut(&str, Child<'_, Booking>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _booking: &Booking, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and the page's, and has the widgets' texts in
/// English.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .build()
        .expect("the widgets' texts read");
    App::builder()
        .mount::<BookingPage>("/")
        .texts(texts)
        .widgets()
        .frameworks()
        .asset(&STYLE)
        .mode(mode)
}

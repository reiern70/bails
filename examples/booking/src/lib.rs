//! The booking form: a hotel's guests book a room in one form whose inputs are those of Advanced Widgets in Bails
//! (#64): the auto-completes, the chips and the drop-downs drawn by the server, with Bails' own modules (#229), the
//! date pickers in the browser by `@antilia/core`, over the form controls the server writes:
//!
//! - the guest, an auto-complete whose choices the server finds among the hotel's guests as the user types, and the
//!   companions, an auto-complete of several;
//! - the country, a drop-down whose choices are in groups, one per continent, and the room, a drop-down of choices
//!   read from the page's state;
//! - the extras, a drop-down of several, shown as chips;
//! - the arrival, a date picker, which takes no date before the hotel opens, and the airport pickup, a date and time
//!   picker, which tells the summary at once by Ajax;
//! - the wishes, chips typed in or chosen among those suggested, which the page searches itself.
//!
//! Each converts and checks what it is sent, and shows its error on its control; the form posts with or without the
//! client. The page's theme, one of those of Advanced Widgets or the browser's, is chosen in a `ThemeChoice`, and its
//! look, Antilia's, Bootstrap's or daisyUI's, in a `LookChoice` (#223). Both are kept in the page's state and written
//! on its `<body>`, which an Ajax answer updates whole when they change: the inputs go on in the new theme and look
//! (#104). A theme or a look made of a framework of CSS needs the framework's own style sheet, which the page loads
//! before the others; a choice that needs another framework, or none, loads the page anew, since an Ajax answer adds
//! style sheets after the others and takes none away (`frameworks`).
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own, in the language the
//! browser's `Accept-Language` chooses (#224): the page's, the labels of the fields in the messages of their checks,
//! the names of the countries, their continents, the rooms, the extras and the wishes suggested, and the summary. The
//! form keeps a choice as a word of its own, `sea`, and shows its text, `room-sea`. The summary, a sentence put
//! together of texts (#364), and the countries' groups and the choices' labels, whose functions are given the choice
//! alone (#264), read their texts from the request being answered.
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
    App, AppBuilder, Args, BoxFuture, Button, Child, Children, Component, ComponentExt, EventContext, FeedbackPanel,
    Form, Head, Label, Markup, Mode, Page, PageContext, RenderContext, Result, Texts, WithChildren, current, lens,
    template,
};
use chrono::{NaiveDate, NaiveDateTime};
use frameworks::{Frameworks, FrameworksExt};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt, SiteLook};

#[template("page.html")]
struct PageView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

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
    /// Its code, the option's value; its name is the text `country-<code>`, `country-PA`.
    pub code: &'static str,
    /// Its continent, its group; its name is the text `continent-<continent>`, `continent-america`.
    pub continent: &'static str,
}

impl Country {
    /// The country's name, in the request's language.
    pub fn name(self) -> String {
        text(&format!("country-{}", self.code), &Args::new())
    }
}

/// The countries the drop-down offers, by continent.
pub const COUNTRIES: [Country; 8] = [
    Country {
        code: "AR",
        continent: "america",
    },
    Country {
        code: "CR",
        continent: "america",
    },
    Country {
        code: "PA",
        continent: "america",
    },
    Country {
        code: "DE",
        continent: "europe",
    },
    Country {
        code: "ES",
        continent: "europe",
    },
    Country {
        code: "FR",
        continent: "europe",
    },
    Country {
        code: "JP",
        continent: "asia",
    },
    Country {
        code: "KR",
        continent: "asia",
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

/// The rooms free when the page starts, each shown with its text `room-<room>`, `room-sea`.
pub const ROOMS: [&str; 3] = ["garden", "sea", "attic"];

/// The extras the drop-down of several offers, each shown with its text `extra-<extra>`, `extra-spa`.
pub const EXTRAS: [&str; 5] = ["breakfast", "parking", "late-check-out", "spa", "airport-transfer"];

/// The wishes the chips suggest, each its text `wish-<wish>`, `wish-crib`, in the request's language: a wish is what
/// the guest typed or chose, in their words.
pub const WISHES: [&str; 6] = [
    "quiet-room",
    "high-floor",
    "sea-view",
    "extra-pillows",
    "crib",
    "vegan-breakfast",
];

/// The application's text `key` with `args`, in the language of the request being answered: what the summary shows, a
/// sentence of parts that are texts of their own, put together, which a `Text`'s arguments cannot hold yet (#364); and
/// the countries' groups and the choices' labels, whose functions are given the choice alone (#264). The key itself
/// when there is no such text, which the tests' check of the texts rules out.
fn text(key: &str, args: &Args) -> String {
    current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Booking {
    /// The page's theme.
    pub theme: Theme,
    /// The page's look.
    pub look: Look,
    /// The frameworks of CSS whose style sheets the page loaded, for its theme and its look.
    pub shown: Frameworks,
    /// The rooms free, of which the drop-down offers one, of [`ROOMS`].
    pub rooms: Vec<String>,
    /// The guest who books.
    pub guest: Option<Guest>,
    /// The guests who come along.
    pub companions: Vec<Guest>,
    /// The code of the guest's country.
    pub country: Option<String>,
    /// The room.
    pub room: Option<String>,
    /// The extras, of [`EXTRAS`].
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
    /// What is booked, in a sentence, in the request's language.
    pub fn summary(&self) -> String {
        if !self.booked && self.pickup.is_none() {
            return text("nothing-booked", &Args::new());
        }
        let part = |key: &str, name: &'static str, value: String| text(key, &Args::new().with(name, value));
        let mut parts = Vec::new();
        if let Some(guest) = &self.guest {
            parts.push(guest.name.clone());
        }
        if !self.companions.is_empty() {
            let names: Vec<&str> = self.companions.iter().map(|guest| guest.name.as_str()).collect();
            parts.push(part("summary-with", "names", names.join(", ")));
        }
        if let Some(country) = self.country.as_deref().and_then(country) {
            parts.push(part("summary-from", "country", country.name()));
        }
        if let Some(room) = &self.room {
            parts.push(part("summary-room", "room", worded("room", room)));
        }
        // A date is an argument of its own, which the texts write in the request's locale (#244).
        if let Some(arrival) = self.arrival {
            parts.push(text("summary-arriving", &Args::new().with("date", arrival)));
        }
        if let Some(pickup) = self.pickup {
            parts.push(text("summary-pickup", &Args::new().with("when", pickup)));
        }
        if !self.extras.is_empty() {
            let extras: Vec<String> = self.extras.iter().map(|extra| worded("extra", extra)).collect();
            parts.push(part("summary-extras", "extras", extras.join(", ")));
        }
        if !self.wishes.is_empty() {
            parts.push(part("summary-wishes", "wishes", self.wishes.join(", ")));
        }
        parts.join("; ")
    }
}

/// The page, at `/`.
pub struct BookingPage;

impl Page for BookingPage {
    type Params = ();
    type State = Booking;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Booking> {
        // In the theme and the look the visitor chose on the examples' site, else the browser's and Antilia's.
        let chosen = SiteLook::of(cx);
        Ok(Booking {
            shown: Frameworks::of(Some(&chosen.theme), Some(&chosen.look)),
            theme: chosen.theme,
            look: chosen.look,
            rooms: ROOMS.iter().map(|room| (*room).to_owned()).collect(),
            extras: vec!["breakfast".into()],
            ..Booking::default()
        })
    }

    fn build(_booking: &Booking) -> Box<dyn Component<Booking>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                // The page keeps its own theme and look, which the bar shows and changes too.
                site_bar: SiteBar::new().keeps(lens!(Booking => theme), lens!(Booking => look)),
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
                                .map_or_else(String::new, Country::name)
                        },
                    ))
                    .groups(|code: &Option<String>| {
                        code.as_deref()
                            .and_then(country)
                            .map(|country| worded("continent", country.continent))
                    })
                    .required(),
                    room: Dropdown::new(lens!(Booking => room), |booking: &Booking| {
                        let mut rooms: Vec<Option<String>> = vec![None];
                        rooms.extend(booking.rooms.iter().cloned().map(Some));
                        rooms
                    })
                    .renderer((
                        |room: &Option<String>| room.clone().unwrap_or_default(),
                        |room: &Option<String>| room.as_deref().map_or_else(String::new, |room| worded("room", room)),
                    )),
                    extras: MultiDropdown::new(lens!(Booking => extras), |_: &Booking| {
                        EXTRAS.iter().map(|extra| (*extra).to_owned()).collect::<Vec<_>>()
                    })
                    .renderer((|extra: &String| extra.clone(), |extra: &String| worded("extra", extra))),
                    arrival: DatePicker::new(lens!(Booking => arrival))
                        .required()
                        .validator(Range::min(opening()))
                        .configure(|options| options.min = Some(opening().to_string())),
                    pickup: DatePicker::new(lens!(Booking => pickup))
                        .configure(|options| options.minute_step = Some(15))
                        .on_update("change", |_: &mut Booking, cx| cx.add("page:summary")),
                    wishes: Chips::new(lens!(Booking => wishes))
                        .suggestions(|_: &Booking| WISHES.iter().map(|wish| worded("wish", wish)).collect::<Vec<_>>())
                        .validator(|wish: &String| {
                            if wish.chars().count() > 30 {
                                Err(ValidationError::new("too-long").with("max", 30))
                            } else {
                                Ok(())
                            }
                        }),
                    book: Button::new(|booking: &mut Booking, cx| {
                        booking.booked = true;
                        let booked = cx.text("booked").unwrap_or_else(|_| "booked".to_owned());
                        cx.success(booked);
                    }),
                }),
                summary: Label::new(Booking::summary).with_markup_id(),
            })
            .look(|booking: &Booking| booking.look)
            .theme(|booking: &Booking| booking.theme.clone())
            .brings(Frameworks::styles)
            .with_markup_id(),
        })
    }
}

/// The text `<prefix>-<word>` of a choice kept as a word, `room-sea` of the room `sea`, in the request's language.
fn worded(prefix: &str, word: &str) -> String {
    text(&format!("{prefix}-{word}"), &Args::new())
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
/// paths in the page. It serves the widgets' scripts and style sheets, and the page's, and their texts with the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// The application's texts, in English, Spanish, French and German, English being the default: the names of the
/// choices, the summary's, the messages of the checks, the page's and the widgets'.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the booking's texts read")
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<BookingPage>("/")
        .texts(texts())
        .widgets()
        .frameworks()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode)
}

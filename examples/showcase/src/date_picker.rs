//! The date and time pickers, `/date-picker`.

use std::time::{SystemTime, UNIX_EPOCH};

use antilia_widgets::{DatePicker, Dropdown};
use bails::{Args, Button, Component, ComponentExt, EventContext, Form, Label, Page, PageContext, Result, template};
use chrono::{Days, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};

#[template("date_picker.html")]
pub struct DatePickerView;

pub const PAGE_LOCALE: &str = "page";

pub const LOCALES: [&str; 7] = [PAGE_LOCALE, "en-US", "en-GB", "de-DE", "es-ES", "fr-FR", "ja-JP"];

#[derive(Serialize, Deserialize)]
pub struct Dates {
    pub frame: Frame,
    pub born: Option<NaiveDate>,
    pub start: Option<NaiveDate>,
    pub appointment: Option<NaiveDateTime>,
    pub departure: Option<NaiveDateTime>,
    pub deadline: Option<NaiveDate>,
    pub disabled: Option<NaiveDate>,
    pub calendar_locale: String,
}

impl Framed for Dates {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// Now, in UTC, to the minute.
pub fn now() -> NaiveDateTime {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)
        .expect("a date")
        .and_time(NaiveTime::MIN);
    epoch + TimeDelta::seconds(i64::try_from(seconds - seconds % 60).unwrap_or_default())
}

pub fn today() -> NaiveDate {
    now().date()
}

impl Dates {
    /// The dates of a first visit on `today`.
    pub fn on(today: NaiveDate) -> Dates {
        Dates {
            frame: Frame::default(),
            born: NaiveDate::from_ymd_opt(1990, 5, 17),
            start: None,
            appointment: today
                .checked_add_days(Days::new(7))
                .and_then(|day| day.and_hms_opt(10, 0, 0)),
            departure: None,
            deadline: None,
            disabled: NaiveDate::from_ymd_opt(2026, 1, 1),
            calendar_locale: PAGE_LOCALE.into(),
        }
    }

    /// The choices in words.
    pub fn choices(&self) -> String {
        let date = |value: Option<NaiveDate>| match value {
            Some(date) => text_with("date-medium", &Args::new().with("value", date)),
            None => text("nothing"),
        };
        let date_time = |value: Option<NaiveDateTime>| match value {
            Some(when) => text_with("date-time-medium", &Args::new().with("value", when)),
            None => text("nothing"),
        };
        let args = Args::new()
            .with("born", date(self.born))
            .with("start", date(self.start))
            .with("appointment", date_time(self.appointment))
            .with("departure", date_time(self.departure));
        text_with("dates-choices", &args)
    }

    /// `None` for the page's locale.
    fn locale(&self) -> Option<String> {
        (self.calendar_locale != PAGE_LOCALE && LOCALES.contains(&self.calendar_locale.as_str()))
            .then(|| self.calendar_locale.clone())
    }
}

fn text_with(key: &str, args: &Args) -> String {
    bails::current::request()
        .and_then(|request| request.text_with(key, args).ok())
        .unwrap_or_else(|| key.to_owned())
}

/// The date and time pickers' page.
pub struct DatePickerPage;

impl Page for DatePickerPage {
    type Params = ();
    type State = Dates;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Dates> {
        Ok(Dates {
            frame: Frame::of(cx),
            ..Dates::on(today())
        })
    }

    fn build(dates: &Dates) -> Box<dyn Component<Dates>> {
        let now = now();
        let today = now.date();
        let in_a_year = today.checked_add_months(Months::new(12)).unwrap_or(today);
        let locale = dates.locale();
        let localized = move |options: &mut antilia_widgets::DatePickerOptions| options.locale.clone_from(&locale);
        let in_locale = || localized.clone();
        Box::new(DatePickerView {
            layout: demo(Demo::shown_by("date_picker.rs")),
            form: Form::new(date_picker_view::Form {
                born: DatePicker::new(bails::lens!(Dates => born))
                    .max(today)
                    .configure(in_locale())
                    .on_update("change", told),
                start: DatePicker::new(bails::lens!(Dates => start))
                    .min(today)
                    .max(in_a_year)
                    .configure(in_locale())
                    .on_update("change", told),
                appointment: DatePicker::new(bails::lens!(Dates => appointment))
                    .min(now.format("%Y-%m-%dT%H:%M"))
                    .configure({
                        let localized = in_locale();
                        move |options| {
                            localized(options);
                            options.minute_step = Some(15);
                        }
                    })
                    .on_update("change", told),
                departure: DatePicker::new(bails::lens!(Dates => departure))
                    .configure(in_locale())
                    .on_update("change", told),
                deadline: DatePicker::new(bails::lens!(Dates => deadline)).configure(in_locale()),
                calendar_locale: Dropdown::new(bails::lens!(Dates => calendar_locale), |_: &Dates| {
                    LOCALES.map(str::to_owned).to_vec()
                })
                .renderer((|tag: &String| tag.clone(), |tag: &String| locale_name(tag)))
                .required()
                .on_update("change", |_: &mut Dates, cx: &mut EventContext<'_>| cx.add("form")),
                disabled: DatePicker::new(bails::lens!(Dates => disabled))
                    .configure(in_locale())
                    .enabled_when(|_: &Dates| false),
                send: Button::new(|dates: &mut Dates, cx| {
                    let sent = text_with("sent", &Args::new().with("choices", dates.choices()));
                    cx.info(sent);
                }),
            })
            .with_markup_id(),
            choices: Label::new(Dates::choices).with_markup_id(),
        })
    }
}

fn locale_name(tag: &str) -> String {
    if tag == PAGE_LOCALE {
        text("calendar-locale-page")
    } else {
        text(&format!("locale-{tag}"))
    }
}

/// Tells the choices by Ajax.
fn told(_dates: &mut Dates, cx: &mut EventContext<'_>) {
    cx.add("choices");
}

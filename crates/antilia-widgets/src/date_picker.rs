//! The date picker of Advanced Widgets (#64), rendered on the server (#229): a form field of a day, or of a day and a
//! time, with no time zone, an `<input>` the form sends, a box that shows the date as the page's language writes it,
//! and a calendar.
//!
//! The template's `<input>` says what is picked: `type="date"`, a day, which the form sends as `2026-12-31`, or
//! `type="datetime-local"`, a day and a time, `2026-12-31T14:30`. The field converts it as [`Convert`] says, into a
//! `chrono::NaiveDate` or `NaiveDateTime`, an `Option` of one, or an application's own type; no time zone is ever
//! applied.
//!
//! # What the server writes
//!
//! The component's element is a wrapper, `<div class="antilia-datepicker" data-antilia-datepicker>`, in the markup of
//! Advanced Widgets' date picker and with the classes of [the look around it](crate::Look::around), which holds:
//!
//! - the template's `<input>`, the form control, with the field's `name`, the date as its value, `min` and `max`, the
//!   same first and last dates the server takes, `disabled` while the component is, and `aria-required` and
//!   `aria-invalid` as a field's;
//! - the field: the box that shows the date as the page's language writes it (`01/05/2027` in English, `05/01/2027`
//!   in Spanish), which has no name, so a form never sends it, and the button that opens the calendar;
//! - the calendar, a dialog, hidden while it is closed and a popover while it is open: its header, with the buttons of
//!   the month or the year before and after and its title, which a screen reader reads as it changes; its body, empty;
//!   for a day and a time, the clock, of an hour, a minute and, with 12 hours, the morning or the afternoon; and the
//!   buttons Today (Now) and Clear, and Close with a time;
//! - in a `<template>`, the parts the module copies: the table of the days, with a heading, a row, a cell and a day,
//!   and the buttons of a month and a year; and the names of the months and of the days, each the text of an `<li>`.
//!
//! The words are the language's (see the widgets' texts `antilia-datepicker-…`): the names of the months and the
//! days, how the box writes a date (`antilia-datepicker-pattern`); and the first day of the week and whether the clock
//! has 12 hours are the region's of the request's [locale](bails::RenderContext::locale) (#375), as
//! [`Language::first_day_of_week`] and [`Language::uses_12_hours`] tell, the likely region of a language that has none:
//! an English page's weeks start on Sunday, its clock has 12 hours; a Spanish page's start on Monday, of 24 hours,
//! unless the browser asks for `es-PA` or `es-MX`, whose start on Sunday, of 12. [`configure`](DatePicker::configure)
//! changes them through the [`DatePickerOptions`].
//!
//! # In the browser
//!
//! The module of Advanced Widgets' `@antilia/rendered`, `modules/date-picker.js` with Bails' adapter, draws the
//! calendar of a month from the template, the names as text, and follows the date picker dialog of the ARIA Authoring
//! Practices: the button opens it, the focus on the day chosen, else today, else the first that can be chosen; the
//! arrows move by a day and a week, Home and End to the week's first and last day, Page Up and Page Down by a month,
//! with Shift by a year; Enter and Space choose; Escape closes it, and Tab and Shift+Tab stay in it. Its title shows
//! the months of the year and then twelve years. The days before the first date and after the last are not chosen. What
//! is typed into the box is read as the page's language writes a date; text that is no date empties the field and shows
//! invalid, keeping what was typed, and a date out of the range shows invalid, which the server refuses. The `<input>`
//! holds the date as ISO text and sends its `input` and `change` events, so a form and
//! [`on_update`](bails::ComponentExt::on_update) take it. A change the server refuses leaves the date picker as it was
//! before.
//!
//! # Without the client
//!
//! A browser that runs no script shows the `<input>` itself, the browser's own `<input type="date">`, with the same
//! first and last dates, and hides the field and the calendar: `@antilia/rendered`'s style sheet
//! `server/date-picker.css` does so where `@media (scripting: none)` holds.
//!
//! # What the server takes
//!
//! Only ISO text, strictly: `YYYY-MM-DD`, or `YYYY-MM-DDTHH:MM` with `:SS` or not, of a year from 0001 to 9999 and a
//! day its month has, at most [`MAX_INPUT`] bytes; anything else is `not-a-date` or `not-a-date-time`, whatever the
//! converter would read. A date before the first date ([`min`](DatePicker::min), or
//! [`DatePickerOptions::min`]) is refused as `antilia-datepicker-too-early`, one after the last as
//! `antilia-datepicker-too-late`, never moved into the range; the message writes the date as the page's language does.

use std::fmt::Display;
use std::future::ready;
use std::marker::PhantomData;

use bails::form::{Convert, Field, FormPart, ValidationError, Validator};
use bails::markup::{Element, ElementKind};
use bails::{
    Args, Binding, BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Language, Markup, PageContext, Place,
    RenderContext, Result,
};
use serde::{Deserialize, Serialize};

use crate::calendar::{Calendar, Moment, TextOf};
use crate::input::{self, Configure, Control, ControlAttributes};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The most bytes of input the field reads: longer input is no date.
pub const MAX_INPUT: usize = 32;

/// The wrapper the server writes around the date picker's `<input>`: its class is the look's.
static WRAPPER: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' date picker",
);

/// The attribute of a date picker's wrapper, by which its module finds it: `data-antilia-datepicker`.
const HOST: &str = "data-antilia-datepicker";

/// The class of the `<input>` kept out of sight.
const NATIVE_CLASS: &str = "antilia-datepicker-native";

/// The class of the wrapper of a picker of a day and a time, as Advanced Widgets' date picker has it.
const TIME_CLASS: &str = "antilia-datepicker-time";

/// The class of the wrapper of a zoned date picker, which shows its zone.
const ZONED_CLASS: &str = "antilia-datepicker-zoned";

/// The class of the wrapper of a disabled date picker, as Advanced Widgets' date picker has it.
const DISABLED_CLASS: &str = "antilia-datepicker-disabled";

/// The class of the wrapper of a date picker whose date is refused, as Advanced Widgets' date picker has it.
const INVALID_CLASS: &str = "antilia-datepicker-invalid";

/// Asks for the date picker's module and style sheets: Advanced Widgets', the server's among them, which keeps the
/// `<input>` out of sight, and shows it in a browser without script.
pub(crate) fn styles(head: &mut Head<'_>) {
    head.script(modules::DATE_PICKER_JS.url());
    for style in [
        &assets::THEMES_CSS,
        &assets::LOOK_CSS,
        &assets::DATE_PICKER_CSS,
        &assets::SERVER_DATE_PICKER_CSS,
    ] {
        head.style(style.url());
    }
}

/// The options of a date picker: its region, the dates it takes, and its texts. The server reads them; none is
/// written into the page as such.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatePickerOptions {
    /// A language tag such as `ja-JP` whose locale gives the names of the months and the days, how a date is written and
    /// read, the first day of the week and whether the clock has 12 hours (#457). When `None`, the names and how a date is
    /// written are the page's language's, the rest the request's [locale](bails::RenderContext::locale)'s. The labels of
    /// the buttons are always the page's language's. A tag that is no language tag fails the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Whether it picks a time too: the template's `type="datetime-local"`. The server sets it from the template.
    #[serde(default)]
    pub time: bool,
    /// The first date that can be chosen: `2027-01-01`, or with a time, `2027-01-01T09:00`. The server refuses an
    /// earlier one, and the `<input>`'s `min` is the same. [`DatePicker::min`] sets it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    /// The last date that can be chosen, as [`min`](Self::min); a day alone is the whole day for a picker of a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
    /// The minutes the minute field steps by; 1 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute_step: Option<u32>,
    /// The first day of the week, 0 for Sunday to 6 for Saturday; the region's when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_day_of_week: Option<u8>,
    /// Whether the clock has 12 hours and AM and PM; the region's when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour12: Option<bool>,
    /// The text of the empty field; the pattern of a date written with [`symbols`](Self::symbols) when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// The symbols of the day, month, year, hour and minute, apart by spaces: `antilia-datepicker-symbols`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbols: Option<String>,
    /// The label of the button that opens the calendar: `antilia-datepicker-open`, or `-open-time` with a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// `antilia-datepicker-previous-month`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_month: Option<String>,
    /// `antilia-datepicker-next-month`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_month: Option<String>,
    /// `antilia-datepicker-previous-year`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_year: Option<String>,
    /// `antilia-datepicker-next-year`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_year: Option<String>,
    /// `antilia-datepicker-previous-years`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_years: Option<String>,
    /// `antilia-datepicker-next-years`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_years: Option<String>,
    /// `antilia-datepicker-choose-month`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choose_month: Option<String>,
    /// `antilia-datepicker-choose-year`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choose_year: Option<String>,
    /// `antilia-datepicker-today`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub today: Option<String>,
    /// `antilia-datepicker-now`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// `antilia-datepicker-clear`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear: Option<String>,
    /// `antilia-datepicker-close`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close: Option<String>,
    /// `antilia-datepicker-hour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<String>,
    /// `antilia-datepicker-minute`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute: Option<String>,
}

impl DatePickerOptions {
    /// The options of a picker of a date, or of a date and a time, with the widgets' texts in it.
    pub(crate) fn with_texts(cx: &RenderContext<'_>, time: bool) -> Result<Self> {
        let text = |key: &str| cx.text(&format!("antilia-datepicker-{key}")).map(Some);
        Ok(Self {
            time,
            symbols: text("symbols")?,
            open: text(if time { "open-time" } else { "open" })?,
            previous_month: text("previous-month")?,
            next_month: text("next-month")?,
            previous_year: text("previous-year")?,
            next_year: text("next-year")?,
            previous_years: text("previous-years")?,
            next_years: text("next-years")?,
            choose_month: text("choose-month")?,
            choose_year: text("choose-year")?,
            today: text("today")?,
            now: text("now")?,
            clear: text("clear")?,
            close: text("close")?,
            hour: text("hour")?,
            minute: text("minute")?,
            ..Self::default()
        })
    }
}

/// The first and the last date a picker of a date, or of a date and a `time`, takes, as `options` say: an error for a
/// date that is none.
fn bounds(options: &DatePickerOptions, time: bool) -> std::result::Result<(Option<Moment>, Option<Moment>), String> {
    let read = |bound: &Option<String>, last: bool, name: &str| match bound {
        None => Ok(None),
        Some(text) => Moment::bound(text, time, last).map(Some).ok_or_else(|| {
            format!(
                "the {name} of a date picker of {} must be a date such as 2027-01-31{}, not {text:?}",
                if time { "a date and a time" } else { "a date" },
                if time { " or 2027-01-31T09:30" } else { "" },
            )
        }),
    };
    Ok((read(&options.min, false, "min")?, read(&options.max, true, "max")?))
}

/// A date picker: a form field whose value is a `T` in the state, through a lens, converted from the ISO text its
/// `<input>` sends as [`Convert`] says; see the [module](self).
///
/// Empty input is missing when it is [required](Self::required), and else the type's [empty value](Convert::empty),
/// `None`; the validators check only input that is there. Text that is no date, read strictly, is `not-a-date` or
/// `not-a-date-time`; a date out of the [`min`](Self::min) and [`max`](Self::max) is refused.
///
/// ```
/// use antilia_widgets::DatePicker;
/// use bails::lens;
/// use chrono::NaiveDate;
///
/// struct Booking {
///     arrival: Option<NaiveDate>,
/// }
///
/// let opening = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
/// let arrival = DatePicker::new(lens!(Booking => arrival))
///     .required()
///     .min(opening)
///     .configure(|options| options.first_day_of_week = Some(1));
/// # fn of<C: bails::Component<Booking>>(_: C) {}
/// # of(arrival);
/// ```
pub struct DatePicker<L, T, K = Place> {
    lens: L,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    configure: Configure<DatePickerOptions>,
    min: Option<String>,
    max: Option<String>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, K> DatePicker<L, T, K> {
    /// A date picker of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            required: false,
            validators: Vec::new(),
            configure: None,
            min: None,
            max: None,
        }
    }

    /// The same date picker, which refuses empty input.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same date picker, whose value `validator` checks too, once it is converted and in the range. The
    /// [bounds](Validator::bounds) it has narrow what the picker offers.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same date picker, which takes no date before `min`: a `chrono::NaiveDate`, or a `NaiveDateTime` for a
    /// picker of a date and a time, or their ISO text. The server refuses an earlier one, the calendar does not offer
    /// it, and the `<input>` has it as its `min`.
    ///
    /// # Panics
    ///
    /// When `min` is no date, as `2027-01-01`, nor a date and a time, as `2027-01-01T09:30`.
    pub fn min(mut self, min: impl Display) -> Self {
        self.min = Some(checked(min, "min"));
        self
    }

    /// The same date picker, which takes no date after `max`, as [`min`](Self::min); a day alone is the whole day for a
    /// picker of a date and a time.
    ///
    /// # Panics
    ///
    /// As [`min`](Self::min).
    pub fn max(mut self, max: impl Display) -> Self {
        self.max = Some(checked(max, "max"));
        self
    }

    /// The same date picker, whose options `configure` changes once they hold the texts and the first and last
    /// dates: the first day of the week, the clock, the minutes' step, the texts, or the dates.
    pub fn configure(mut self, configure: impl Fn(&mut DatePickerOptions) + Send + Sync + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }

    /// The first and last dates the validators take, of those a picker of a date, or of a date and a `time`, can show.
    fn validated(&self, time: bool) -> (Option<Moment>, Option<Moment>)
    where
        T: Convert,
    {
        let shown = |bound: Option<T>| Moment::parse(input::whole_seconds(&bound?.to_input()), time);
        self.validators
            .iter()
            .map(|validator| validator.bounds())
            .map(|bounds| (shown(bounds.min), shown(bounds.max)))
            .fold((None, None), input::narrower)
    }

    /// `options` with the first and last dates, changed by [`configure`](Self::configure).
    fn configured(&self, mut options: DatePickerOptions) -> DatePickerOptions {
        if self.min.is_some() {
            options.min.clone_from(&self.min);
        }
        if self.max.is_some() {
            options.max.clone_from(&self.max);
        }
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        options
    }
}

/// The text of the first or last date `bound`, which must be a date, or a date and a time.
fn checked(bound: impl Display, name: &str) -> String {
    let text = bound.to_string();
    assert!(
        Moment::bound(&text, true, false).is_some(),
        "the {name} of a DatePicker must be a date such as 2027-01-31, or a date and a time such as \
         2027-01-31T09:30, not {text:?}"
    );
    text
}

/// The locale of `options`, if any; one that is no language tag is the application's mistake, which fails the page.
fn own_locale(options: &DatePickerOptions) -> Result<Option<Language>> {
    let Some(tag) = &options.locale else {
        return Ok(None);
    };
    Language::parse(tag).map(Some).ok_or_else(|| {
        Error::new(
            ErrorKind::Internal,
            format!("a date picker's locale must be a language tag such as es-PA, not {tag:?}"),
        )
    })
}

/// The calendar of `options`' locale (#457), else of the page's language and the region of `locale`, the request's (#375).
fn calendar_of(text: &TextOf<'_>, locale: &Language, options: &DatePickerOptions) -> Result<Calendar> {
    let own = own_locale(options)?;
    let region = own.as_ref().unwrap_or(locale);
    let mut calendar = Calendar::of(text, region, options.first_day_of_week, options.hour12)?;
    if let Some(own) = &own {
        calendar = calendar.in_locale(own)?;
    }
    if let Some(symbols) = &options.symbols {
        let symbols: Vec<String> = symbols.split_whitespace().map(str::to_owned).collect();
        if symbols.len() != 5 {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a date picker's symbols are 5 apart by spaces, not {symbols:?}"),
            ));
        }
        calendar.symbols = symbols;
    }
    Ok(calendar)
}

impl<S, L, T, K> Component<S> for DatePicker<L, T, K>
where
    L: Binding<S, K, Value = T>,
    T: Convert + Send + Sync,
{
    fn deaf() -> bool {
        true
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["input"], "a DatePicker")?;
        let kind = markup.element().and_then(|element| element.attribute("type"));
        let time = match kind {
            None => false,
            Some(kind) if kind.eq_ignore_ascii_case("date") => false,
            Some(kind) if kind.eq_ignore_ascii_case("datetime-local") => true,
            Some(kind) => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "{}: a DatePicker's <input> is of type=\"date\" or type=\"datetime-local\", not {kind:?}",
                        markup.location()
                    ),
                ));
            }
        };
        let options = self.configured(DatePickerOptions::with_texts(cx, time)?);
        let picked = Picked {
            required: self.required || cx.is_required(),
            time,
            set_type: kind.is_none().then_some("date"),
            zone: None,
            twice: None,
            validated: self.validated(time),
        };
        let value = match cx.input() {
            Some(input) => input.first().cloned(),
            None => self.lens.read(state, T::to_input),
        };
        render_picker(markup, cx, &options, &picked, value.unwrap_or_default())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        styles(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

/// What a date picker is, besides its options: whether it is required, picks a time, the type the server writes on a
/// template's `<input>` that has none, the zone shown next to its time, the two moments of a time the zone's clocks go
/// through twice, and the first and last dates its validators take.
pub(crate) struct Picked {
    pub(crate) required: bool,
    pub(crate) time: bool,
    pub(crate) set_type: Option<&'static str>,
    pub(crate) zone: Option<String>,
    pub(crate) twice: Option<Twice>,
    pub(crate) validated: (Option<Moment>, Option<Moment>),
}

/// A time a zone's clocks go through twice, as they change: the two moments, each the ISO text the form sends with the
/// offset, the offset, and whether it is chosen.
pub(crate) struct Twice {
    pub(crate) moment: Moment,
    pub(crate) offsets: [(String, bool); 2],
}

/// Renders the date picker of `markup`'s `<input>` with `options`, holding `value`: the input sent, or else the
/// state's as ISO text.
pub(crate) fn render_picker(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    options: &DatePickerOptions,
    picked: &Picked,
    value: String,
) -> Result<()> {
    let name = input::control_name(cx, markup)?;
    let read_only = cx.take_presence(markup, "readonly");
    let time = picked.time;
    let own = bounds(options, time)
        .map_err(|problem| Error::new(ErrorKind::Internal, format!("{}: {problem}", markup.location())))?;
    let (min, max) = input::narrower(own, picked.validated);
    let language = own_locale(options)?.as_ref().unwrap_or(cx.language()).to_string();
    let locale = cx.locale().clone();
    let calendar = {
        let cx = &*cx;
        calendar_of(
            &|key: &str, args: Option<&Args>| match args {
                Some(args) => cx.text_with(key, args),
                None => cx.text(key),
            },
            &locale,
            options,
        )?
    };
    let shown = Moment::parse(&value, time).map_or_else(|| value.clone(), |moment| calendar.format(&moment, time));
    let drawing = Drawing {
        name,
        value,
        shown,
        required: picked.required,
        read_only,
        time,
        set_type: picked.set_type,
        min,
        max,
        step: options.minute_step.unwrap_or(1).clamp(1, 59),
        language,
        zone: picked.zone.as_deref(),
        twice: picked.twice.as_ref(),
        options,
        calendar: &calendar,
    };
    draw(markup, &drawing, cx)
}

impl<S, L, T, K> Field<S> for DatePicker<L, T, K>
where
    L: Binding<S, K, Value = T>,
    T: Convert + Send + Sync,
{
    fn bound_to(&self, state: &S) -> Option<String> {
        self.lens.bound_to(state)
    }

    fn always_required(&self) -> bool {
        self.required
    }

    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.take(input, state, cx)))
    }
}

/// The error of `text`, which is no date: of a date and a time when it has a time, with an `$example` of the ISO text
/// the field takes, as the converters' errors have.
fn no_date(text: &str) -> ValidationError {
    if text.contains(['T', ':']) {
        ValidationError::new("not-a-date-time").with("example", "2026-12-31T14:30")
    } else {
        ValidationError::new("not-a-date").with("example", "2026-12-31")
    }
}

impl<L, T, K> DatePicker<L, T, K> {
    /// Reads the first of `input` strictly, converts it, checks it is in the range and the validators take it, and
    /// writes it into `state`.
    fn take<S>(&self, input: &[String], state: &mut S, cx: &PageContext<'_>) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        T: Convert,
    {
        let text = input.first().map_or("", |sent| sent.trim());
        if text.is_empty() {
            if self.required || cx.is_required() {
                return Err(input::required());
            }
            self.lens.write(state, T::empty().ok_or_else(input::required)?);
            return Ok(());
        }
        if text.len() > MAX_INPUT {
            let mut end = MAX_INPUT;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            return Err(no_date(&text[..end]));
        }
        let read = Moment::parse(text, false)
            .map(|moment| (moment, false))
            .or_else(|| Moment::parse(text, true).map(|moment| (moment, true)));
        let Some((moment, time)) = read else {
            // The converter's own error, which says whether it wants a time; never what it would read leniently.
            return Err(T::from_input(text).err().unwrap_or_else(|| no_date(text)));
        };
        let value = T::from_input(text)?;
        let options = self.configured(DatePickerOptions {
            time,
            ..DatePickerOptions::default()
        });
        // A first or last date that is none fails the render, before any input; should it come here, nothing is taken.
        let (min, max) = bounds(&options, time).map_err(|_| no_date(text))?;
        if let Some(min) = min.filter(|min| moment < *min) {
            return Err(ValidationError::new("antilia-datepicker-too-early").with("min", written(&min, time, &options)));
        }
        if let Some(max) = max.filter(|max| moment > *max) {
            return Err(ValidationError::new("antilia-datepicker-too-late").with("max", written(&max, time, &options)));
        }
        for validator in &self.validators {
            validator.validate_in(&value, cx)?;
        }
        self.lens.write(state, value);
        Ok(())
    }
}

/// `moment` as the box writes it, in a message of the request being answered; ISO text where there is no
/// request or the texts have no calendar.
pub(crate) fn written(moment: &Moment, time: bool, options: &DatePickerOptions) -> String {
    bails::current::request()
        .and_then(|request| {
            let locale = request.locale().clone();
            calendar_of(
                &|key: &str, args: Option<&Args>| match args {
                    Some(args) => request.text_with(key, args),
                    None => request.text(key),
                },
                &locale,
                options,
            )
            .ok()
        })
        .map_or_else(|| moment.iso(time), |calendar| calendar.format(moment, time))
}

/// What the server writes of a date picker.
struct Drawing<'a> {
    /// The `<input>`'s name and value: the date as ISO text, or what was sent.
    name: String,
    value: String,
    /// The text of the box: the date as the language writes it, or what was sent.
    shown: String,
    required: bool,
    /// Whether the `<input>` is `readonly`, by the template or an attribute the component is given.
    read_only: bool,
    /// Whether it picks a time too.
    time: bool,
    /// The type the server writes on a template's `<input>` that has none.
    set_type: Option<&'static str>,
    min: Option<Moment>,
    max: Option<Moment>,
    /// The minutes the minute field steps by.
    step: u32,
    /// The language of the box's text: the picker's own locale, else the page's.
    language: String,
    /// The zone shown next to the time of a zoned date picker.
    zone: Option<&'a str>,
    /// The two moments of its time, when the zone's clocks go through it twice.
    twice: Option<&'a Twice>,
    options: &'a DatePickerOptions,
    calendar: &'a Calendar,
}

/// Writes the date picker of `markup`'s `<input>` as `drawing` says: the wrapper, the `<input>`, the field, the
/// calendar and the parts the module copies; see the [module](self).
fn draw(markup: &Markup, drawing: &Drawing<'_>, cx: &mut RenderContext<'_>) -> Result<()> {
    let look = Look::around(cx);
    let id = cx
        .markup_id(markup)
        .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
    let enabled = cx.is_enabled();
    let invalid = cx.is_invalid();
    let calendar = drawing.calendar;
    let options = drawing.options;

    let described_by = ControlAttributes::take(markup, cx, &["aria-describedby"])?;
    let mut class = look.classes(&[Part::DATEPICKER]);
    for (on, name) in [
        (drawing.time, TIME_CLASS),
        (drawing.zone.is_some(), ZONED_CLASS),
        (!enabled, DISABLED_CLASS),
        (invalid, INVALID_CLASS),
    ] {
        if on {
            class.push(' ');
            class.push_str(name);
        }
    }
    cx.set_attribute("class", &class);
    cx.set_attribute("id", &id);
    cx.set_flag(HOST);
    cx.set_attribute("data-outside-class", &look.classes(&[Part::DATEPICKER_DAY_OUTSIDE]));
    cx.set_attribute("data-pattern", calendar.pattern(drawing.time));
    if drawing.time {
        cx.set_attribute("data-am", &calendar.am);
        cx.set_attribute("data-pm", &calendar.pm);
        cx.set_attribute("data-step", &drawing.step.to_string());
    }
    cx.set_attribute("data-first-day", &calendar.first_day.to_string());
    if let Some(min) = &drawing.min {
        cx.set_attribute("data-min", &min.iso(drawing.time));
    }
    if let Some(max) = &drawing.max {
        cx.set_attribute("data-max", &max.iso(drawing.time));
    }
    cx.set_attribute("data-day-label", &calendar.day_label);
    cx.set_attribute("data-month-title", &calendar.month_title);
    cx.set_attribute("data-years-title", &calendar.years_title);
    for (name, text) in [
        ("data-previous-month", &options.previous_month),
        ("data-next-month", &options.next_month),
        ("data-previous-year", &options.previous_year),
        ("data-next-year", &options.next_year),
        ("data-previous-years", &options.previous_years),
        ("data-next-years", &options.next_years),
        ("data-choose-month", &options.choose_month),
        ("data-choose-year", &options.choose_year),
    ] {
        cx.set_attribute(name, text.as_deref().unwrap_or_default());
    }
    cx.open_tag(&WRAPPER);

    if let Some(kind) = drawing.set_type {
        cx.set_attribute("type", kind);
    }
    if let Some(min) = &drawing.min {
        cx.set_attribute("min", &min.iso(drawing.time));
        // The browser counts whole minutes from the `min`, and would refuse those the calendar offers.
        let seconds = min.second != 0 || Moment::parse(&drawing.value, true).is_some_and(|value| value.second != 0);
        let stepped = markup
            .element()
            .is_some_and(|element| element.attribute("step").is_some());
        if drawing.time && seconds && !stepped {
            cx.set_attribute("step", "any");
        }
    }
    if let Some(max) = &drawing.max {
        cx.set_attribute("max", &max.iso(drawing.time));
    }
    if drawing.read_only {
        cx.set_flag("readonly");
    } else {
        cx.remove_attribute("readonly");
    }
    let control = Control {
        name: drawing.name.clone(),
        required: drawing.required,
        kind: None,
        value: Some(&drawing.value),
        flags: &[],
    };
    described_by.give(cx);
    input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
    cx.close_tag(markup);

    let drawn = Drawn {
        id: &format!("{id}-control"),
        look: &look,
        drawing,
        enabled,
        invalid,
        described_by: described_by.into_ids(),
    };
    input::write(cx, &drawn.html());
    cx.close_tag(&WRAPPER);
    Ok(())
}

/// What the server draws of the date picker after its `<input>`: the field, the calendar, closed and empty, and the
/// parts the module copies.
struct Drawn<'a> {
    /// The id of the `<input>`, which the ids of the other parts start with.
    id: &'a str,
    look: &'a Look,
    drawing: &'a Drawing<'a>,
    enabled: bool,
    invalid: bool,
    /// The ids of what describes the `<input>`, which the box tells for it.
    described_by: Option<String>,
}

impl Drawn<'_> {
    /// The HTML of the field, the calendar and the parts.
    fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        self.field(&mut out);
        if let Some(zone) = self.drawing.zone {
            out.markup("<span class=\"antilia-datepicker-zone\"");
            out.attribute("id", &format!("{}-zone", self.id));
            out.markup(">");
            out.text(zone);
            out.markup("</span>");
        }
        if let Some(twice) = self.drawing.twice {
            self.twice(&mut out, twice);
        }
        self.popup(&mut out);
        self.parts(&mut out);
        out.into_string()
    }

    /// The two moments of a time the zone's clocks go through twice, as radio buttons of the `<input>`'s name.
    fn twice(&self, out: &mut HtmlWriter, twice: &Twice) {
        out.markup("<span class=\"antilia-datepicker-twice\" role=\"radiogroup\"");
        out.attribute("aria-labelledby", &format!("{}-zone", self.id));
        out.markup(">");
        let shown = self.drawing.calendar.format(&twice.moment, true);
        for (offset, chosen) in &twice.offsets {
            out.markup("<label><input type=\"radio\"");
            out.attribute("name", &self.drawing.name);
            out.attribute("value", &format!("{}{offset}", twice.moment.iso(true)));
            if *chosen {
                out.markup(" checked");
            }
            if !self.enabled || self.drawing.read_only {
                out.markup(" disabled");
            }
            out.markup("> ");
            out.text(&format!("{shown} (UTC{offset})"));
            out.markup("</label>");
        }
        out.markup("</span>");
    }

    /// Opens the element `name` with the classes of the parts `parts` in the look.
    fn open(&self, out: &mut HtmlWriter, name: &'static str, parts: &[Part]) {
        out.markup("<");
        out.markup(name);
        out.attribute("class", &self.look.classes(parts));
    }

    /// A button of the parts `parts`, labelled `label` by its `aria-label` and its `title`, or by its text.
    fn button(&self, out: &mut HtmlWriter, parts: &[Part], label: &str, text: bool) {
        self.open(out, "button", parts);
        out.markup(" type=\"button\"");
        if !text {
            out.attribute("aria-label", label);
            out.attribute("title", label);
        }
        out.markup(">");
        if text {
            out.text(label);
        }
        out.markup("</button>");
    }

    /// The field: the box that shows the date, with no name, and the button that opens the calendar.
    fn field(&self, out: &mut HtmlWriter) {
        let drawing = self.drawing;
        let options = drawing.options;
        self.open(out, "div", &[Part::DATEPICKER_FIELD]);
        out.markup(">");
        self.open(out, "input", &[Part::DATEPICKER_TEXT]);
        out.attribute("id", &format!("{}-text", self.id));
        out.markup(" type=\"text\" autocomplete=\"off\" spellcheck=\"false\"");
        out.attribute("maxlength", "64");
        let placeholder = options
            .placeholder
            .clone()
            .unwrap_or_else(|| drawing.calendar.placeholder(drawing.time));
        out.attribute("placeholder", &placeholder);
        out.attribute("lang", &drawing.language);
        out.attribute("value", &drawing.shown);
        let zone = drawing.zone.map(|_| format!("{}-zone", self.id));
        let described: Vec<&str> = self.described_by.iter().chain(&zone).map(String::as_str).collect();
        if !described.is_empty() {
            out.attribute("aria-describedby", &described.join(" "));
        }
        if drawing.required {
            out.markup(" aria-required=\"true\"");
        }
        if self.invalid {
            out.markup(" aria-invalid=\"true\"");
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        if drawing.read_only {
            out.markup(" readonly");
        }
        out.markup(">");
        self.open(out, "button", &[Part::DATEPICKER_TOGGLE]);
        out.markup(" type=\"button\" aria-haspopup=\"dialog\" aria-expanded=\"false\"");
        out.attribute("aria-controls", &format!("{}-calendar", self.id));
        let open = options.open.as_deref().unwrap_or_default();
        out.attribute("aria-label", open);
        out.attribute("title", open);
        if !self.enabled || drawing.read_only {
            out.markup(" disabled");
        }
        out.markup(">");
        self.open(out, "span", &[Part::DATEPICKER_ICON]);
        out.markup("></span></button></div>");
    }

    /// The calendar, closed: its header, its body, empty, its clock with a time, and its buttons.
    fn popup(&self, out: &mut HtmlWriter) {
        let drawing = self.drawing;
        let options = drawing.options;
        let text = |text: &Option<String>| text.clone().unwrap_or_default();
        self.open(out, "div", &[Part::DATEPICKER_POPUP]);
        out.attribute("id", &format!("{}-calendar", self.id));
        out.markup(" role=\"dialog\" aria-modal=\"true\" hidden popover=\"manual\">");
        self.open(out, "div", &[Part::DATEPICKER_HEADER]);
        out.markup(">");
        self.button(out, &[Part::DATEPICKER_PREVIOUS], &text(&options.previous_month), false);
        self.open(out, "button", &[Part::DATEPICKER_TITLE]);
        out.markup(" type=\"button\"");
        out.attribute("id", &format!("{}-title", self.id));
        out.markup(" aria-live=\"polite\"");
        out.attribute("title", &text(&options.choose_month));
        out.markup("></button>");
        self.button(out, &[Part::DATEPICKER_NEXT], &text(&options.next_month), false);
        out.markup("</div>");
        self.open(out, "div", &[Part::DATEPICKER_BODY]);
        out.markup(" data-view=\"days\"></div>");
        if drawing.time {
            self.clock(out);
        }
        self.open(out, "div", &[Part::DATEPICKER_FOOTER]);
        out.markup(">");
        // Now is the browser's clock's, which a zoned date picker does not offer.
        if drawing.zone.is_none() {
            let today = if drawing.time { &options.now } else { &options.today };
            self.button(out, &[Part::DATEPICKER_TODAY], &text(today), true);
        }
        self.button(out, &[Part::DATEPICKER_CLEAR], &text(&options.clear), true);
        if drawing.time {
            self.button(out, &[Part::DATEPICKER_CLOSE], &text(&options.close), true);
        }
        out.markup("</div></div>");
    }

    /// The clock of a picker of a time: the hour, the minute, and with 12 hours, the morning or the afternoon.
    fn clock(&self, out: &mut HtmlWriter) {
        let drawing = self.drawing;
        let options = drawing.options;
        let hour12 = drawing.calendar.hour12;
        self.open(out, "div", &[Part::DATEPICKER_CLOCK]);
        out.markup(">");
        let number = |out: &mut HtmlWriter, part: Part, (min, max, step): (u32, u32, u32), label: &Option<String>| {
            self.open(out, "input", &[part]);
            out.markup(" type=\"number\" inputmode=\"numeric\"");
            out.attribute("min", &min.to_string());
            out.attribute("max", &max.to_string());
            out.attribute("step", &step.to_string());
            let label = label.as_deref().unwrap_or_default();
            out.attribute("aria-label", label);
            out.attribute("title", label);
            out.markup(">");
        };
        let hours = if hour12 { (1, 12, 1) } else { (0, 23, 1) };
        number(out, Part::DATEPICKER_HOUR, hours, &options.hour);
        self.open(out, "span", &[Part::DATEPICKER_COLON]);
        out.markup(">:</span>");
        number(out, Part::DATEPICKER_MINUTE, (0, 59, drawing.step), &options.minute);
        if hour12 {
            self.open(out, "button", &[Part::DATEPICKER_PERIOD]);
            out.markup(" type=\"button\"></button>");
        }
        out.markup("</div>");
    }

    /// The parts the module copies, in a `<template>`: the table of the days with a heading, a row, a cell and its
    /// day, the months and a month, and the years and a year; and the names, each the text of an `<li>`, which the
    /// module reads, never as markup.
    fn parts(&self, out: &mut HtmlWriter) {
        let calendar = self.drawing.calendar;
        out.markup("<template>");
        self.open(out, "table", &[Part::DATEPICKER_DAYS]);
        out.markup(" role=\"grid\"><thead><tr><th scope=\"col\"></th></tr></thead><tbody><tr><td role=\"gridcell\">");
        self.open(out, "button", &[Part::DATEPICKER_DAY]);
        out.markup(" type=\"button\"></button></td></tr></tbody></table>");
        self.open(out, "div", &[Part::DATEPICKER_MONTHS]);
        out.markup("></div>");
        self.open(out, "button", &[Part::DATEPICKER_MONTH]);
        out.markup(" type=\"button\"></button>");
        self.open(out, "div", &[Part::DATEPICKER_YEARS]);
        out.markup("></div>");
        self.open(out, "button", &[Part::DATEPICKER_YEAR]);
        out.markup(" type=\"button\"></button>");
        for (name, names) in [
            ("data-months", &calendar.months),
            ("data-months-short", &calendar.months_short),
            ("data-weekdays", &calendar.weekdays),
            ("data-weekdays-short", &calendar.weekdays_short),
        ] {
            out.markup("<ol ");
            out.markup(name);
            out.markup(">");
            for each in names {
                out.markup("<li>");
                out.text(each);
                out.markup("</li>");
            }
            out.markup("</ol>");
        }
        out.markup("</template>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bounds_are_dates_of_the_picker_s_kind() {
        let options = |min: &str, max: &str| DatePickerOptions {
            min: Some(min.into()),
            max: Some(max.into()),
            ..DatePickerOptions::default()
        };
        let iso = |(min, max): (Option<Moment>, Option<Moment>), time: bool| {
            (min.map(|m| m.iso(time)), max.map(|m| m.iso(time)))
        };
        assert_eq!(
            iso(bounds(&options("2027-01-01", "2027-01-31"), false).unwrap(), false),
            (Some("2027-01-01".into()), Some("2027-01-31".into()))
        );
        assert_eq!(
            iso(bounds(&options("2027-01-01", "2027-01-31"), true).unwrap(), true),
            (Some("2027-01-01T00:00".into()), Some("2027-01-31T23:59:59".into()))
        );
        assert!(bounds(&options("2027-01-01T09:00", "2027-01-31"), false).is_err());
        assert!(bounds(&options("someday", "2027-01-31"), false).is_err());
        assert_eq!(bounds(&DatePickerOptions::default(), false).unwrap(), (None, None));
    }

    #[test]
    #[should_panic(expected = "the min of a DatePicker must be a date")]
    fn a_first_date_that_is_none_is_refused_as_the_picker_is_built() {
        let _ = DatePicker::<(), ()>::new(()).min("tomorrow");
    }
}

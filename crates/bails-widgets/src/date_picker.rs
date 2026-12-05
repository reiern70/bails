//! The date picker of Advanced Widgets (#64): a form field drawn by `@antilia/core` (`date-picker.ts`) over an
//! `<input>`, with a text field that reads and shows the date as the page's language writes it, and a calendar.
//!
//! The `<input>` stays in the page, hidden, and holds the value as ISO text, `2026-12-31` or `2026-12-31T14:30`, which
//! the form sends: the field converts it as [`Convert`] says, into a `chrono::NaiveDate` or `NaiveDateTime`, an
//! `Option` of one, or an application's own type. A page without the widget's script shows the browser's own
//! `<input type="date">`, which sends the same text.
//!
//! The template's `<input>` says what is picked: `type="date"` a date, `type="datetime-local"` a date and a time. The
//! calendar's texts are the widgets' (`antilia-datepicker-…`, #89), in the page's language, which is the picker's
//! locale too: how the text field writes the date, and the first day of the week. [`configure`](DatePicker::configure)
//! changes its [`DatePickerOptions`], as the first and the last date that can be chosen; the field's validators check
//! them on the server ([`Range`](bails::form::Range)).

use std::future::ready;

use bails::form::{Convert, Field, FormPart, ValidationError, Validator};
use bails::{BoxFuture, Component, Head, Lens, Markup, PageContext, RenderContext, Result};
use serde::{Deserialize, Serialize};

use crate::input::{self, Configure, Control, wrapper};
use crate::{Widget, assets};

/// The wrapper the date picker draws in.
static WRAPPER: Markup = wrapper!("antilia-datepicker");

/// The date picker as a [`Widget`]: `data-antilia="date-picker"`.
struct DatePickerWidget;

impl Widget for DatePickerWidget {
    const NAME: &'static str = "date-picker";
    type Options = DatePickerOptions;

    fn script() -> &'static bails::asset::Asset {
        &assets::DATE_PICKER_JS
    }

    fn styles() -> Vec<&'static bails::asset::Asset> {
        vec![&assets::LOOK_CSS, &assets::DATE_PICKER_CSS]
    }
}

/// The options of a date picker, as `@antilia/core`'s `DatePickerOptions`: its locale, the dates it takes, and its
/// texts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatePickerOptions {
    /// The locale, a BCP 47 tag such as `es-PA`: how the text field writes the date, and the first day of the week.
    /// The page's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Whether it picks a time too: the template's `type="datetime-local"`.
    #[serde(default)]
    pub time: bool,
    /// The first date that can be chosen, ISO text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<String>,
    /// The last date that can be chosen, ISO text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
    /// The minutes the minute field steps by; 1 when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute_step: Option<u32>,
    /// The first day of the week, 0 for Sunday to 6 for Saturday; the locale's when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_day_of_week: Option<u8>,
    /// Whether the clock has 12 hours and AM and PM; the locale's when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour12: Option<bool>,
    /// The text of the empty field; the locale's format written with [`symbols`](Self::symbols) when `None`.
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
    /// The options of a picker of a date, or of a date and a time, with the page's language and the widgets' texts in
    /// it.
    fn with_texts(cx: &RenderContext<'_>, time: bool) -> Result<Self> {
        let text = |key: &str| cx.text(&format!("antilia-datepicker-{key}")).map(Some);
        Ok(Self {
            locale: Some(cx.language().to_string()),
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

/// A date picker: a form field whose value is a `T` in the state, through a lens, converted from the ISO text its
/// `<input>` sends as [`Convert`] says; see the [module](self).
///
/// Empty input is missing when it is [required](Self::required), and else the type's [empty value](Convert::empty),
/// `None`; the validators check only input that is there. Text that is no date is the converter's error,
/// `not-a-date` or `not-a-date-time`.
///
/// ```
/// use bails::form::Range;
/// use bails::lens;
/// use bails_widgets::DatePicker;
/// use chrono::NaiveDate;
///
/// struct Booking {
///     arrival: Option<NaiveDate>,
/// }
///
/// let first = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
/// let arrival = DatePicker::new(lens!(Booking => arrival))
///     .required()
///     .validator(move |date: &Option<NaiveDate>| match date {
///         Some(date) if *date < first => Err(bails::form::ValidationError::new("too-early")),
///         _ => Ok(()),
///     })
///     .configure(move |options| options.min = Some(first.to_string()));
/// # fn of<C: bails::Component<Booking>>(_: C) {}
/// # of(arrival);
/// ```
pub struct DatePicker<L, T> {
    lens: L,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    configure: Configure<DatePickerOptions>,
}

impl<L, T> DatePicker<L, T> {
    /// A date picker of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            required: false,
            validators: Vec::new(),
            configure: None,
        }
    }

    /// The same date picker, which refuses empty input.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same date picker, whose value `validator` checks too, once it is converted.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same date picker, whose options `configure` changes once they hold the locale and the texts: the first and
    /// last dates, the first day of the week, the minutes' step.
    pub fn configure(mut self, configure: impl Fn(&mut DatePickerOptions) + Send + Sync + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }
}

impl<S, L, T> Component<S> for DatePicker<L, T>
where
    L: Lens<S, Target = T>,
    T: Convert + Send + Sync,
{
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        input::expect_element(markup, &["input"], "a DatePicker")?;
        let name = input::control_name(cx, markup)?;
        let time = markup
            .element()
            .and_then(|element| element.attribute("type"))
            .is_some_and(|kind| kind.eq_ignore_ascii_case("datetime-local"));
        let mut options = DatePickerOptions::with_texts(cx, time)?;
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        let value = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.lens.get(state).map(T::to_input).unwrap_or_default(),
        };
        let limits: Vec<(&'static str, &str)> = [("min", &options.min), ("max", &options.max)]
            .into_iter()
            .filter_map(|(name, limit)| limit.as_deref().map(|limit| (name, limit)))
            .collect();
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: Some(&value),
            attributes: &limits,
            flags: &[],
            content: "",
        };
        input::open::<DatePickerWidget>(cx, markup, &WRAPPER, &options, &control)?;
        input::close(cx, markup, &WRAPPER);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        crate::head::<DatePickerWidget>(head);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, T> Field<S> for DatePicker<L, T>
where
    L: Lens<S, Target = T>,
    T: Convert + Send + Sync,
{
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(self.take(input, state)))
    }
}

impl<L, T> DatePicker<L, T> {
    /// Converts the first of `input`, checks it, and writes it into `state`.
    fn take<S>(&self, input: &[String], state: &mut S) -> std::result::Result<(), ValidationError>
    where
        L: Lens<S, Target = T>,
        T: Convert,
    {
        let text = input.first().map_or("", |sent| sent.trim());
        let value = if text.is_empty() {
            if self.required {
                return Err(input::required());
            }
            T::empty().ok_or_else(input::required)?
        } else {
            let value = T::from_input(text)?;
            for validator in &self.validators {
                validator.validate(&value)?;
            }
            value
        };
        self.lens.set(state, value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_written_as_the_browser_side_reads_them() {
        let options = DatePickerOptions {
            locale: Some("es-PA".into()),
            time: true,
            min: Some("2027-01-01".into()),
            first_day_of_week: Some(1),
            previous_month: Some("Mes anterior".into()),
            ..DatePickerOptions::default()
        };

        assert_eq!(
            serde_json::to_string(&options).unwrap(),
            r#"{"locale":"es-PA","time":true,"min":"2027-01-01","firstDayOfWeek":1,"previousMonth":"Mes anterior"}"#
        );
    }
}

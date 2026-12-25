//! The time field (#370): a form field of a time of day alone, with no date and no time zone, over the template's
//! `<input type="time">`, which the form sends as `14:30`. The field converts it as [`Convert`] says, into a
//! `chrono::NaiveTime`, an `Option` of one, or an application's own type.
//!
//! # What the server writes
//!
//! The component's element is a wrapper, `<div class="antilia-datepicker antilia-timefield" data-antilia-timefield>`,
//! with the classes of [the look around it](crate::Look::around), which holds the template's `<input>`, the form
//! control, with the field's `name`, the time as its value, `min`, `max` and the `step` of the minutes, and the date
//! picker's clock: the hour, the minute and, with 12 hours, the button of the morning or the afternoon, which hold the
//! time too and have no name. The clock has 12 hours where the region of the request's
//! [locale](bails::RenderContext::locale) has, as [`Language::uses_12_hours`](bails::Language::uses_12_hours) tells; [`hour12`](TimeField::hour12)
//! changes it.
//!
//! # In the browser
//!
//! Bails' module `time-field.js` writes the time of the clock into the `<input>` as it changes and sends the
//! `<input>`'s `input` and `change` events, so a form and [`on_update`](bails::ComponentExt::on_update) take it. A
//! browser that runs no script shows the `<input>` itself, the browser's own `<input type="time">`, and hides the
//! clock.
//!
//! # What the server takes
//!
//! Only `HH:MM` or `HH:MM:SS`, strictly, at most [`MAX_INPUT`] bytes; anything else is `not-a-time`, whatever the
//! converter would read. A time before the first ([`min`](TimeField::min)) is refused as `antilia-timefield-too-early`,
//! one after the last as `antilia-timefield-too-late`, never moved into the range.

use std::fmt::Display;
use std::future::ready;
use std::marker::PhantomData;

use bails::asset::Asset;
use bails::form::{Convert, Field, FormPart, ValidationError, Validator};
use bails::markup::{Element, ElementKind};
use bails::{
    Binding, BoxFuture, Component, Error, ErrorKind, Head, HtmlWriter, Markup, PageContext, Place, RenderContext,
    Result,
};
use chrono::{NaiveTime, Timelike};

use crate::input::{self, Control};
use crate::look::{Look, Part};
use crate::{assets, modules};

/// The most bytes of input the field reads: longer input is no time.
pub const MAX_INPUT: usize = 16;

/// The wrapper the server writes around the time field's `<input>`.
static WRAPPER: Markup = Markup::new(
    "",
    Element::new("div", &[], ElementKind::Normal),
    &[],
    "the wrapper of antilia-widgets' time field",
);

/// The style sheet of the time fields and of the zone of a zoned date picker.
pub(crate) static TIME_FIELD_CSS: Asset = Asset::new(
    "widgets/time-field.css",
    "text/css; charset=utf-8",
    include_bytes!("time_field.css"),
);

const HOST: &str = "data-antilia-timefield";
const CLASS: &str = "antilia-timefield";
const NATIVE_CLASS: &str = "antilia-datepicker-native";
const DISABLED_CLASS: &str = "antilia-datepicker-disabled";
const INVALID_CLASS: &str = "antilia-datepicker-invalid";

/// A time read strictly from `HH:MM` or `HH:MM:SS`.
pub(crate) fn parse_time(text: &str) -> Option<NaiveTime> {
    let bytes = text.as_bytes();
    let two = |at: usize| -> Option<u32> {
        let (tens, units) = (*bytes.get(at)?, *bytes.get(at + 1)?);
        (tens.is_ascii_digit() && units.is_ascii_digit()).then(|| u32::from((tens - b'0') * 10 + units - b'0'))
    };
    let second = match bytes.len() {
        5 => 0,
        8 if bytes[5] == b':' => two(6)?,
        _ => return None,
    };
    if bytes[2] != b':' {
        return None;
    }
    let (hour, minute) = (two(0)?, two(3)?);
    (hour < 24 && minute < 60 && second < 60).then(|| NaiveTime::from_hms_opt(hour, minute, second))?
}

/// `time` as `<input type="time">` holds it: without its seconds when they are 0.
fn iso(time: NaiveTime) -> String {
    if time.second() == 0 {
        time.format("%H:%M").to_string()
    } else {
        time.format("%H:%M:%S").to_string()
    }
}

/// The minutes of `step`, the seconds between the times a validator takes from `from`, else midnight, when the clock,
/// whose steps start again each hour, offers no others.
fn clock_step(step: &str, from: Option<&str>) -> Option<u32> {
    let seconds: u32 = step.parse().ok()?;
    let minutes = seconds / 60;
    let from = from.map_or(Some(NaiveTime::MIN), parse_time)?;
    let hourly = seconds.is_multiple_of(60) && (1..=59).contains(&minutes) && 60_u32.is_multiple_of(minutes);
    (hourly && from.num_seconds_from_midnight().is_multiple_of(seconds)).then_some(minutes)
}

/// The time `bound`, which must be one.
fn checked(bound: impl Display, name: &str) -> NaiveTime {
    let text = bound.to_string();
    parse_time(&text).unwrap_or_else(|| panic!("the {name} of a TimeField must be a time such as 09:30, not {text:?}"))
}

/// A time field: a form field whose value is a `T` in the state, through a lens, converted from the `HH:MM` its
/// `<input>` sends as [`Convert`] says; see the [module](self).
///
/// ```
/// use antilia_widgets::TimeField;
/// use bails::lens;
/// use chrono::NaiveTime;
///
/// struct Shop {
///     opens: Option<NaiveTime>,
/// }
///
/// let opens = TimeField::new(lens!(Shop => opens)).required().min("07:00").max("12:00").minute_step(15);
/// # fn of<C: bails::Component<Shop>>(_: C) {}
/// # of(opens);
/// ```
pub struct TimeField<L, T, K = Place> {
    lens: L,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    min: Option<NaiveTime>,
    max: Option<NaiveTime>,
    step: Option<u32>,
    hour12: Option<bool>,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, K> TimeField<L, T, K> {
    /// A time field of the place `lens` points at.
    pub fn new(lens: L) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            required: false,
            validators: Vec::new(),
            min: None,
            max: None,
            step: None,
            hour12: None,
        }
    }

    /// The same time field, which refuses empty input.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same time field, whose value `validator` checks too, once it is converted and in the range. The
    /// [bounds](Validator::bounds) it has narrow what the picker offers, as does a step of
    /// whole minutes, unless [`minute_step`](Self::minute_step) gives one.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same time field, which takes no time before `min`, a `chrono::NaiveTime` or its text, as `09:30`.
    ///
    /// # Panics
    ///
    /// When `min` is no time.
    pub fn min(mut self, min: impl Display) -> Self {
        self.min = Some(checked(min, "min"));
        self
    }

    /// The same time field, which takes no time after `max`, as [`min`](Self::min).
    ///
    /// # Panics
    ///
    /// When `max` is no time.
    pub fn max(mut self, max: impl Display) -> Self {
        self.max = Some(checked(max, "max"));
        self
    }

    /// The same time field, whose minute steps by `minutes`, from 1 to 59.
    pub fn minute_step(mut self, minutes: u32) -> Self {
        self.step = Some(minutes.clamp(1, 59));
        self
    }

    /// The same time field, whose clock has 12 hours and the morning and the afternoon, or 24; the region's when not
    /// said.
    pub fn hour12(mut self, hour12: bool) -> Self {
        self.hour12 = Some(hour12);
        self
    }

    /// The first and last times the field shows, the narrower of its own and its validators', and the minutes its
    /// clock steps by.
    fn shown(&self) -> (Option<NaiveTime>, Option<NaiveTime>, u32)
    where
        T: Convert,
    {
        let mut range = (self.min, self.max);
        let mut step = 1;
        for validator in &self.validators {
            let bounds = validator.bounds();
            let [min, max] = [bounds.min, bounds.max].map(|bound| bound.map(|bound| bound.to_input()));
            let time = |text: &Option<String>| parse_time(input::whole_seconds(text.as_deref()?));
            range = input::narrower(range, (time(&min), time(&max)));
            if let Some(minutes) = bounds.step.and_then(|step| clock_step(&step, min.as_deref())) {
                step = step.max(minutes);
            }
        }
        (range.0, range.1, self.step.unwrap_or(step))
    }
}

impl<S, L, T, K> Component<S> for TimeField<L, T, K>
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
        input::expect_element(markup, &["input"], "a TimeField")?;
        let name = input::control_name(cx, markup)?;
        let kind = markup.element().and_then(|element| element.attribute("type"));
        if let Some(kind) = kind.filter(|kind| !kind.eq_ignore_ascii_case("time")) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a TimeField's <input> is of type=\"time\", not {kind:?}",
                    markup.location()
                ),
            ));
        }
        let hour12 = self.hour12.unwrap_or_else(|| cx.locale().uses_12_hours());
        let texts = Texts {
            am: cx.text("antilia-datepicker-am")?,
            pm: cx.text("antilia-datepicker-pm")?,
            hour: cx.text("antilia-datepicker-hour")?,
            minute: cx.text("antilia-datepicker-minute")?,
        };
        let value = match cx.input() {
            Some(input) => input.first().cloned().unwrap_or_default(),
            None => self.lens.read(state, T::to_input).unwrap_or_default(),
        };
        let look = Look::around(cx);
        let id = cx
            .markup_id(markup)
            .ok_or_else(|| Error::new(ErrorKind::Internal, format!("{} writes no element", markup.location())))?;
        let enabled = cx.is_enabled();
        let invalid = cx.is_invalid();

        let mut class = look.classes(&[Part::DATEPICKER]);
        class.push(' ');
        class.push_str(CLASS);
        for (on, name) in [(!enabled, DISABLED_CLASS), (invalid, INVALID_CLASS)] {
            if on {
                class.push(' ');
                class.push_str(name);
            }
        }
        cx.set_attribute("class", &class);
        cx.set_attribute("id", &id);
        cx.set_flag(HOST);
        if hour12 {
            cx.set_attribute("data-am", &texts.am);
            cx.set_attribute("data-pm", &texts.pm);
        }
        cx.open_tag(&WRAPPER);

        if kind.is_none() {
            cx.set_attribute("type", "time");
        }
        let (min, max, step) = self.shown();
        if let Some(min) = min {
            cx.set_attribute("min", &iso(min));
        }
        if let Some(max) = max {
            cx.set_attribute("max", &iso(max));
        }
        // The browser counts the steps from the `min`, and would refuse the times the clock offers from another.
        let seconds = step * 60;
        let apart = min.is_some_and(|min| {
            !min.num_seconds_from_midnight().is_multiple_of(seconds)
                || parse_time(&value).is_some_and(|value| value.second() != 0)
        });
        let native_step = if apart { "any".to_owned() } else { seconds.to_string() };
        cx.set_attribute("step", &native_step);
        let control = Control {
            name,
            required: self.required,
            kind: None,
            value: Some(&value),
            flags: &[],
        };
        input::open_control(cx, markup, &id, &control, Some(NATIVE_CLASS));
        cx.close_tag(markup);

        let clock = Clock {
            look: &look,
            time: parse_time(&value),
            hour12,
            step,
            enabled,
            invalid,
            texts: &texts,
        };
        input::write(cx, &clock.html());
        cx.close_tag(&WRAPPER);
        Ok(())
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::TIME_FIELD_JS.url());
        for style in [
            &assets::THEMES_CSS,
            &assets::LOOK_CSS,
            &assets::DATE_PICKER_CSS,
            &assets::SERVER_DATE_PICKER_CSS,
            &TIME_FIELD_CSS,
        ] {
            head.style(style.url());
        }
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, T, K> Field<S> for TimeField<L, T, K>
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

/// The error of input that is no time.
fn no_time() -> ValidationError {
    ValidationError::new("not-a-time").with("example", "14:30")
}

/// `time` as the request's locale writes it; `HH:MM` where there is no request.
fn written(time: NaiveTime) -> String {
    bails::current::locale().map_or_else(|| iso(time), |locale| time.to_text(&locale))
}

impl<L, T, K> TimeField<L, T, K> {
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
            return Err(no_time());
        }
        let time = parse_time(text).ok_or_else(no_time)?;
        let value = T::from_input(text)?;
        if let Some(min) = self.min.filter(|min| time < *min) {
            return Err(ValidationError::new("antilia-timefield-too-early").with("min", written(min)));
        }
        if let Some(max) = self.max.filter(|max| time > *max) {
            return Err(ValidationError::new("antilia-timefield-too-late").with("max", written(max)));
        }
        for validator in &self.validators {
            validator.validate_in(&value, cx)?;
        }
        self.lens.write(state, value);
        Ok(())
    }
}

/// The texts of the clock.
struct Texts {
    am: String,
    pm: String,
    hour: String,
    minute: String,
}

/// The clock the server draws after the `<input>`, holding its time.
struct Clock<'a> {
    look: &'a Look,
    time: Option<NaiveTime>,
    hour12: bool,
    step: u32,
    enabled: bool,
    invalid: bool,
    texts: &'a Texts,
}

impl Clock<'_> {
    fn html(&self) -> String {
        let mut out = HtmlWriter::new();
        out.markup("<div");
        out.attribute("class", &self.look.classes(&[Part::DATEPICKER_CLOCK]));
        out.markup(" role=\"group\">");
        let (hours, hour) = match self.time {
            Some(time) if self.hour12 => ((1, 12), Some((time.hour() + 11) % 12 + 1)),
            Some(time) => ((0, 23), Some(time.hour())),
            None if self.hour12 => ((1, 12), None),
            None => ((0, 23), None),
        };
        self.number(
            &mut out,
            Part::DATEPICKER_HOUR,
            hours,
            1,
            hour.map(|hour| hour.to_string()),
            &self.texts.hour,
        );
        out.markup("<span");
        out.attribute("class", &self.look.classes(&[Part::DATEPICKER_COLON]));
        out.markup(">:</span>");
        let minute = self.time.map(|time| format!("{:02}", time.minute()));
        self.number(
            &mut out,
            Part::DATEPICKER_MINUTE,
            (0, 59),
            self.step,
            minute,
            &self.texts.minute,
        );
        if self.hour12 {
            let pm = self.time.is_some_and(|time| time.hour() >= 12);
            out.markup("<button");
            out.attribute("class", &self.look.classes(&[Part::DATEPICKER_PERIOD]));
            out.markup(" type=\"button\"");
            out.attribute("data-period", if pm { "pm" } else { "am" });
            if !self.enabled {
                out.markup(" disabled");
            }
            out.markup(">");
            out.text(if pm { &self.texts.pm } else { &self.texts.am });
            out.markup("</button>");
        }
        out.markup("</div>");
        out.into_string()
    }

    fn number(
        &self,
        out: &mut HtmlWriter,
        part: Part,
        (min, max): (u32, u32),
        step: u32,
        value: Option<String>,
        label: &str,
    ) {
        out.markup("<input");
        out.attribute("class", &self.look.classes(&[part]));
        out.markup(" type=\"number\" inputmode=\"numeric\"");
        out.attribute("min", &min.to_string());
        out.attribute("max", &max.to_string());
        out.attribute("step", &step.to_string());
        out.attribute("aria-label", label);
        out.attribute("title", label);
        if let Some(value) = value {
            out.attribute("value", &value);
        }
        if self.invalid {
            out.markup(" aria-invalid=\"true\"");
        }
        if !self.enabled {
            out.markup(" disabled");
        }
        out.markup(">");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_strictly() {
        let time = |hour, minute, second| NaiveTime::from_hms_opt(hour, minute, second);
        assert_eq!(parse_time("14:30"), time(14, 30, 0));
        assert_eq!(parse_time("00:00:59"), time(0, 0, 59));
        assert_eq!(parse_time("23:59:59"), time(23, 59, 59));
        for none in [
            "",
            "24:00",
            "9:30",
            "09:60",
            "09:30:60",
            "09:30:00.5",
            "09-30",
            "09:30Z",
            "0930",
            "+9:30",
            "０９:30",
            "09:3a",
        ] {
            assert_eq!(parse_time(none), None, "{none}");
        }
    }

    #[test]
    #[should_panic(expected = "the min of a TimeField must be a time")]
    fn a_first_time_that_is_none_is_refused_as_the_field_is_built() {
        let _ = TimeField::<(), ()>::new(()).min("noon");
    }
}

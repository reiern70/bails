//! The zoned date picker (#371): a form field of a moment, a `chrono::DateTime<Utc>`, which the user picks as a date
//! and a time in a time zone the application gives, the user's, kept in their session or account and never guessed
//! from the browser's clock.
//!
//! It is the [date picker](crate::date_picker) of a date and a time, over the template's `<input
//! type="datetime-local">`, which holds the moment in the zone, with the zone's name next to the field, in a
//! `<span class="antilia-datepicker-zone">` the box is described by; its wrapper has the class
//! `antilia-datepicker-zoned`. It offers no Now, which would be the browser's clock's. The server converts the date and
//! time sent to the moment: a time the zone's clocks skip as they change, which never happens there, is refused as
//! `antilia-datepicker-never`. One they go through twice is the moment the state has, when that is one of the two
//! (#1842); else it is refused as `antilia-datepicker-twice`, or is the earlier of the two with
//! [`earlier_when_twice`](ZonedDatePicker::earlier_when_twice). A picker that holds such a time, the state's or one
//! just refused, shows both moments with their offsets, `10/25/2026, 02:30 AM (UTC+01:00)`, in a
//! `<span class="antilia-datepicker-twice">` of radio buttons, for the user to choose.
//!
//! The zone is any `chrono::TimeZone` that has a name to show: `chrono::Utc`, a `FixedOffset`, or `chrono_tz::Tz`,
//! which changes its offset with daylight saving time.
//!
//! # What the server takes
//!
//! As the date picker: only `YYYY-MM-DDTHH:MM`, with `:SS` or not, strictly, else `not-a-date-time`; and, of a time the
//! clocks go through twice, the same with one of its two offsets, `2026-10-25T02:30+01:00`. A moment before
//! the first ([`min`](ZonedDatePicker::min)) is refused as `antilia-datepicker-too-early`, one after the last as
//! `antilia-datepicker-too-late`, the moments compared, not the times on the clock.

use std::fmt::Display;
use std::future::ready;
use std::marker::PhantomData;

use bails::form::{Field, FormPart, ValidationError, Validator, validate_changing};
use bails::{Binding, BoxFuture, Component, Error, ErrorKind, Head, Markup, PageContext, Place, RenderContext, Result};
use chrono::{DateTime, Datelike, LocalResult, NaiveDate, NaiveDateTime, Offset, TimeZone, Timelike, Utc};

use crate::calendar::Moment;
use crate::date_picker::{self, DatePickerOptions, MAX_INPUT, Picked, Twice};
use crate::input::{self, Configure};
use crate::time_field::TIME_FIELD_CSS;

/// The value of a zoned date picker: a moment, or none.
pub trait Instant: Sized {
    /// The moment, if any.
    fn instant(&self) -> Option<DateTime<Utc>>;

    /// The value of `instant`.
    fn from_instant(instant: DateTime<Utc>) -> Self;

    /// The value of empty input; `None` for a type that has none, which makes empty input missing.
    fn empty() -> Option<Self>;
}

impl Instant for DateTime<Utc> {
    fn instant(&self) -> Option<DateTime<Utc>> {
        Some(*self)
    }

    fn from_instant(instant: DateTime<Utc>) -> Self {
        instant
    }

    fn empty() -> Option<Self> {
        None
    }
}

impl Instant for Option<DateTime<Utc>> {
    fn instant(&self) -> Option<DateTime<Utc>> {
        *self
    }

    fn from_instant(instant: DateTime<Utc>) -> Self {
        Some(instant)
    }

    fn empty() -> Option<Self> {
        Some(None)
    }
}

/// `instant` on the clock of `zone`, as `<input type="datetime-local">` holds it.
fn local_text<Z: TimeZone>(instant: DateTime<Utc>, zone: &Z) -> String {
    let local = instant.with_timezone(zone).naive_local();
    if local.second() == 0 {
        local.format("%Y-%m-%dT%H:%M").to_string()
    } else {
        local.format("%Y-%m-%dT%H:%M:%S").to_string()
    }
}

fn naive(moment: &Moment) -> Option<NaiveDateTime> {
    NaiveDate::from_ymd_opt(moment.year.into(), moment.month.into(), moment.day.into())?.and_hms_opt(
        moment.hour.into(),
        moment.minute.into(),
        moment.second.into(),
    )
}

/// The two moments of `local`, the earlier first, each with its offset as the form sends it, when the clocks of `zone`
/// go through it twice.
fn both<Z: TimeZone>(local: &NaiveDateTime, zone: &Z) -> Option<[(DateTime<Utc>, String); 2]> {
    let found = zone.from_local_datetime(local);
    if !matches!(found, LocalResult::Ambiguous(..)) {
        return None;
    }
    let told = |at: DateTime<Z>| (at.with_timezone(&Utc), at.offset().fix().to_string());
    Some([told(found.clone().earliest()?), told(found.latest()?)])
}

/// `text` without the offset at its end, and the offset, empty when it has none.
fn split_offset(text: &str) -> (&str, &str) {
    let time = text.find('T').unwrap_or(text.len());
    let at = text[time..].find(['+', '-']).map_or(text.len(), |at| time + at);
    text.split_at(at)
}

/// The date and time `input` holds, and the offset sent with that same time, empty when there is none: the `<input>`
/// sends the time, and the radio button of one of its two moments the time with the offset, alone as it changes.
fn sent(input: &[String]) -> (&str, &str) {
    let mut all = input.iter().map(|sent| split_offset(sent.trim()));
    let Some((time, offset)) = all.next() else {
        return ("", "");
    };
    if !offset.is_empty() {
        return (time, offset);
    }
    let same = |other: &str| match (Moment::parse(other, true), Moment::parse(time, true)) {
        (Some(other), Some(time)) => other == time,
        _ => false,
    };
    let offset = all.find(|(other, _)| same(other)).map_or("", |(_, offset)| offset);
    (time, offset)
}

fn naive_of(text: &str) -> Option<NaiveDateTime> {
    naive(&Moment::parse(text, true)?)
}

fn no_date_time() -> ValidationError {
    ValidationError::new("not-a-date-time").with("example", "2026-12-31T14:30")
}

/// A zoned date picker: a form field whose value is a `T`, a moment, in the state, through a lens, picked on the
/// clock of the zone `zone` gives of the state; see the [module](self).
///
/// ```
/// use antilia_widgets::ZonedDatePicker;
/// use bails::lens;
/// use chrono::{DateTime, FixedOffset, Utc};
///
/// struct Meeting {
///     starts: Option<DateTime<Utc>>,
///     zone: FixedOffset,
/// }
///
/// let starts = ZonedDatePicker::new(lens!(Meeting => starts), |meeting: &Meeting| meeting.zone)
///     .required()
///     .min(DateTime::<Utc>::from_timestamp(1_800_000_000, 0).unwrap())
///     .earlier_when_twice();
/// # fn of<C: bails::Component<Meeting>>(_: C) {}
/// # of(starts);
/// ```
pub struct ZonedDatePicker<L, T, F, K = Place> {
    lens: L,
    zone: F,
    required: bool,
    validators: Vec<Box<dyn Validator<T>>>,
    configure: Configure<DatePickerOptions>,
    min: Option<DateTime<Utc>>,
    max: Option<DateTime<Utc>>,
    earlier: bool,
    _kind: PhantomData<fn() -> K>,
}

impl<L, T, F, K> ZonedDatePicker<L, T, F, K> {
    /// A zoned date picker of the place `lens` points at, on the clock of the zone `zone` gives of the state.
    pub fn new(lens: L, zone: F) -> Self {
        Self {
            lens,
            _kind: PhantomData,
            zone,
            required: false,
            validators: Vec::new(),
            configure: None,
            min: None,
            max: None,
            earlier: false,
        }
    }

    /// The same zoned date picker, which refuses empty input.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The same zoned date picker, whose value `validator` checks too, once it is converted and in the range. The
    /// [bounds](Validator::bounds) it has narrow what the picker offers, and its message has them on the zone's clock.
    pub fn validator(mut self, validator: impl Validator<T> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }

    /// The same zoned date picker, which takes no moment before `min`; the calendar and the `<input>`'s `min` have it
    /// on the zone's clock.
    pub fn min<Z: TimeZone>(mut self, min: DateTime<Z>) -> Self {
        self.min = Some(min.with_timezone(&Utc));
        self
    }

    /// The same zoned date picker, which takes no moment after `max`, as [`min`](Self::min).
    pub fn max<Z: TimeZone>(mut self, max: DateTime<Z>) -> Self {
        self.max = Some(max.with_timezone(&Utc));
        self
    }

    /// The same zoned date picker, which takes the earlier of the two moments of a time the zone's clocks go through
    /// twice as they change, and does not refuse it, when the user chose neither and the state has neither.
    pub fn earlier_when_twice(mut self) -> Self {
        self.earlier = true;
        self
    }

    /// The same zoned date picker, whose options `configure` changes, as [`DatePicker::configure`]'s; their `min`
    /// and `max` are always this picker's own.
    ///
    /// [`DatePicker::configure`]: crate::DatePicker::configure
    pub fn configure(mut self, configure: impl Fn(&mut DatePickerOptions) + Send + Sync + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }

    /// The one of `both` whose offset is `offset`; without an offset, the one `stored` is, or else the earlier if the
    /// picker [takes it](Self::earlier_when_twice).
    fn chosen(
        &self,
        both: &[(DateTime<Utc>, String); 2],
        offset: &str,
        stored: Option<DateTime<Utc>>,
    ) -> Option<DateTime<Utc>> {
        if !offset.is_empty() {
            return both.iter().find(|(_, own)| own == offset).map(|(at, _)| *at);
        }
        // The input has whole seconds.
        let stored = stored.map(|stored| stored.timestamp());
        both.iter()
            .find(|(at, _)| Some(at.timestamp()) == stored)
            .or(both.first().filter(|_| self.earlier))
            .map(|(at, _)| *at)
    }

    /// The first and last moments the validators take, on the clock of `zone`, of those the picker can show.
    fn validated<Z: TimeZone>(&self, zone: &Z) -> (Option<Moment>, Option<Moment>)
    where
        T: Instant,
    {
        let shown = |bound: Option<T>| {
            // Further away, the zone's offset may leave the dates there are.
            let instant = bound?.instant().filter(|at| (0..=10_000).contains(&at.year()))?;
            Moment::parse(&local_text(instant, zone), true)
        };
        self.validators
            .iter()
            .map(|validator| validator.bounds())
            .map(|bounds| (shown(bounds.min), shown(bounds.max)))
            .fold((None, None), input::narrower)
    }

    /// `options` changed by [`configure`](Self::configure), with the first and last moments on the clock of `zone`.
    fn configured<Z: TimeZone>(&self, mut options: DatePickerOptions, zone: &Z) -> DatePickerOptions {
        if let Some(configure) = &self.configure {
            configure(&mut options);
        }
        options.time = true;
        options.min = self.min.map(|min| local_text(min, zone));
        options.max = self.max.map(|max| local_text(max, zone));
        options
    }
}

impl<S, L, T, F, Z, K> Component<S> for ZonedDatePicker<L, T, F, K>
where
    L: Binding<S, K, Value = T>,
    T: Instant + Send + Sync,
    F: Fn(&S) -> Z + Send + Sync,
    Z: TimeZone + Display + Send + 'static,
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
        input::expect_element(markup, &["input"], "a ZonedDatePicker")?;
        let kind = markup.element().and_then(|element| element.attribute("type"));
        if let Some(kind) = kind.filter(|kind| !kind.eq_ignore_ascii_case("datetime-local")) {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "{}: a ZonedDatePicker's <input> is of type=\"datetime-local\", not {kind:?}",
                    markup.location()
                ),
            ));
        }
        let zone = (self.zone)(state);
        let options = self.configured(DatePickerOptions::with_texts(cx, true)?, &zone);
        let stored = self.lens.read(state, T::instant).flatten();
        let (value, offset) = match cx.input() {
            Some(input) => {
                let (time, offset) = sent(input);
                // What is no time of the clocks' change is shown as it was sent.
                let split = naive_of(time).is_some_and(|local| both(&local, &zone).is_some());
                let whole = input.first().map_or("", String::as_str);
                (if split { time } else { whole }.to_owned(), offset.to_owned())
            }
            None => (
                stored.map(|instant| local_text(instant, &zone)).unwrap_or_default(),
                String::new(),
            ),
        };
        let twice = Moment::parse(&value, true).and_then(|moment| {
            let both = both(&naive(&moment)?, &zone)?;
            let chosen = self.chosen(&both, &offset, stored);
            let offsets = both.map(|(at, offset)| (offset, chosen == Some(at)));
            Some(Twice { moment, offsets })
        });
        let picked = Picked {
            required: self.required || cx.is_required(),
            time: true,
            set_type: kind.is_none().then_some("datetime-local"),
            zone: Some(zone.to_string()),
            twice,
            validated: self.validated(&zone),
        };
        date_picker::render_picker(markup, cx, &options, &picked, value)
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        date_picker::styles(head);
        head.style(TIME_FIELD_CSS.url());
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Field(self))
    }
}

impl<S, L, T, F, Z, K> Field<S> for ZonedDatePicker<L, T, F, K>
where
    L: Binding<S, K, Value = T>,
    T: Instant + Send + Sync,
    F: Fn(&S) -> Z + Send + Sync,
    Z: TimeZone + Display + Send + 'static,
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

impl<L, T, F, K> ZonedDatePicker<L, T, F, K> {
    /// Reads the first of `input` strictly as a date and a time on the zone's clock, converts it to the moment, checks
    /// it is in the range and the validators take it, and writes it into `state`.
    fn take<S, Z>(
        &self,
        input: &[String],
        state: &mut S,
        cx: &PageContext<'_>,
    ) -> std::result::Result<(), ValidationError>
    where
        L: Binding<S, K, Value = T>,
        T: Instant,
        F: Fn(&S) -> Z,
        Z: TimeZone + Display + Send + 'static,
    {
        let (text, offset) = sent(input);
        if text.is_empty() && offset.is_empty() {
            if self.required || cx.is_required() {
                return Err(input::required());
            }
            self.lens.write(state, T::empty().ok_or_else(input::required)?);
            return Ok(());
        }
        if text.len() + offset.len() > MAX_INPUT {
            return Err(no_date_time());
        }
        let moment = Moment::parse(text, true).ok_or_else(no_date_time)?;
        let local = naive(&moment).ok_or_else(no_date_time)?;
        let zone = (self.zone)(state);
        let options = self.configured(DatePickerOptions::default(), &zone);
        let written = |instant: DateTime<Utc>| {
            Moment::parse(&local_text(instant, &zone), true).map_or_else(
                || instant.to_rfc3339(),
                |moment| date_picker::written(&moment, true, &options),
            )
        };
        let clocks = |key: &'static str| {
            ValidationError::new(key)
                .with("time", date_picker::written(&moment, true, &options))
                .with("zone", zone.to_string())
        };
        let instant = match both(&local, &zone) {
            Some(both) => {
                let stored = self.lens.read(state, T::instant).flatten();
                match self.chosen(&both, offset, stored) {
                    Some(at) => at,
                    None if offset.is_empty() => return Err(clocks("antilia-datepicker-twice")),
                    None => return Err(no_date_time()),
                }
            }
            None if !offset.is_empty() => return Err(no_date_time()),
            None => zone
                .from_local_datetime(&local)
                .single()
                .ok_or_else(|| clocks("antilia-datepicker-never"))?
                .with_timezone(&Utc),
        };
        if let Some(min) = self.min.filter(|min| instant < *min) {
            return Err(ValidationError::new("antilia-datepicker-too-early").with("min", written(min)));
        }
        if let Some(max) = self.max.filter(|max| instant > *max) {
            return Err(ValidationError::new("antilia-datepicker-too-late").with("max", written(max)));
        }
        let value = T::from_instant(instant);
        for validator in &self.validators {
            let zone = zone.clone();
            validate_changing(validator.as_ref(), &value, cx, move |error| {
                error.with_moments(|moment| moment.with_timezone(&zone).naive_local())
            })?;
        }
        self.lens.write(state, value);
        Ok(())
    }
}

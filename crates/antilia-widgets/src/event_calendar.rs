//! A calendar of events by month, week or day (#1889), drawn by the server: the events of the same time side by side,
//! each at its hour by a class of the style sheet `event-calendar.css`, so it needs no script and no `style` attribute.
//!
//! An [`EventCalendarState`], which the calendar reaches through a lens, keeps the view and a day of it, which the
//! links of its bar change. The page loads the events of its [`days`](EventCalendarState::days) alone:
//!
//! ```
//! use antilia_widgets::{CalendarEvent, EventCalendar, EventCalendarState};
//! use bails::{DataPage, InState, Loaded, PageContext, Result, lens};
//! # use bails::{Component, Container, ComponentExt};
//! # use chrono::NaiveDate;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Agenda {
//!     calendar: EventCalendarState,
//! }
//!
//! # struct Db;
//! # impl Db {
//! #     async fn meetings(&self, _days: std::ops::Range<NaiveDate>) -> Result<Vec<CalendarEvent>> { Ok(vec![]) }
//! # }
//! # fn db<'r>(_: &PageContext<'r>) -> &'r Db { &Db }
//! # fn today() -> NaiveDate { NaiveDate::default() }
//! # struct AgendaPage;
//! impl DataPage for AgendaPage {
//!     type Params = ();
//!     type State = Agenda;
//!     type Data = Vec<CalendarEvent>;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Agenda> {
//!         Ok(Agenda { calendar: EventCalendarState::new(today()) })
//!     }
//!
//!     async fn load(agenda: &Agenda, cx: &PageContext<'_>) -> Result<Vec<CalendarEvent>> {
//!         db(cx).meetings(agenda.calendar.days(cx.locale())).await
//!     }
//!
//!     fn build(_page: &Loaded<Agenda, Vec<CalendarEvent>>) -> Box<dyn Component<Loaded<Agenda, Vec<CalendarEvent>>>> {
//!         let calendar = EventCalendar::new(
//!             InState(lens!(Agenda => calendar)),
//!             |page: &Loaded<Agenda, Vec<CalendarEvent>>| page.data().clone(),
//!         )
//!         .today(|_| today());
//!         // The calendar of the page's template.
//! #       let _ = calendar;
//! #       Box::new(Container::empty())
//!     }
//! }
//! ```
//!
//! Its times are those of a clock on the wall, with no time zone: the application gives each event at the user's.

use std::fmt;
use std::future::ready;
use std::ops::Range;

use bails::asset::Asset;
use bails::{
    Args, BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Language, Lens, Markup,
    RenderContext, Result,
};
use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::calendar::{Calendar, Moment};
use crate::chart::{keyed_event, unhex};

/// The calendar's style sheet.
pub(crate) static EVENT_CALENDAR_CSS: Asset = Asset::new(
    "widgets/event-calendar.css",
    "text/css; charset=utf-8",
    include_bytes!("event_calendar.css"),
);

/// The most events a calendar shows, the first ones; those past them are left out.
pub const MOST_EVENTS: usize = 1000;

/// The most events a day of a month shows before a link to the others.
const MONTH_EVENTS: usize = 3;

/// The most events side by side: the others of that time are over the last ones.
const MOST_LANES: usize = 12;

/// How long an event is drawn at least, in minutes, so that its title has room.
const LEAST_MINUTES: u32 = 30;

const DAY_MINUTES: u32 = 24 * 60;

/// The events of the calendar's links.
const PREVIOUS: &str = "previous";
const NEXT: &str = "next";
const TODAY: &str = "today";
const VIEW: &str = "view-";
const DAY: &str = "day-";
const CLICK: &str = "event-";

/// How the event of a day's link writes it.
const DAY_FORMAT: &str = "%Y%m%d";

/// How many days a calendar shows at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CalendarView {
    /// The weeks of a month.
    #[default]
    Month,
    /// A week, by its hours.
    Week,
    /// A day, by its hours.
    Day,
}

impl CalendarView {
    const ALL: [Self; 3] = [Self::Month, Self::Week, Self::Day];

    fn name(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Week => "week",
            Self::Day => "day",
        }
    }
}

/// What an [`EventCalendar`] keeps in the page's state: its view, and a day of the month or the week shown, or the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventCalendarState {
    view: CalendarView,
    date: NaiveDate,
}

impl EventCalendarState {
    /// The month of `date`, such as today.
    pub fn new(date: NaiveDate) -> Self {
        Self {
            view: CalendarView::Month,
            date,
        }
    }

    /// The same day in `view`.
    pub fn view(mut self, view: CalendarView) -> Self {
        self.view = view;
        self
    }

    /// The view shown.
    pub fn shown_view(&self) -> CalendarView {
        self.view
    }

    /// The day shown, or a day of the month or the week shown.
    pub fn date(&self) -> NaiveDate {
        self.date
    }

    /// Shows `date` in `view`.
    pub fn show(&mut self, view: CalendarView, date: NaiveDate) {
        (self.view, self.date) = (view, date);
    }

    /// The days shown, the last one left out, whose events the page loads: those of a month are the whole weeks it is
    /// in, by the first day of the week of `locale`, the page's [`locale`](bails::PageContext::locale).
    pub fn days(&self, locale: &Language) -> Range<NaiveDate> {
        let week = |date: NaiveDate| {
            let back = (date.weekday().num_days_from_sunday() + 7 - u32::from(locale.first_day_of_week())) % 7;
            before(date, back)
        };
        match self.view {
            CalendarView::Month => {
                let first = before(self.date, self.date.day0());
                let last = before(first.checked_add_months(Months::new(1)).unwrap_or(first), 1);
                week(first)..after(week(last), 7)
            }
            CalendarView::Week => week(self.date)..after(week(self.date), 7),
            CalendarView::Day => self.date..after(self.date, 1),
        }
    }

    /// Goes to the month, the week or the day before or after; stays past the years a calendar has.
    fn turn(&mut self, forward: bool) {
        let to = match (self.view, forward) {
            (CalendarView::Month, true) => self.date.checked_add_months(Months::new(1)),
            (CalendarView::Month, false) => self.date.checked_sub_months(Months::new(1)),
            (CalendarView::Week, true) => self.date.checked_add_days(Days::new(7)),
            (CalendarView::Week, false) => self.date.checked_sub_days(Days::new(7)),
            (CalendarView::Day, true) => self.date.checked_add_days(Days::new(1)),
            (CalendarView::Day, false) => self.date.checked_sub_days(Days::new(1)),
        };
        if let Some(to) = to.filter(|date| (1..=9999).contains(&date.year())) {
            self.date = to;
        }
    }
}

fn before(date: NaiveDate, days: u32) -> NaiveDate {
    date.checked_sub_days(Days::new(days.into())).unwrap_or(date)
}

fn after(date: NaiveDate, days: u32) -> NaiveDate {
    date.checked_add_days(Days::new(days.into())).unwrap_or(date)
}

/// An event of a calendar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    title: String,
    start: NaiveDateTime,
    end: NaiveDateTime,
    all_day: bool,
    key: Option<String>,
    class: Option<String>,
}

impl CalendarEvent {
    /// An event titled `title` from `start` to `end`, of one day or more.
    pub fn new(title: impl Into<String>, start: NaiveDateTime, end: NaiveDateTime) -> Self {
        Self {
            title: title.into(),
            start,
            end: end.max(start),
            all_day: false,
            key: None,
            class: None,
        }
    }

    /// An event titled `title` of the whole days from `first` to `last`, that one too, without hours.
    pub fn all_day(title: impl Into<String>, first: NaiveDate, last: NaiveDate) -> Self {
        let end = after(last.max(first), 1);
        Self {
            all_day: true,
            ..Self::new(title, first.and_time(NaiveTime::MIN), end.and_time(NaiveTime::MIN))
        }
    }

    /// The same event, a link that sends `key` to the calendar's [handler](EventCalendar::on_click).
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// The same event, whose element has the class `class` too, for a color of the application's style sheet.
    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = Some(class.into());
        self
    }

    /// The minutes of `day` it takes, from the first to the last; `None` when it is not on that day.
    fn minutes_on(&self, day: NaiveDate) -> Option<(u32, u32)> {
        let midnight = day.and_time(NaiveTime::MIN);
        let of = |moment: NaiveDateTime| {
            let minutes = moment.signed_duration_since(midnight).num_minutes();
            u32::try_from(minutes.clamp(0, i64::from(DAY_MINUTES))).unwrap_or(0)
        };
        let next = midnight.checked_add_signed(TimeDelta::days(1)).unwrap_or(midnight);
        // One without a length is on the day it starts.
        let on = self.start < next && (self.end > midnight || self.start >= midnight);
        on.then(|| (of(self.start), of(self.end)))
    }

    /// Whether it takes all of `day`.
    fn fills(&self, day: NaiveDate) -> bool {
        self.all_day || self.minutes_on(day) == Some((0, DAY_MINUTES))
    }
}

type EventsOf<S> = dyn Fn(&S) -> Vec<CalendarEvent> + Send + Sync;
type TodayOf<S> = dyn Fn(&S) -> NaiveDate + Send + Sync;
type Clicked<S> = dyn Fn(&mut S, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync;

/// A calendar of the events of the state: see the [module](self).
pub struct EventCalendar<S, L> {
    state: L,
    events: Box<EventsOf<S>>,
    today: Option<Box<TodayOf<S>>>,
    hours: Range<u32>,
    on_click: Option<Box<Clicked<S>>>,
}

impl<S, L: Lens<S, Target = EventCalendarState>> EventCalendar<S, L> {
    /// A calendar of the events `events` gives, in any order, which keeps what it shows in the
    /// [`EventCalendarState`] `state` reaches. Those of other days than the shown ones are left out.
    pub fn new(state: L, events: impl Fn(&S) -> Vec<CalendarEvent> + Send + Sync + 'static) -> Self {
        Self {
            state,
            events: Box::new(events),
            today: None,
            hours: 8..18,
            on_click: None,
        }
    }

    /// The same calendar, which marks the day `today` gives, the user's, and has a link to it.
    pub fn today(mut self, today: impl Fn(&S) -> NaiveDate + Send + Sync + 'static) -> Self {
        self.today = Some(Box::new(today));
        self
    }

    /// The same calendar, whose weeks and days show at least the hours from `first` to `last`, from 0 to 24, and more
    /// where an event is before or after them; from 8 to 18 without it.
    pub fn hours(mut self, first: u8, last: u8) -> Self {
        let first = u32::from(first).min(23);
        self.hours = first..u32::from(last).clamp(first + 1, 24);
        self
    }

    /// The same calendar, whose events with a key are links: a click sends the key to `handler`, one of an event the
    /// calendar shows for the state as the click finds it, never another.
    pub fn on_click(
        mut self,
        handler: impl Fn(&mut S, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    fn calendar<'s>(&self, state: &'s S) -> Result<&'s EventCalendarState> {
        self.state
            .get(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the calendar is not there"))
    }

    /// The events of `days`, in their order: the earlier first, and of those that start together the longer.
    fn events_of(&self, state: &S, days: &Range<NaiveDate>) -> Vec<CalendarEvent> {
        let (from, to) = (days.start.and_time(NaiveTime::MIN), days.end.and_time(NaiveTime::MIN));
        let mut events = (self.events)(state);
        events.retain(|event| event.start < to && (event.end > from || event.start >= from));
        events.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
        events.truncate(MOST_EVENTS);
        events
    }

    fn handle(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let refused = || {
            Error::new(
                ErrorKind::BadRequest,
                format!("`{}` is no event of the calendar", event.name()),
            )
        };
        let name = event.name();
        let days = self.calendar(state)?.days(cx.locale());
        if let Some(key) = name.strip_prefix(CLICK) {
            let handler = self.on_click.as_ref().ok_or_else(refused)?;
            let key = unhex(key).ok_or_else(refused)?;
            let mut events = self.events_of(state, &days).into_iter();
            if events.any(|event| event.key.as_ref() == Some(&key)) {
                return handler(state, &key, cx);
            }
            // An event no longer there, as after another user's change: the calendar again.
            cx.keep_page();
            cx.add_self();
            return Ok(());
        }
        let today = self.today.as_ref().map(|today| today(state));
        let calendar = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the calendar is not there"))?;
        if name == PREVIOUS || name == NEXT {
            calendar.turn(name == NEXT);
        } else if name == TODAY {
            calendar.date = today.ok_or_else(refused)?;
        } else if let Some(view) = name.strip_prefix(VIEW) {
            calendar.view = CalendarView::ALL
                .into_iter()
                .find(|each| each.name() == view)
                .ok_or_else(refused)?;
        } else {
            let day = name
                .strip_prefix(DAY)
                .and_then(|day| NaiveDate::parse_from_str(day, DAY_FORMAT).ok())
                .filter(|day| days.contains(day))
                .ok_or_else(refused)?;
            calendar.show(CalendarView::Day, day);
        }
        cx.keep_page();
        cx.add_self();
        Ok(())
    }
}

/// A link of the calendar, or its text alone where the calendar is disabled.
#[derive(Default)]
struct Linked<'a> {
    class: &'a str,
    label: Option<&'a str>,
    current: Option<&'a str>,
}

impl Linked<'_> {
    fn write(&self, cx: &mut RenderContext<'_>, event: Option<&str>, body: impl FnOnce(&mut HtmlWriter)) {
        let urls = event
            .filter(|_| cx.is_enabled())
            .map(|event| (cx.link_url(event), cx.event_url(event)));
        let out = cx.out();
        let name = if urls.is_some() { "a" } else { "span" };
        out.markup(if urls.is_some() { "<a" } else { "<span" });
        out.attribute("class", self.class);
        if let Some((href, url)) = &urls {
            out.attribute("href", href);
            // A link of the page with its key holds its event's URL; the client takes it from there.
            if href == url {
                out.attribute("data-bails-on-click", url);
            } else {
                out.markup(" data-bails-on-click");
            }
            if let Some(label) = self.label {
                out.attribute("aria-label", label);
            }
        }
        if let Some(current) = self.current {
            out.attribute("aria-current", current);
        }
        out.markup(">");
        body(out);
        out.markup(if name == "a" { "</a>" } else { "</span>" });
    }
}

/// What the calendar's parts share as it renders.
struct Shown<'a> {
    names: Calendar,
    /// The first day of its weeks.
    first_day: u32,
    days: Vec<NaiveDate>,
    events: &'a [CalendarEvent],
    today: Option<NaiveDate>,
    month: u32,
    links: bool,
}

impl Shown<'_> {
    /// `minutes` of a day, as its clock tells them.
    fn time(&self, minutes: u32) -> String {
        let (hour, minute) = (minutes / 60 % 24, minutes % 60);
        if self.names.hour12 {
            let word = if hour < 12 { &self.names.am } else { &self.names.pm };
            format!("{}:{minute:02} {word}", (hour + 11) % 12 + 1)
        } else {
            format!("{hour:02}:{minute:02}")
        }
    }

    /// The whole name of `day`.
    fn name(&self, day: NaiveDate) -> String {
        self.fill(&self.names.day_label, day)
    }

    /// `template` with the parts of `day` in their places.
    fn fill(&self, template: &str, day: NaiveDate) -> String {
        template
            .replace("{weekday}", &self.names.weekdays[weekday(day)])
            .replace("{day}", &day.day().to_string())
            .replace("{month}", &self.names.months[day.month0() as usize])
            .replace("{year}", &day.year().to_string())
    }

    /// What the calendar shows, in its bar.
    fn title(&self, calendar: &EventCalendarState) -> String {
        let short = |day: Option<&NaiveDate>| {
            day.map(|day| self.names.format(&moment(*day), false))
                .unwrap_or_default()
        };
        match calendar.view {
            CalendarView::Month => self.fill(&self.names.month_title, calendar.date),
            CalendarView::Week => self
                .names
                .years_title
                .replace("{first}", &short(self.days.first()))
                .replace("{last}", &short(self.days.last())),
            CalendarView::Day => self.name(calendar.date),
        }
    }

    /// Writes `event` as `day` shows it: at its hours, its title and then when it is; in a list, its start first.
    fn write_event(&self, event: &CalendarEvent, day: NaiveDate, at_hours: bool, cx: &mut RenderContext<'_>) {
        let sent = event
            .key
            .as_ref()
            .filter(|_| self.links)
            .map(|key| keyed_event(CLICK, key));
        let class = match &event.class {
            Some(own) => format!("antilia-event-calendar-event {own}"),
            None => "antilia-event-calendar-event".to_owned(),
        };
        let time = event.minutes_on(day).filter(|_| !event.fills(day)).map(|(from, to)| {
            if from == to || !at_hours {
                self.time(from)
            } else {
                format!("{} – {}", self.time(from), self.time(to))
            }
        });
        Linked {
            class: &class,
            ..Linked::default()
        }
        .write(cx, sent.as_deref(), |out| {
            if at_hours {
                out.text(&event.title);
                out.markup(" ");
            }
            if let Some(time) = time {
                out.markup("<span class=\"antilia-event-calendar-time\">");
                out.text(&time);
                out.markup("</span> ");
            }
            if !at_hours {
                out.text(&event.title);
            }
        });
    }

    fn write_list<'e>(
        &self,
        events: impl Iterator<Item = &'e CalendarEvent>,
        day: NaiveDate,
        cx: &mut RenderContext<'_>,
    ) {
        let mut events = events.peekable();
        if events.peek().is_none() {
            return;
        }
        cx.out().markup("<ul class=\"antilia-event-calendar-list\">");
        for event in events {
            cx.out().markup("<li>");
            self.write_event(event, day, false, cx);
            cx.out().markup("</li>");
        }
        cx.out().markup("</ul>");
    }

    /// Opens the cell `<name` of `day`, marked if it is today or of another month.
    fn open_cell(&self, name: &str, class: &str, day: NaiveDate, out: &mut HtmlWriter) {
        let mut class = class.to_owned();
        if self.today == Some(day) {
            class.push_str(" antilia-event-calendar--today");
        }
        if day.month() != self.month && self.days.len() > 7 {
            class.push_str(" antilia-event-calendar--other");
        }
        out.markup(if name == "th" { "<th scope=\"col\"" } else { "<td" });
        out.attribute("class", &class);
        out.markup(">");
    }

    /// Writes the number of `day`, a link to it, with the name of its weekday before it when `named`.
    fn write_number(&self, day: NaiveDate, named: bool, cx: &mut RenderContext<'_>) {
        let label = self.name(day);
        Linked {
            class: "antilia-event-calendar-number",
            label: Some(&label),
            current: (self.today == Some(day)).then_some("date"),
        }
        .write(cx, Some(&format!("{DAY}{}", day.format(DAY_FORMAT))), |out| {
            if named {
                out.text(&self.names.weekdays_short[weekday(day)]);
                out.markup(" ");
            }
            out.text(&day.day().to_string());
        });
    }

    fn write_month(&self, cx: &mut RenderContext<'_>) -> Result<()> {
        let out = cx.out();
        out.markup("<table class=\"antilia-event-calendar-month\"><thead><tr>");
        for n in 0..7 {
            let day = ((self.first_day + n) % 7) as usize;
            out.markup("<th scope=\"col\"><abbr");
            out.attribute("title", &self.names.weekdays[day]);
            out.markup(">");
            out.text(&self.names.weekdays_short[day]);
            out.markup("</abbr></th>");
        }
        out.markup("</tr></thead><tbody>");
        for week in self.days.chunks(7) {
            cx.out().markup("<tr>");
            for day in week.iter().copied() {
                self.open_cell("td", "antilia-event-calendar-cell", day, cx.out());
                self.write_number(day, false, cx);
                let events: Vec<_> = self.on(day).collect();
                self.write_list(events.iter().copied().take(MONTH_EVENTS), day, cx);
                if let Some(more) = events.len().checked_sub(MONTH_EVENTS).filter(|more| *more > 0) {
                    let more = cx.text_with("antilia-event-calendar-more", &Args::new().with("count", more))?;
                    let label = format!("{}: {more}", self.name(day));
                    Linked {
                        class: "antilia-event-calendar-more",
                        label: Some(&label),
                        ..Linked::default()
                    }
                    .write(cx, Some(&format!("{DAY}{}", day.format(DAY_FORMAT))), |out| {
                        out.text(&more);
                    });
                }
                cx.out().markup("</td>");
            }
            cx.out().markup("</tr>");
        }
        cx.out().markup("</tbody></table>");
        Ok(())
    }

    fn on(&self, day: NaiveDate) -> impl Iterator<Item = &CalendarEvent> {
        self.events.iter().filter(move |event| event.minutes_on(day).is_some())
    }

    /// Writes the days by their hours, those of `hours` at least.
    fn write_hours(&self, hours: &Range<u32>, cx: &mut RenderContext<'_>) -> Result<()> {
        let timed: Vec<Vec<(&CalendarEvent, Place)>> = self.days.iter().map(|day| self.placed(*day)).collect();
        let (mut from, mut to) = (hours.start, hours.end);
        for (_, place) in timed.iter().flatten() {
            from = from.min(place.start / 60);
            to = to.max((place.start + place.length).div_ceil(60));
        }
        cx.out()
            .markup("<table class=\"antilia-event-calendar-hours\"><thead><tr><td></td>");
        for day in self.days.iter().copied() {
            self.open_cell("th", "antilia-event-calendar-head", day, cx.out());
            self.write_number(day, true, cx);
            cx.out().markup("</th>");
        }
        cx.out().markup("</tr></thead><tbody>");
        if self.days.iter().any(|day| self.on(*day).any(|event| event.fills(*day))) {
            let label = cx.text("antilia-event-calendar-all-day")?;
            let out = cx.out();
            out.markup("<tr class=\"antilia-event-calendar-all-day\"><th scope=\"row\">");
            out.text(&label);
            out.markup("</th>");
            for day in self.days.iter().copied() {
                self.open_cell("td", "antilia-event-calendar-cell", day, cx.out());
                self.write_list(self.on(day).filter(|event| event.fills(day)), day, cx);
                cx.out().markup("</td>");
            }
            cx.out().markup("</tr>");
        }
        let out = cx.out();
        out.markup("<tr><td class=\"antilia-event-calendar-scale\" aria-hidden=\"true\">");
        for hour in from..to {
            out.markup("<div>");
            out.text(&self.time(hour * 60));
            out.markup("</div>");
        }
        out.markup("</td>");
        for (day, events) in self.days.iter().copied().zip(&timed) {
            let out = cx.out();
            self.open_cell("td", "antilia-event-calendar-day", day, out);
            out.markup("<ul");
            out.attribute(
                "class",
                &format!(
                    "antilia-event-calendar-lanes antilia-from-{from} antilia-hours-{}",
                    to - from
                ),
            );
            out.markup(">");
            for (event, place) in events {
                cx.out().markup("<li");
                cx.out().attribute("class", &place.classes());
                cx.out().markup(">");
                self.write_event(event, day, true, cx);
                cx.out().markup("</li>");
            }
            cx.out().markup("</ul></td>");
        }
        cx.out().markup("</tr></tbody></table>");
        Ok(())
    }

    /// The events of `day` with hours, each at its place.
    fn placed(&self, day: NaiveDate) -> Vec<(&CalendarEvent, Place)> {
        let events: Vec<_> = self.on(day).filter(|event| !event.fills(day)).collect();
        let times: Vec<(u32, u32)> = events
            .iter()
            .filter_map(|event| event.minutes_on(day))
            .map(|(from, to)| (from, to.max(from + LEAST_MINUTES).min(DAY_MINUTES)))
            .collect();
        events
            .into_iter()
            .zip(lanes(&times).into_iter().zip(times))
            .map(|(event, ((lane, lanes), (start, end)))| {
                let place = Place {
                    start,
                    length: end - start,
                    lane,
                    lanes,
                };
                (event, place)
            })
            .collect()
    }
}

/// Where an event is drawn in its day: its first minute, how many it takes, and its place among those side by side.
struct Place {
    start: u32,
    length: u32,
    lane: usize,
    lanes: usize,
}

impl Place {
    /// The classes of the style sheet that put it there: its hour, tens of minutes and minutes, the same of its length,
    /// its lane and how many there are.
    fn classes(&self) -> String {
        let mut classes = format!("antilia-lane-{} antilia-lanes-{}", self.lane, self.lanes);
        for (prefix, minutes) in [("at", self.start), ("for", self.length)] {
            for (unit, n) in [("h", minutes / 60), ("t", minutes % 60 / 10), ("u", minutes % 10)] {
                if n > 0 {
                    classes.push_str(&format!(" antilia-{prefix}-{unit}{n}"));
                }
            }
        }
        classes
    }
}

/// The lane of each of `times`, in the order of their starts, and how many lanes those it meets have: the events of the
/// same time are side by side, all as wide, and one that meets none has its day's width.
fn lanes(times: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let mut placed = Vec::with_capacity(times.len());
    // When each lane of the group is free, and where the group starts.
    let mut free: Vec<u32> = Vec::new();
    let mut group = 0;
    for &(start, end) in times {
        if free.iter().all(|until| *until <= start) {
            close(&mut placed[group..], free.len());
            group = placed.len();
            free.clear();
        }
        let lane = match free.iter().position(|until| *until <= start) {
            Some(lane) => lane,
            None if free.len() < MOST_LANES => {
                free.push(0);
                free.len() - 1
            }
            None => MOST_LANES - 1,
        };
        free[lane] = free[lane].max(end);
        placed.push((lane, 0));
    }
    close(&mut placed[group..], free.len());
    placed
}

fn close(group: &mut [(usize, usize)], lanes: usize) {
    for (_, of) in group {
        *of = lanes;
    }
}

/// The number of the weekday of `day`, 0 for Sunday.
fn weekday(day: NaiveDate) -> usize {
    day.weekday().num_days_from_sunday() as usize
}

fn moment(day: NaiveDate) -> Moment {
    let small = |n: u32| u8::try_from(n).unwrap_or_default();
    Moment {
        year: u16::try_from(day.year()).unwrap_or_default(),
        month: small(day.month()),
        day: small(day.day()),
        hour: 0,
        minute: 0,
        second: 0,
    }
}

impl<S, L> Component<S> for EventCalendar<S, L>
where
    S: Send + Sync,
    L: Lens<S, Target = EventCalendarState>,
{
    fn deaf() -> bool {
        true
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
        if cx.markup_id(markup).is_none() || markup.element().is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("an EventCalendar needs an element of its own, at {}", markup.location()),
            ));
        }
        let calendar = self.calendar(state)?;
        let locale = cx.locale().clone();
        let days = calendar.days(&locale);
        let events = self.events_of(state, &days);
        let names = {
            let text = |key: &str, args: Option<&Args>| match args {
                Some(args) => cx.text_with(key, args),
                None => cx.text(key),
            };
            Calendar::of(&text, &locale, None, None)?
        };
        let shown = Shown {
            names,
            first_day: locale.first_day_of_week().into(),
            days: days.start.iter_days().take_while(|day| *day < days.end).collect(),
            events: &events,
            today: self.today.as_ref().map(|today| today(state)),
            month: calendar.date.month(),
            links: self.on_click.is_some(),
        };
        cx.append_attribute(
            "class",
            &format!(
                "antilia-event-calendar antilia-event-calendar--{}",
                calendar.view.name()
            ),
            " ",
        );
        cx.open_tag(markup);
        self.write_bar(calendar, &shown, cx)?;
        match calendar.view {
            CalendarView::Month => shown.write_month(cx)?,
            CalendarView::Week | CalendarView::Day => shown.write_hours(&self.hours, cx)?,
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(self.handle(event, state, cx)))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(EVENT_CALENDAR_CSS.url());
        Ok(())
    }
}

impl<S, L> EventCalendar<S, L> {
    /// Writes the links to the days before and after and to today, what is shown, and the links to the views.
    fn write_bar(&self, calendar: &EventCalendarState, shown: &Shown<'_>, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.out()
            .markup("<div class=\"antilia-event-calendar-bar\"><div class=\"antilia-event-calendar-links\">");
        for (event, sign) in [(PREVIOUS, Some("‹")), (TODAY, None), (NEXT, Some("›"))] {
            if event == TODAY && self.today.is_none() {
                continue;
            }
            let text = cx.text(&format!("antilia-event-calendar-{event}"))?;
            Linked {
                class: "antilia-event-calendar-link",
                label: sign.is_some().then_some(text.as_str()),
                current: None,
            }
            .write(cx, Some(event), |out| out.text(sign.unwrap_or(&text)));
        }
        cx.out()
            .markup("</div><div class=\"antilia-event-calendar-title\" aria-live=\"polite\">");
        cx.out().text(&shown.title(calendar));
        cx.out().markup("</div><div class=\"antilia-event-calendar-links\">");
        for view in CalendarView::ALL {
            let text = cx.text(&format!("antilia-event-calendar-{}", view.name()))?;
            Linked {
                class: "antilia-event-calendar-link",
                label: None,
                current: (view == calendar.view).then_some("true"),
            }
            .write(cx, Some(&format!("{VIEW}{}", view.name())), |out| out.text(&text));
        }
        cx.out().markup("</div></div>");
        Ok(())
    }
}

impl<S, L> fmt::Debug for EventCalendar<S, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventCalendar")
            .field("hours", &self.hours)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn event(start: &str, end: &str) -> CalendarEvent {
        CalendarEvent::new("x", start.parse().unwrap(), end.parse().unwrap())
    }

    #[test]
    fn events_that_meet_are_side_by_side_and_the_others_alone() {
        // Two at once, a third after the first beside the second, and one later alone.
        assert_eq!(
            lanes(&[(540, 600), (570, 660), (600, 660), (660, 700)]),
            [(0, 2), (1, 2), (0, 2), (0, 1)]
        );
        assert_eq!(lanes(&[]), []);
        let many = vec![(0, 60); 20];
        assert!(lanes(&many).iter().all(|(lane, of)| *lane < 12 && *of == 12));
    }

    #[test]
    fn a_view_has_its_days_by_the_first_day_of_the_locales_week() {
        let (us, spain) = (Language::parse("en-US").unwrap(), Language::parse("es-ES").unwrap());
        let mut state = EventCalendarState::new(date("2026-12-29"));
        assert_eq!(state.days(&us), date("2026-11-29")..date("2027-01-03"));
        assert_eq!(state.days(&spain), date("2026-11-30")..date("2027-01-04"));
        state.show(CalendarView::Week, date("2026-12-29"));
        assert_eq!(state.days(&us), date("2026-12-27")..date("2027-01-03"));
        assert_eq!(state.days(&spain), date("2026-12-28")..date("2027-01-04"));
        state.show(CalendarView::Day, date("2026-12-29"));
        assert_eq!(state.days(&us), date("2026-12-29")..date("2026-12-30"));
    }

    #[test]
    fn a_turn_goes_a_month_a_week_or_a_day_and_no_further_than_the_years() {
        let mut state = EventCalendarState::new(date("2027-01-31"));
        state.turn(true);
        assert_eq!(state.date(), date("2027-02-28"));
        state.show(CalendarView::Week, date("2027-01-01"));
        state.turn(false);
        assert_eq!(state.date(), date("2026-12-25"));
        state.show(CalendarView::Day, date("9999-12-31"));
        state.turn(true);
        assert_eq!(state.date(), date("9999-12-31"));
    }

    #[test]
    fn an_event_takes_the_minutes_of_each_of_its_days() {
        let night = event("2026-12-29T22:15:00", "2026-12-31T06:00:00");
        assert_eq!(night.minutes_on(date("2026-12-28")), None);
        assert_eq!(night.minutes_on(date("2026-12-29")), Some((1335, 1440)));
        assert!(night.fills(date("2026-12-30")));
        assert_eq!(night.minutes_on(date("2026-12-31")), Some((0, 360)));
        let midnight = event("2026-12-29T22:00:00", "2026-12-30T00:00:00");
        assert_eq!(midnight.minutes_on(date("2026-12-30")), None);
        let instant = event("2026-12-29T00:00:00", "2026-12-29T00:00:00");
        assert_eq!(instant.minutes_on(date("2026-12-29")), Some((0, 0)));
        assert_eq!(instant.minutes_on(date("2026-12-28")), None);
    }

    #[test]
    fn the_style_sheet_has_the_class_of_each_place() {
        let css = std::str::from_utf8(EVENT_CALENDAR_CSS.bytes()).unwrap();
        let mut classes = Vec::new();
        for minutes in 0..=DAY_MINUTES {
            let place = Place {
                start: minutes.min(DAY_MINUTES - 1),
                length: minutes,
                lane: minutes as usize % MOST_LANES,
                lanes: minutes as usize % MOST_LANES + 1,
            };
            classes.extend(place.classes().split(' ').map(str::to_owned));
        }
        classes.extend((0..24).map(|hour| format!("antilia-from-{hour}")));
        classes.extend((1..=24).map(|hours| format!("antilia-hours-{hours}")));
        classes.sort();
        classes.dedup();
        for class in classes {
            assert!(css.contains(&format!(".{class} {{")), "{class}");
        }
    }
}

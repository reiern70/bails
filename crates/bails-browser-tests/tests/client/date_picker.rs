//! The date pickers of Advanced Widgets, drawn by the server with Bails' own module (#229), in a browser: the calendar
//! the button or Alt+ArrowDown opens on the day chosen, with every key of the ARIA date picker dialog, Tab kept inside
//! it and Escape back to the box; the months of the year and twelve years in its title, read as they change; the days
//! out of the range, which are not chosen; what is typed, read as the page's language writes a date, in English,
//! Spanish and German; the week from Monday in Spanish; the clock of a time, its minutes' step and its AM and PM; a
//! change the server refuses; an update while the calendar is open; and the page without scripts, where the `<input>`
//! is the field. The states the module leaves a date picker in are those of the contract of `@antilia/rendered` (#400).

use antilia_widgets::{DatePicker, WidgetTextsExt, WidgetsExt};
use axum::Router;
use bails::{
    App, Button, Component, ComponentExt, FeedbackPanel, Form, Handle, Label, Link, Mode, Page, PageContext, Result,
    Texts, lens, template,
};
use bails_axum::RouterExt;
use bails_browser_tests::{Browser, Server, Tab, by_id, by_path, eventually};
use chrono::{NaiveDate, NaiveDateTime};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::markup_contract;

const FORM_DAY: Handle = Handle::new();
const FORM_MEETING: Handle = Handle::new();
const SAID: Handle = Handle::new();

#[template("date_picker_page.html")]
struct DatesView;

#[derive(Default, Serialize, Deserialize)]
struct Dates {
    day: Option<NaiveDate>,
    meeting: Option<NaiveDateTime>,
    fixed: Option<NaiveDate>,
    /// Whether the day is disabled: the server refuses its change, though the page still sends it.
    locked: bool,
    /// Whether the meeting is read-only.
    closed: bool,
    /// What happened last.
    said: String,
}

fn shown<T: ToString>(value: Option<T>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

struct DatesPage;

impl Page for DatesPage {
    type Params = ();
    type State = Dates;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Dates> {
        Ok(Dates {
            day: NaiveDate::from_ymd_opt(2027, 2, 14),
            fixed: NaiveDate::from_ymd_opt(2027, 2, 14),
            ..Dates::default()
        })
    }

    fn build(_dates: &Dates) -> Box<dyn Component<Dates>> {
        Box::new(DatesView {
            lock: Link::new(|dates: &mut Dates, cx| {
                dates.locked = true;
                cx.keep_page();
            }),
            close: Link::new(|dates: &mut Dates, cx| {
                dates.closed = !dates.closed;
                cx.add(&FORM_MEETING);
            }),
            again: Link::new(|_: &mut Dates, cx| cx.add(&FORM_DAY)),
            said: Label::new(|dates: &Dates| dates.said.clone()).handle(SAID),
            messages: FeedbackPanel::new().with_markup_id(),
            form: Form::new(dates_view::Form {
                day: DatePicker::new(lens!(Dates => day))
                    .min("2027-01-10")
                    .max("2027-03-20")
                    .on_update("change", |dates: &mut Dates, cx| {
                        dates.said = format!("day {}", shown(dates.day));
                        cx.add(&SAID);
                    })
                    .enabled_when(|dates: &Dates| !dates.locked)
                    .handle(FORM_DAY),
                meeting: DatePicker::new(lens!(Dates => meeting))
                    .configure(|options| options.minute_step = Some(15))
                    .on_update("change", |dates: &mut Dates, cx| {
                        dates.said = format!("meeting {}", shown(dates.meeting));
                        cx.add(&SAID);
                    })
                    .set_attribute("readonly", |dates: &Dates| dates.closed)
                    .handle(FORM_MEETING),
                fixed: DatePicker::new(lens!(Dates => fixed)),
                send: Button::new(|dates: &mut Dates, _| {
                    dates.said = format!("sent {} / {}", shown(dates.day), shown(dates.meeting));
                }),
            }),
        })
    }
}

/// Serves the page in `language` alone.
async fn serve(language: &str) -> Server {
    let texts = Texts::builder()
        .add(language, "")
        .widget_texts(&[language])
        .default_language(language)
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DatesPage>("/dates")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    Server::start(Router::new().bails(app)).await
}

/// Serves the page in `language`, and opens it once its date pickers started.
async fn page(language: &str) -> (Server, Browser, Tab) {
    let server = serve(language).await;
    let browser = Browser::launch().await;
    let tab = browser.open(&server.url("/dates")).await;
    started(&tab).await;
    (server, browser, tab)
}

/// Waits until the client and the module started: every date picker's `<input>` is hidden from the reader.
async fn started(tab: &Tab) {
    tab.wait_for(
        "window.Bails !== undefined && document.readyState === 'complete' && \
         [...document.querySelectorAll('input.antilia-datepicker-native')]\
         .every((input) => input.getAttribute('aria-hidden') === 'true')",
    )
    .await;
}

/// The id of the box of the date picker at `path`.
fn text(path: &str) -> String {
    format!("bails-{path}-control-text")
}

/// The id of the `<input>` of the date picker at `path`.
fn input(path: &str) -> String {
    format!("bails-{path}-control")
}

/// The id of the calendar of the date picker at `path`.
fn calendar(path: &str) -> String {
    format!("bails-{path}-control-calendar")
}

/// The id of the title of the calendar of the date picker at `path`.
fn title(path: &str) -> String {
    format!("bails-{path}-control-title")
}

/// The selector of the button that opens the calendar of the date picker at `path`.
fn toggle(path: &str) -> String {
    format!("{} .antilia-datepicker-toggle", by_id(&format!("bails-{path}")))
}

/// The selector of the element of class `class` in the calendar of the date picker at `path`.
fn in_calendar(path: &str, class: &str) -> String {
    format!("{} .{class}", by_id(&calendar(path)))
}

/// The JavaScript expression of the element of id `id`.
fn element(id: &str) -> String {
    format!("document.getElementById({id:?})")
}

/// The JavaScript expression of whether the calendar of the date picker at `path` is open.
fn open(path: &str) -> String {
    format!(
        "({}.nextElementSibling.getAttribute('aria-expanded') === 'true' && {}.matches(':popover-open'))",
        element(&text(path)),
        element(&calendar(path))
    )
}

/// The JavaScript expression of whether the calendar of the date picker at `path` is closed and hidden.
fn closed(path: &str) -> String {
    format!(
        "(() => {{ const calendar = {}; return {}.nextElementSibling.getAttribute('aria-expanded') === 'false' && \
         calendar.hidden && !calendar.matches(':popover-open'); }})()",
        element(&calendar(path)),
        element(&text(path))
    )
}

/// The JavaScript expression of what has the focus: a day, month or year by its value, else an element by its id or
/// its first class.
const FOCUSED: &str = "(document.activeElement?.getAttribute('data-value') ?? (document.activeElement?.id || \
                       document.activeElement?.classList[0]) ?? '')";

/// Waits until `condition` holds; when it does not in time, the failure says what the date picker at `path` showed.
async fn until(tab: &Tab, path: &str, condition: &str) {
    let state = format!(
        "JSON.stringify({{ focused: {FOCUSED}, text: {0}.value, value: {1}.value, title: {2}.textContent, \
         open: {3}, view: {4}.querySelector('.antilia-datepicker-body').dataset.view, said: \
         byPath('said')?.textContent, messages: byPath('messages')?.textContent }})",
        element(&text(path)),
        element(&input(path)),
        element(&title(path)),
        open(path),
        element(&calendar(path)),
    );
    let last = std::sync::Mutex::new(String::new());
    eventually(
        condition,
        || async {
            let (holds, seen): (bool, String) = tab.eval(&format!("[!!({condition}), {state}]")).await;
            *last.lock().expect("no test panicked holding it") = seen;
            holds.then_some(())
        },
        || format!("the page showed {}", last.lock().expect("no test panicked holding it")),
    )
    .await;
}

/// Waits until the calendar of the date picker at `path` is open, its title `title`, the focus on `focused`.
async fn showing(tab: &Tab, path: &str, title_text: &str, focused: &str) {
    until(
        tab,
        path,
        &format!(
            "{} && {}.textContent === {title_text:?} && {FOCUSED} === {focused:?}",
            open(path),
            element(&title(path))
        ),
    )
    .await;
}

/// Waits until the calendar of the date picker at `path` is closed, and the focus on its box.
async fn shut(tab: &Tab, path: &str) {
    until(
        tab,
        path,
        &format!("{} && {FOCUSED} === {:?}", closed(path), text(path)),
    )
    .await;
}

/// Waits until the date picker at `path` holds `value` and its box shows `shown`.
async fn holding(tab: &Tab, path: &str, value: &str, shown: &str) {
    until(
        tab,
        path,
        &format!(
            "{}.value === {value:?} && {}.value === {shown:?}",
            element(&input(path)),
            element(&text(path))
        ),
    )
    .await;
}

/// Waits until the date picker at `path` has no date and its box keeps `shown`, marked invalid.
async fn unreadable(tab: &Tab, path: &str, shown: &str) {
    holding(tab, path, "", shown).await;
    until(
        tab,
        path,
        &format!(
            "{}.getAttribute('aria-invalid') === 'true' && {}.classList.contains('antilia-datepicker-invalid')",
            element(&text(path)),
            element(&format!("bails-{path}"))
        ),
    )
    .await;
}

/// Waits until the label `said` shows `text`.
async fn said(tab: &Tab, text: &str) {
    tab.wait_for(&format!("byPath('said').textContent === {text:?}")).await;
}

/// Empties the box of the date picker at `path`, focuses it, and types `typed` into it, a key at a time.
async fn typed(tab: &Tab, path: &str, typed: &str) {
    tab.run(&format!(
        "(() => {{ const box = {}; box.focus(); box.value = ''; }})()",
        element(&text(path))
    ))
    .await;
    tab.type_text(typed).await;
}

/// Empties the focused field of the clock and types `typed` into it.
async fn clocked(tab: &Tab, typed: &str) {
    tab.run("document.activeElement.value = ''").await;
    tab.type_text(typed).await;
}

/// The JavaScript expression of the texts of the calendar's buttons of class `class`, at `path`.
fn texts(path: &str, class: &str) -> String {
    format!(
        "[...{}.querySelectorAll('.{class}')].map((button) => button.textContent)",
        element(&calendar(path))
    )
}

/// The JavaScript expression of the values of the calendar's buttons of class `class` at `path` that are disabled.
fn disabled(path: &str, class: &str) -> String {
    format!(
        "[...{}.querySelectorAll('.{class}[aria-disabled=\"true\"]')].map((button) => button.dataset.value)",
        element(&calendar(path))
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_calendar_opens_on_the_day_chosen_and_its_keys_move_and_choose() {
    let (server, browser, tab) = page("en").await;
    let day = "form:day";

    // The label names the box and the calendar; the <input> is out of the reader's and the keyboard's way.
    assert_eq!(
        tab.eval::<Vec<Option<String>>>(&format!(
            "[{}.getAttribute('aria-labelledby'), {}.getAttribute('aria-labelledby'), {}.getAttribute('tabindex')]",
            element(&text(day)),
            element(&calendar(day)),
            element(&input(day))
        ))
        .await,
        [
            Some("day-label".to_owned()),
            Some("day-label".to_owned()),
            Some("-1".to_owned())
        ]
    );

    // The button opens it on the day chosen: six weeks from Sunday, the names as text, today marked.
    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-14").await;
    let grid: (usize, Vec<String>, String, Option<String>, String) = tab
        .eval(&format!(
            "(() => {{ const grid = {0}.querySelector('table'); return [\
             grid.querySelectorAll('button.antilia-datepicker-day').length, \
             [...grid.querySelectorAll('th')].map((th) => th.textContent + '/' + th.abbr), \
             grid.querySelector('button').dataset.value, \
             grid.getAttribute('aria-labelledby'), \
             grid.querySelector('[data-value=\"2027-02-14\"]').getAttribute('aria-label')]; }})()",
            element(&calendar(day))
        ))
        .await;
    assert_eq!(grid.0, 42);
    assert_eq!(
        grid.1,
        [
            "Sun/Sunday",
            "Mon/Monday",
            "Tue/Tuesday",
            "Wed/Wednesday",
            "Thu/Thursday",
            "Fri/Friday",
            "Sat/Saturday"
        ]
    );
    assert_eq!(grid.2, "2027-01-31");
    assert_eq!(grid.3.as_deref(), Some(title(day).as_str()));
    assert_eq!(grid.4, "Sunday, February 14, 2027");
    assert_eq!(
        tab.eval::<Option<String>>(&format!("{}.getAttribute('aria-live')", element(&title(day))))
            .await
            .as_deref(),
        Some("polite"),
        "the title is read as it changes"
    );

    // The arrows by a day and a week, Home and End to the week's ends, Page Up and Down by a month, with Shift a year.
    for (key, shifted, focused, month) in [
        ("ArrowRight", false, "2027-02-15", "February 2027"),
        ("ArrowDown", false, "2027-02-22", "February 2027"),
        ("ArrowLeft", false, "2027-02-21", "February 2027"),
        ("ArrowUp", false, "2027-02-14", "February 2027"),
        ("End", false, "2027-02-20", "February 2027"),
        ("Home", false, "2027-02-14", "February 2027"),
        ("PageDown", false, "2027-03-14", "March 2027"),
        ("PageDown", true, "2028-03-14", "March 2028"),
        ("PageUp", true, "2027-03-14", "March 2027"),
        ("PageUp", false, "2027-02-14", "February 2027"),
    ] {
        if shifted {
            tab.press_shifted(key).await;
        } else {
            tab.press(key).await;
        }
        showing(&tab, day, month, focused).await;
    }

    // Tab and Shift+Tab go round the calendar's buttons; Today is not offered out of the range.
    for (shifted, focused) in [
        (false, "antilia-datepicker-clear"),
        (false, "antilia-datepicker-previous"),
        (false, title(day).as_str()),
        (false, "antilia-datepicker-next"),
        (false, "2027-02-14"),
        (true, "antilia-datepicker-next"),
        (false, "2027-02-14"),
    ] {
        if shifted {
            tab.press_shifted("Tab").await;
        } else {
            tab.press("Tab").await;
        }
        until(&tab, day, &format!("{FOCUSED} === {focused:?}")).await;
    }

    // Enter chooses: the calendar closes, the box shows the day and has the focus, the server takes it.
    tab.press("ArrowRight").await;
    tab.press("Enter").await;
    shut(&tab, day).await;
    holding(&tab, day, "2027-02-15", "02/15/2027").await;
    said(&tab, "day 2027-02-15").await;

    // Alt+ArrowDown opens it from the box, and Space chooses.
    tab.press_alt("ArrowDown").await;
    showing(&tab, day, "February 2027", "2027-02-15").await;
    tab.press("ArrowRight").await;
    tab.press(" ").await;
    shut(&tab, day).await;
    said(&tab, "day 2027-02-16").await;

    // ArrowDown alone opens nothing; Escape closes the calendar with nothing chosen.
    tab.press("ArrowDown").await;
    assert!(tab.eval::<bool>(&closed(day)).await);
    tab.press_alt("ArrowDown").await;
    showing(&tab, day, "February 2027", "2027-02-16").await;
    tab.press("ArrowLeft").await;
    tab.press("Escape").await;
    shut(&tab, day).await;
    holding(&tab, day, "2027-02-16", "02/16/2027").await;

    // The button closes it too, as a press outside the date picker does.
    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-16").await;
    tab.click(&toggle(day)).await;
    shut(&tab, day).await;
    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-16").await;
    tab.click("#outside").await;
    until(&tab, day, &closed(day)).await;

    let sent: Vec<String> = server
        .ajax()
        .into_iter()
        .filter_map(|exchange| exchange.field("day").map(str::to_owned))
        .collect();
    assert_eq!(
        sent,
        ["2027-02-15", "2027-02-16"],
        "only the <input> is sent, as ISO text"
    );
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_title_shows_the_months_and_the_years_and_the_days_out_of_the_range_are_not_chosen() {
    let (_server, browser, tab) = page("en").await;
    let day = "form:day";

    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-14").await;

    // The months of the year: those out of the range are not offered.
    tab.click(&by_id(&title(day))).await;
    showing(&tab, day, "2027", "2").await;
    assert_eq!(
        tab.eval::<Vec<String>>(&texts(day, "antilia-datepicker-month")).await,
        [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"
        ]
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&disabled(day, "antilia-datepicker-month"))
            .await,
        ["4", "5", "6", "7", "8", "9", "10", "11", "12"]
    );
    assert_eq!(
        tab.eval::<String>(&format!(
            "{}.querySelector('[data-value=\"2\"]').getAttribute('aria-label')",
            element(&calendar(day))
        ))
        .await,
        "February 2027"
    );
    tab.press("ArrowDown").await;
    showing(&tab, day, "2027", "5").await;
    tab.press("Enter").await;
    showing(&tab, day, "2027", "5").await;
    tab.press("ArrowUp").await;
    showing(&tab, day, "2027", "2").await;

    // Twelve years, whose title is no button; then a year's months, and a month's days.
    tab.click(&by_id(&title(day))).await;
    showing(&tab, day, "2017 – 2028", "2027").await;
    assert!(tab.eval::<bool>(&format!("{}.disabled", element(&title(day)))).await);
    assert_eq!(
        tab.eval::<Vec<String>>(&texts(day, "antilia-datepicker-year"))
            .await
            .len(),
        12
    );
    assert_eq!(
        tab.eval::<Vec<String>>(&disabled(day, "antilia-datepicker-year"))
            .await
            .len(),
        11,
        "2027 alone is in the range"
    );
    tab.press("Enter").await;
    showing(&tab, day, "2027", "2").await;
    tab.press("ArrowLeft").await;
    tab.press("Enter").await;
    showing(&tab, day, "January 2027", "2027-01-14").await;

    // Before the first day: the focus goes there, but nothing is chosen, by the keys nor the pointer.
    assert_eq!(
        tab.eval::<Vec<String>>(&disabled(day, "antilia-datepicker-day")).await,
        [
            "2026-12-27",
            "2026-12-28",
            "2026-12-29",
            "2026-12-30",
            "2026-12-31",
            "2027-01-01",
            "2027-01-02",
            "2027-01-03",
            "2027-01-04",
            "2027-01-05",
            "2027-01-06",
            "2027-01-07",
            "2027-01-08",
            "2027-01-09"
        ]
    );
    tab.press("Home").await;
    showing(&tab, day, "January 2027", "2027-01-10").await;
    tab.press("ArrowLeft").await;
    showing(&tab, day, "January 2027", "2027-01-09").await;
    tab.press("Enter").await;
    showing(&tab, day, "January 2027", "2027-01-09").await;
    tab.click(&format!("{} [data-value=\"2027-01-05\"]", by_id(&calendar(day))))
        .await;
    until(&tab, day, &open(day)).await;
    holding(&tab, day, "2027-02-14", "02/14/2027").await;

    // The previous and next buttons move by a month.
    tab.click(&in_calendar(day, "antilia-datepicker-next")).await;
    until(
        &tab,
        day,
        &format!("{}.textContent === 'February 2027'", element(&title(day))),
    )
    .await;
    tab.click(&format!("{} [data-value=\"2027-02-10\"]", by_id(&calendar(day))))
        .await;
    shut(&tab, day).await;
    holding(&tab, day, "2027-02-10", "02/10/2027").await;
    said(&tab, "day 2027-02-10").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn what_is_typed_is_read_as_english_writes_a_date_and_a_date_out_of_the_range_is_refused() {
    let (_server, browser, tab) = page("en").await;
    let day = "form:day";

    // The numbers in the pattern's order, a year of two digits in this century; Enter takes them, and sends no form.
    typed(&tab, day, "2/3/27").await;
    tab.press("Enter").await;
    holding(&tab, day, "2027-02-03", "02/03/2027").await;
    said(&tab, "day 2027-02-03").await;

    // Text that is no date stays in the box, marked invalid, and empties the field as the box is left.
    typed(&tab, day, "someday").await;
    tab.press("Tab").await;
    unreadable(&tab, day, "someday").await;
    said(&tab, "day ").await;
    typed(&tab, day, "02/30/2027").await;
    tab.press("Tab").await;
    unreadable(&tab, day, "02/30/2027").await;

    // A day out of the range shows invalid, and the server refuses it: the page shows it with the field marked.
    tab.run("window.marker = 'kept'").await;
    typed(&tab, day, "1/5/2027").await;
    tab.press("Enter").await;
    tab.wait_for("window.marker === undefined").await;
    started(&tab).await;
    until(
        &tab,
        day,
        &format!(
            "{0}.value === '01/05/2027' && {0}.getAttribute('aria-invalid') === 'true' && \
             {1}.classList.contains('antilia-datepicker-invalid')",
            element(&text(day)),
            element(&format!("bails-{day}"))
        ),
    )
    .await;
    assert_eq!(tab.text(&by_path("said")).await, "day ", "the handler never ran");

    // Now in the range: the server takes it.
    typed(&tab, day, "3/20/27").await;
    tab.press("Enter").await;
    said(&tab, "day 2027-03-20").await;

    // Once the box shows the date, Enter sends the form.
    tab.press("Enter").await;
    said(&tab, "sent 2027-03-20 / ").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_picker_of_a_time_keeps_its_calendar_open_for_the_clock() {
    let (_server, browser, tab) = page("en").await;
    let meeting = "form:meeting";

    // Choosing a day keeps the calendar open, with the time now at the minutes' step, and the focus on the hour.
    tab.click(&toggle(meeting)).await;
    until(&tab, meeting, &open(meeting)).await;
    let today: String = tab.eval(FOCUSED).await;
    tab.press("Enter").await;
    until(
        &tab,
        meeting,
        &format!(
            "{FOCUSED} === 'antilia-datepicker-hour' && /^{today}T\\d\\d:(00|15|30|45)$/.test({}.value)",
            element(&input(meeting))
        ),
    )
    .await;
    assert!(tab.eval::<bool>(&open(meeting)).await, "the calendar stays open");

    // The clock: an hour of 12, the minutes, and the afternoon.
    clocked(&tab, "2").await;
    tab.press("Tab").await;
    clocked(&tab, "30").await;
    tab.press("Tab").await;
    until(&tab, meeting, &format!("{FOCUSED} === 'antilia-datepicker-period'")).await;
    let morning: bool = tab
        .eval(&format!("{}.value.endsWith('T02:30')", element(&input(meeting))))
        .await;
    tab.press("Enter").await;
    let (hour, word) = if morning { ("14", "PM") } else { ("02", "AM") };
    until(
        &tab,
        meeting,
        &format!(
            "{}.value === '{today}T{hour}:30' && \
             {}.querySelector('.antilia-datepicker-period').textContent === '{word}'",
            element(&input(meeting)),
            element(&calendar(meeting))
        ),
    )
    .await;

    // Close closes it, the box shows the date and the time.
    tab.click(&in_calendar(meeting, "antilia-datepicker-close")).await;
    shut(&tab, meeting).await;
    let (year, month, date) = (&today[..4], &today[5..7], &today[8..10]);
    holding(
        &tab,
        meeting,
        &format!("{today}T{hour}:30"),
        &format!("{month}/{date}/{year}, 02:30 {word}"),
    )
    .await;
    said(&tab, &format!("meeting {today} {hour}:30:00")).await;

    // Typed: the words of the morning and the afternoon, in any case.
    typed(&tab, meeting, "03/01/2027, 9:15 pm").await;
    tab.press("Enter").await;
    holding(&tab, meeting, "2027-03-01T21:15", "03/01/2027, 09:15 PM").await;
    said(&tab, "meeting 2027-03-01 21:15:00").await;
    typed(&tab, meeting, "3/1/2027 12:05 a.m.").await;
    tab.press("Enter").await;
    holding(&tab, meeting, "2027-03-01T00:05", "03/01/2027, 12:05 AM").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn in_spanish_the_week_starts_on_monday_the_clock_has_24_hours_and_dates_are_typed_day_first() {
    let (_server, browser, tab) = page("es").await;
    let day = "form:day";

    tab.click(&toggle(day)).await;
    showing(&tab, day, "Febrero de 2027", "2027-02-14").await;
    let grid: (String, String, String) = tab
        .eval(&format!(
            "(() => {{ const grid = {}.querySelector('table'); return [grid.querySelector('th').textContent, \
             grid.querySelector('button').dataset.value, \
             grid.querySelector('[data-value=\"2027-02-14\"]').getAttribute('aria-label')]; }})()",
            element(&calendar(day))
        ))
        .await;
    assert_eq!(
        grid,
        (
            "lun".to_owned(),
            "2027-02-01".to_owned(),
            "domingo, 14 de febrero de 2027".to_owned()
        )
    );
    tab.press("Home").await;
    showing(&tab, day, "Febrero de 2027", "2027-02-08").await;
    tab.press("Escape").await;
    shut(&tab, day).await;

    typed(&tab, day, "3/2/27").await;
    tab.press("Enter").await;
    holding(&tab, day, "2027-02-03", "03/02/2027").await;

    let meeting = "form:meeting";
    tab.click(&toggle(meeting)).await;
    until(&tab, meeting, &open(meeting)).await;
    assert_eq!(
        tab.eval::<(String, bool)>(&format!(
            "[{0}.querySelector('.antilia-datepicker-hour').max, \
             {0}.querySelector('.antilia-datepicker-period') === null]",
            element(&calendar(meeting))
        ))
        .await,
        ("23".to_owned(), true)
    );
    tab.press("Escape").await;
    typed(&tab, meeting, "1/3/2027 18:45").await;
    tab.press("Enter").await;
    holding(&tab, meeting, "2027-03-01T18:45", "01/03/2027, 18:45").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn in_german_dates_are_typed_with_dots() {
    let (_server, browser, tab) = page("de").await;
    let day = "form:day";

    assert_eq!(
        tab.eval::<(String, String)>(&format!("[{0}.placeholder, {0}.value]", element(&text(day))))
            .await,
        ("TT.MM.JJJJ".to_owned(), "14.02.2027".to_owned())
    );
    typed(&tab, day, "3.2.2027").await;
    tab.press("Enter").await;
    holding(&tab, day, "2027-02-03", "03.02.2027").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_change_the_server_refuses_shows_the_date_it_had() {
    let (server, browser, tab) = page("en").await;
    let day = "form:day";

    let before = server.ajax().len();
    tab.click(&by_path("lock")).await;
    server.wait_for_answers(before + 1).await;
    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-14").await;
    tab.press("ArrowRight").await;
    tab.press("Enter").await;
    let exchanges = server.wait_for_answers(before + 2).await;
    assert_eq!(exchanges[before + 1].field("day"), Some("2027-02-15"));
    assert_eq!(exchanges[before + 1].status, Some(StatusCode::FORBIDDEN));
    holding(&tab, day, "2027-02-14", "02/14/2027").await;
    assert_eq!(tab.text(&by_path("said")).await, "");
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn a_readonly_date_is_not_changed_by_mouse_or_keyboard() {
    let (_server, browser, tab) = page("en").await;
    let fixed = "form:fixed";

    tab.click(&toggle(fixed)).await;
    assert!(tab.eval::<bool>(&closed(fixed)).await, "the button opens nothing");
    tab.run(&format!("{}.focus()", element(&text(fixed)))).await;
    tab.type_text("01/05/2027").await;
    tab.press_alt("ArrowDown").await;
    assert!(tab.eval::<bool>(&closed(fixed)).await, "Alt+ArrowDown opens nothing");
    holding(&tab, fixed, "2027-02-14", "02/14/2027").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_state_makes_a_date_read_only_and_back() {
    let (_server, browser, tab) = page("en").await;
    let meeting = "form:meeting";
    let read_only = |on: bool| {
        format!(
            "{0}.readOnly === {on} && {1}.readOnly === {on} && {0}.nextElementSibling.disabled === {on}",
            element(&text(meeting)),
            element(&input(meeting))
        )
    };

    tab.run("byPath('close').click()").await;
    until(&tab, meeting, &read_only(true)).await;
    tab.run(&format!("{}.focus()", element(&text(meeting)))).await;
    tab.press_alt("ArrowDown").await;
    assert!(tab.eval::<bool>(&closed(meeting)).await, "Alt+ArrowDown opens nothing");

    tab.run("byPath('close').click()").await;
    until(&tab, meeting, &read_only(false)).await;
    tab.click(&toggle(meeting)).await;
    until(&tab, meeting, &open(meeting)).await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn an_update_while_the_calendar_is_open_keeps_it_open_on_its_day() {
    let (server, browser, tab) = page("en").await;
    let day = "form:day";

    tab.click(&toggle(day)).await;
    showing(&tab, day, "February 2027", "2027-02-14").await;
    tab.press("PageDown").await;
    tab.press("ArrowRight").await;
    showing(&tab, day, "March 2027", "2027-03-15").await;
    let before = server.ajax().len();

    // The update comes by a link the page clicks, so the press does not close the calendar.
    tab.run("byPath('again').click()").await;
    server.wait_for_answers(before + 1).await;
    showing(&tab, day, "March 2027", "2027-03-15").await;
    tab.press("Enter").await;
    said(&tab, "day 2027-03-15").await;
    browser.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn without_scripts_the_input_is_the_field() {
    let server = serve("en").await;
    let browser = Browser::launch().await;
    let tab = browser.open_without_scripts(&server.url("/dates")).await;

    let shows = |id: String| {
        format!(
            "(() => {{ const box = {}.getBoundingClientRect(); return box.width > 20 && box.height > 10; }})()",
            element(&id)
        )
    };
    assert!(tab.eval::<bool>(&shows(input("form:day"))).await, "the <input> shows");
    assert!(!tab.eval::<bool>(&shows(text("form:day"))).await, "the box does not");
    assert_eq!(
        tab.eval::<(String, String, String)>(&format!("[{0}.type, {0}.min, {0}.max]", element(&input("form:day"))))
            .await,
        ("date".to_owned(), "2027-01-10".to_owned(), "2027-03-20".to_owned())
    );
    tab.run(&format!(
        "{}.value = '2027-03-01'; {}.value = '2027-03-02T10:30';",
        element(&input("form:day")),
        element(&input("form:meeting"))
    ))
    .await;
    tab.run(&format!("document.querySelector({:?}).focus()", by_path("form:send")))
        .await;
    tab.press("Enter").await;
    tab.wait_for(&format!(
        "document.querySelector({:?})?.textContent === 'sent 2027-03-01 / 2027-03-02 10:30:00'",
        by_path("said")
    ))
    .await;
    assert!(server.ajax().is_empty(), "no Ajax without scripts");
    browser.close().await;
}

#[template("date_picker_contract.html")]
struct ContractView;

/// The dates of the date pickers of the contract's fixtures.
#[derive(Default, Serialize, Deserialize)]
struct Fixed {
    birthday: Option<NaiveDate>,
    arrival: Option<NaiveDate>,
    departure: Option<NaiveDateTime>,
    meeting: Option<NaiveDateTime>,
    locked: Option<NaiveDate>,
}

/// A page whose date pickers have the dates and the options of the contract's fixtures.
struct ContractPage;

impl Page for ContractPage {
    type Params = ();
    type State = Fixed;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Fixed> {
        let fifth = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        Ok(Fixed {
            arrival: Some(fifth),
            departure: fifth.and_hms_opt(14, 30, 0),
            meeting: fifth.and_hms_opt(9, 15, 0),
            locked: NaiveDate::from_ymd_opt(2027, 3, 10),
            ..Fixed::default()
        })
    }

    fn build(_fixed: &Fixed) -> Box<dyn Component<Fixed>> {
        Box::new(ContractView {
            form: Form::new(contract_view::Form {
                birthday: DatePicker::new(lens!(Fixed => birthday)),
                arrival: DatePicker::new(lens!(Fixed => arrival))
                    .required()
                    .min(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
                    .max("2027-12-31"),
                departure: DatePicker::new(lens!(Fixed => departure))
                    .min("2027-01-01T09:00")
                    .max("2027-12-31")
                    .configure(|options| options.minute_step = Some(15)),
                meeting: DatePicker::new(lens!(Fixed => meeting)).configure(|options| {
                    options.first_day_of_week = Some(1);
                    options.hour12 = Some(false);
                }),
                locked: DatePicker::new(lens!(Fixed => locked)).enabled_when(|_: &Fixed| false),
                save: Button::new(|_: &mut Fixed, _cx| {}),
            }),
        })
    }
}

/// The contract's day of today, in the page's clock: its fixtures were drawn on 12 January 2027.
const TODAY_OF_THE_FIXTURES: &str = "(() => { const Real = Date; const today = new Real(2027, 0, 12, 10, 0).getTime(); \
     window.Date = class extends Real { constructor(...args) { if (args.length === 0) { super(today); } \
     else { super(...args); } } static now() { return today; } }; return true; })()";

/// Opens the page of the contract's date pickers, in English, once they started, its today that of the fixtures.
async fn contract_tab(browser: &Browser, server: &Server) -> Tab {
    let tab = browser.open(&server.url("/date-pickers")).await;
    started(&tab).await;
    assert!(tab.eval::<bool>(TODAY_OF_THE_FIXTURES).await);
    tab
}

/// The page's markup without the places the module gives the calendars through the CSSOM.
async fn unplaced(tab: &Tab) -> String {
    tab.eval(
        "(() => { const page = document.documentElement.cloneNode(true); \
         for (const each of page.querySelectorAll('.antilia-datepicker-popup')) { each.removeAttribute('style'); } \
         return page.outerHTML; })()",
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a browser test: cargo test -p bails-browser-tests -- --ignored"]
async fn the_states_the_module_leaves_keep_the_contract_of_advanced_widgets() {
    let texts = Texts::builder()
        .add("en", "")
        .widget_texts(&["en"])
        .default_language("en")
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<ContractPage>("/date-pickers")
        .widgets()
        .texts(texts)
        .mode(Mode::Development)
        .build();
    let server = Server::start(Router::new().bails(app)).await;
    let browser = Browser::launch().await;
    let contract = markup_contract::contract("date-picker");
    let check = |state: &str, fixture: &str, html: &str| {
        let element = match state {
            "time-open" => "#departure",
            "unreadable" => "#birthday",
            _ => "#arrival",
        };
        markup_contract::check(&contract, state, fixture, html, element)
    };
    let view =
        |view: &str| format!("document.querySelector('#arrival .antilia-datepicker-body').dataset.view === '{view}'");

    let tab = contract_tab(&browser, &server).await;
    tab.click("#arrival .antilia-datepicker-toggle").await;
    tab.wait_for(&format!(
        "document.getElementById('arrival').classList.contains('antilia-datepicker-open') && \
         document.activeElement?.getAttribute('data-value') === '2027-01-05' && {}",
        view("days")
    ))
    .await;
    let html = unplaced(&tab).await;
    assert_eq!(check("open", "open.html", &html), Vec::<String>::new(), "{html}");

    tab.click("#arrival-control-title").await;
    tab.wait_for(&view("months")).await;
    let html = unplaced(&tab).await;
    assert_eq!(check("months", "months.html", &html), Vec::<String>::new(), "{html}");

    tab.click("#arrival-control-title").await;
    tab.wait_for(&view("years")).await;
    let html = unplaced(&tab).await;
    assert_eq!(check("years", "years.html", &html), Vec::<String>::new(), "{html}");

    tab.press("Escape").await;
    tab.wait_for("!document.getElementById('arrival').classList.contains('antilia-datepicker-open')")
        .await;
    tab.click("#departure .antilia-datepicker-toggle").await;
    tab.wait_for("document.getElementById('departure').classList.contains('antilia-datepicker-open')")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("time-open", "time-open.html", &html),
        Vec::<String>::new(),
        "{html}"
    );

    // A field near the bottom of the window, whose calendar has no room below it.
    let tab = contract_tab(&browser, &server).await;
    tab.run(
        "(() => { const field = document.querySelector('#arrival .antilia-datepicker-field'); \
         const room = document.createElement('div'); \
         room.style.height = `${innerHeight - field.getBoundingClientRect().bottom - 8}px`; \
         document.body.prepend(room); })()",
    )
    .await;
    tab.click("#arrival .antilia-datepicker-toggle").await;
    tab.wait_for("document.getElementById('arrival').classList.contains('antilia-datepicker-up')")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(check("open-up", "open-up.html", &html), Vec::<String>::new(), "{html}");

    // A date before the first, typed: the module shows it invalid, which the server would refuse.
    let tab = contract_tab(&browser, &server).await;
    tab.run("(() => { const box = document.getElementById('arrival-control-text'); box.focus(); box.value = ''; })()")
        .await;
    tab.type_text("12/31/2026").await;
    tab.press("Enter").await;
    tab.wait_for("document.getElementById('arrival').classList.contains('antilia-datepicker-invalid')")
        .await;
    let html = unplaced(&tab).await;
    assert_eq!(check("outside", "outside.html", &html), Vec::<String>::new(), "{html}");

    // Text that is no date, typed: the module keeps it in the box, marked invalid, and the server takes no date.
    let tab = contract_tab(&browser, &server).await;
    tab.run("(() => { const box = document.getElementById('birthday-control-text'); box.focus(); box.value = ''; })()")
        .await;
    tab.type_text("someday").await;
    tab.press("Tab").await;
    tab.wait_for(
        "document.getElementById('birthday').classList.contains('antilia-datepicker-invalid') \
         && document.getElementById('birthday-control-text').value === 'someday' \
         && document.getElementById('birthday-control').value === ''",
    )
    .await;
    let html = unplaced(&tab).await;
    assert_eq!(
        check("unreadable", "unreadable.html", &html),
        Vec::<String>::new(),
        "{html}"
    );
    browser.close().await;
}

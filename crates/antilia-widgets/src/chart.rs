//! A chart the server draws as SVG (#881): bars for categories, a line for periods, or a pie for the parts of a whole
//! (#1885), each point a link that sends its key to the server, with JavaScript or without. No script draws it; the
//! style sheet `chart.css` colors it.
//!
//! ```
//! use antilia_widgets::chart::{Chart, ChartKind, Point};
//!
//! struct Sales {
//!     months: Vec<(String, f64)>,
//! }
//!
//! let chart = Chart::new(|sales: &Sales| {
//!     sales.months.iter().map(|(month, total)| Point::new(month.clone(), *total)).collect()
//! })
//! .kind(|_: &Sales| ChartKind::Line)
//! .title(|_: &Sales| "Sales by month".to_owned());
//! # let _ = chart;
//! ```

use std::fmt::Write as _;
use std::future::ready;

use bails::asset::Asset;
use bails::components::LabelValue;
use bails::form::MessageText;
use bails::{
    BoxFuture, Component, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Markup, RenderContext, Result,
};

/// The chart's style sheet.
pub(crate) static CHART_CSS: Asset = Asset::new(
    "widgets/chart.css",
    "text/css; charset=utf-8",
    include_bytes!("chart.css"),
);

/// The most points a chart draws; those past it are left out.
pub const MAX_POINTS: usize = 100;

/// The most characters of a point's label under its bar; its whole label is its title.
const LABEL_CHARS: usize = 16;

/// The prefix of the event of a point's link, before its key in hexadecimal.
const POINT_EVENT: &str = "point-";

/// The text of a chart without points.
const EMPTY: &str = "antilia-chart-empty";

/// The text of the parts of a pie drawn as one.
const OTHERS: &str = "antilia-chart-others";

/// The most parts a pie draws, each of its own color; of more, the smallest are one part, the others.
pub const MAX_PARTS: usize = 8;

/// The size of the drawing, in the units of its `viewBox`, and the room around the plot for the axis' labels.
const WIDTH: f64 = 640.0;
const HEIGHT: f64 = 320.0;
const LEFT: f64 = 64.0;
const RIGHT: f64 = 16.0;
const TOP: f64 = 16.0;
const BOTTOM: f64 = 80.0;

/// The width of a digit of a value written on the drawing, about.
const DIGIT: f64 = 7.0;

/// The center of a pie and its radius, and where the legend beside it starts and the height of a row of it.
const PIE_X: f64 = 160.0;
const PIE_Y: f64 = HEIGHT / 2.0;
const PIE_RADIUS: f64 = 136.0;
const LEGEND_X: f64 = 336.0;
const LEGEND_ROW: f64 = 28.0;

/// How a chart draws its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    /// A bar for each, as for categories.
    #[default]
    Bars,
    /// A line through them, as for periods.
    Line,
    /// A slice of a pie for each, as for the parts of a whole, with a legend of its value and its share. A value
    /// below zero is no part and is left out; of more than [`MAX_PARTS`], the smallest are one part, without a link.
    Pie,
}

/// A point of a chart: its label, its value, and the key its link sends, if it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// What it shows as, under its bar: a string, or a [`Text`](bails::Text) in the page's language (#1854).
    pub label: MessageText,
    /// Its value, finite.
    pub value: f64,
    /// The key its link sends to the chart's handler; `None` for a point without a link.
    pub key: Option<String>,
}

impl Point {
    /// A point labelled `label` of `value`, without a link.
    pub fn new(label: impl Into<MessageText>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
            key: None,
        }
    }

    /// The same point, a link that sends `key` to the chart's handler.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl Point {
    /// Its label once it is in a language, as [`Chart`] renders it.
    fn label(&self) -> &str {
        self.label.plain().unwrap_or_default()
    }
}

type Points<S> = dyn Fn(&S) -> Vec<Point> + Send + Sync;
type KindOf<S> = dyn Fn(&S) -> ChartKind + Send + Sync;
type WholeOf<S> = dyn Fn(&S) -> bool + Send + Sync;
type TitleOf<S> = dyn Fn(&S) -> MessageText + Send + Sync;
type Clicked<S> = dyn Fn(&mut S, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync;

/// A chart of the points of the state, drawn by the server as SVG: see the [module](self).
pub struct Chart<S> {
    points: Box<Points<S>>,
    kind: Box<KindOf<S>>,
    title: Box<TitleOf<S>>,
    whole: Box<WholeOf<S>>,
    values: bool,
    on_click: Option<Box<Clicked<S>>>,
}

impl<S> Chart<S> {
    /// A chart of bars of the points `points` gives, without a title, whose points are no links.
    pub fn new(points: impl Fn(&S) -> Vec<Point> + Send + Sync + 'static) -> Self {
        Self {
            points: Box::new(points),
            kind: Box::new(|_| ChartKind::Bars),
            title: Box::new(|_| MessageText::from("")),
            whole: Box::new(|_| false),
            values: false,
            on_click: None,
        }
    }

    /// The same chart, drawn as `kind` gives.
    pub fn kind(mut self, kind: impl Fn(&S) -> ChartKind + Send + Sync + 'static) -> Self {
        self.kind = Box::new(kind);
        self
    }

    /// The same chart, with the title `title` gives, a string or a [`Text`](bails::Text) in the page's language
    /// (#1854), which assistive technologies tell.
    pub fn title<T: Into<MessageText>>(mut self, title: impl Fn(&S) -> T + Send + Sync + 'static) -> Self {
        self.title = Box::new(move |state| title(state).into());
        self
    }

    /// The same chart, whose values are whole numbers when `whole` says so, as counts are: its axis has whole numbers
    /// alone.
    pub fn whole(mut self, whole: impl Fn(&S) -> bool + Send + Sync + 'static) -> Self {
        self.whole = Box::new(whole);
        self
    }

    /// The same chart, with the value of each point written on it: of one in so many where they are too close. The
    /// legend of a pie always tells them.
    pub fn show_values(mut self) -> Self {
        self.values = true;
        self
    }

    /// The same chart, whose points with a key are links: a click sends the key to `handler`, one of a point the
    /// chart shows for the state as the event finds it, never another.
    pub fn on_click(
        mut self,
        handler: impl Fn(&mut S, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl<S: Send + Sync> Component<S> for Chart<S> {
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
        let mut points = (self.points)(state);
        points.retain(|point| point.value.is_finite());
        let kind = (self.kind)(state);
        if kind == ChartKind::Pie {
            points = parts(points, || cx.text(OTHERS))?;
        } else {
            points.truncate(MAX_POINTS);
        }
        for point in &mut points {
            let label = std::mem::replace(&mut point.label, MessageText::from(""));
            point.label = label.into_label(cx)?.into();
        }
        cx.append_attribute("class", "antilia-chart", " ");
        cx.open_tag(markup);
        if points.is_empty() {
            let text = cx.text(EMPTY)?;
            let out = cx.out();
            out.markup("<p class=\"antilia-chart-empty\">");
            out.text(&text);
            out.markup("</p>");
        } else {
            let links: Vec<Option<(String, String)>> = points
                .iter()
                .map(|point| {
                    let key = point
                        .key
                        .as_ref()
                        .filter(|_| self.on_click.is_some() && cx.is_enabled())?;
                    let event = point_event(key);
                    Some((cx.link_url(&event), cx.event_url(&event)))
                })
                .collect();
            let title = (self.title)(state).into_label(cx)?;
            let out = cx.out();
            if kind == ChartKind::Pie {
                draw_pie(out, &points, &links, &title);
            } else {
                let axis = Axis {
                    whole: (self.whole)(state),
                    values: self.values,
                };
                draw(out, kind, axis, &points, &links, &title);
            }
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let clicked = (|| {
            let handler = self.on_click.as_ref()?;
            let key = unhex(event.name().strip_prefix(POINT_EVENT)?)?;
            Some((handler, key))
        })();
        let Some((handler, key)) = clicked else {
            return Box::pin(ready(Err(Error::new(
                ErrorKind::BadRequest,
                format!("`{}` is no event of the chart", event.name()),
            ))));
        };
        // A pie draws the greatest of all its points, however many they are.
        let most = if (self.kind)(state) == ChartKind::Pie {
            usize::MAX
        } else {
            MAX_POINTS
        };
        let shown = (self.points)(state)
            .into_iter()
            .take(most)
            .any(|point| point.key.as_deref() == Some(key.as_str()));
        if !shown {
            // A point no longer shown, as after another user's change: the chart again.
            cx.add_self();
            return Box::pin(ready(Ok(())));
        }
        Box::pin(ready(handler(state, &key, cx)))
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(CHART_CSS.url());
        Ok(())
    }
}

/// The name of the event of the link of the point keyed `key`.
fn point_event(key: &str) -> String {
    keyed_event(POINT_EVENT, key)
}

/// The name of an event that sends `key`: `prefix`, then the key in hexadecimal, which any event name holds.
pub(crate) fn keyed_event(prefix: &str, key: &str) -> String {
    let mut name = String::with_capacity(prefix.len() + 2 * key.len());
    name.push_str(prefix);
    for byte in key.bytes() {
        let _ = write!(name, "{byte:02x}");
    }
    name
}

/// The text `hex` writes as pairs of hexadecimal digits; `None` for anything else.
pub(crate) fn unhex(hex: &str) -> Option<String> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

/// `value` as the chart shows it: whole, or with at most two decimals.
pub fn shown(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

/// The parts of a pie: `points` but those below zero, the smallest of more than [`MAX_PARTS`] as one named `others`.
fn parts(mut points: Vec<Point>, others: impl FnOnce() -> Result<String>) -> Result<Vec<Point>> {
    points.retain(|point| point.value >= 0.0);
    if points.len() <= MAX_PARTS {
        return Ok(points);
    }
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|a, b| points[*b].value.total_cmp(&points[*a].value));
    let mut kept = order[..MAX_PARTS - 1].to_vec();
    kept.sort_unstable();
    let rest = order[MAX_PARTS - 1..].iter().map(|n| points[*n].value).sum();
    let mut parts: Vec<Point> = kept.into_iter().map(|n| points[n].clone()).collect();
    parts.push(Point::new(others()?, rest));
    Ok(parts)
}

/// What a chart's axis says of its values.
#[derive(Clone, Copy, Default)]
struct Axis {
    whole: bool,
    values: bool,
}

/// The bounds and the step of the axis of values from `low` to `high`: round numbers, 0 within them, and `whole`
/// numbers alone.
fn axis(low: f64, high: f64, whole: bool) -> (f64, f64, f64) {
    let (low, high) = (low.min(0.0), high.max(0.0));
    let span = if high > low { high - low } else { 1.0 };
    let raw = if whole { (span / 4.0).max(1.0) } else { span / 4.0 };
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|n| n * magnitude)
        .find(|step| *step >= raw)
        .unwrap_or(10.0 * magnitude);
    let (bottom, top) = ((low / step).floor() * step, (high / step).ceil() * step);
    (bottom, if top > bottom { top } else { bottom + step }, step)
}

/// A coordinate, to a tenth.
fn at(n: f64) -> String {
    format!("{n:.1}")
}

/// `label` cut to [`LABEL_CHARS`] characters, with an ellipsis when it was longer.
fn cut(label: &str) -> String {
    if label.chars().count() > LABEL_CHARS {
        let mut cut: String = label.chars().take(LABEL_CHARS - 1).collect();
        cut.push('…');
        cut
    } else {
        label.to_owned()
    }
}

/// Opens the SVG of a chart named `title`.
fn open(out: &mut HtmlWriter, title: &str) {
    out.markup("<svg class=\"antilia-chart-svg\"");
    out.attribute("viewBox", &format!("0 0 {WIDTH} {HEIGHT}"));
    out.markup(" role=\"img\"");
    if !title.is_empty() {
        out.attribute("aria-label", title);
    }
    out.markup(">");
    if !title.is_empty() {
        out.markup("<title>");
        out.text(title);
        out.markup("</title>");
    }
}

/// Opens the link of a point, of its URL and its event's, that says `told`.
fn open_link(out: &mut HtmlWriter, (href, url): &(String, String), told: &str) {
    out.markup("<a class=\"antilia-chart-link\"");
    out.attribute("href", href);
    // A link of the page with its key holds its event's URL; the client takes it from there.
    if href == url {
        out.attribute("data-bails-on-click", url);
    } else {
        out.markup(" data-bails-on-click");
    }
    out.attribute("aria-label", told);
    out.markup(">");
}

/// Writes the SVG of the pie of `points`, from the top clockwise, with its legend.
fn draw_pie(out: &mut HtmlWriter, points: &[Point], links: &[Option<(String, String)>], title: &str) {
    let total: f64 = points.iter().map(|point| point.value).sum();
    open(out, title);
    out.markup("<circle class=\"antilia-chart-pie\" fill=\"none\"");
    out.attribute("cx", &at(PIE_X));
    out.attribute("cy", &at(PIE_Y));
    out.attribute("r", &at(PIE_RADIUS));
    out.markup("/>");
    #[allow(clippy::cast_precision_loss)]
    let first_row = PIE_Y - LEGEND_ROW * (points.len() as f64 - 1.0) / 2.0;
    let mut from = 0.0;
    for (n, point) in points.iter().enumerate() {
        let share = if total > 0.0 { point.value / total } else { 0.0 };
        let measured = format!("{} ({}%)", shown(point.value), shown((share * 1000.0).round() / 10.0));
        let told = format!("{}: {measured}", point.label());
        let link = links.get(n).and_then(Option::as_ref);
        if let Some(link) = link {
            open_link(out, link, &told);
        }
        let class = format!("antilia-chart-part antilia-chart-part-{}", n + 1);
        if share > 0.0 {
            // An arc that ends where it starts draws nothing, so a part that is the whole is a circle.
            let name = if share > 0.9999 { "circle" } else { "path" };
            out.markup(if name == "circle" { "<circle" } else { "<path" });
            out.attribute("class", &class);
            if name == "circle" {
                out.attribute("cx", &at(PIE_X));
                out.attribute("cy", &at(PIE_Y));
                out.attribute("r", &at(PIE_RADIUS));
            } else {
                let on = |turn: f64| {
                    let (sin, cos) = (turn * std::f64::consts::TAU).sin_cos();
                    format!("{:.2} {:.2}", PIE_X + PIE_RADIUS * sin, PIE_Y - PIE_RADIUS * cos)
                };
                let path = format!(
                    "M{PIE_X} {PIE_Y}L{}A{PIE_RADIUS} {PIE_RADIUS} 0 {} 1 {}Z",
                    on(from),
                    u8::from(share > 0.5),
                    on(from + share),
                );
                out.attribute("d", &path);
            }
            out.markup("><title>");
            out.text(&told);
            out.markup("</title>");
            out.markup(if name == "circle" { "</circle>" } else { "</path>" });
            from += share;
        }
        #[allow(clippy::cast_precision_loss)]
        let row = first_row + LEGEND_ROW * n as f64;
        out.markup("<rect width=\"12\" height=\"12\" rx=\"2\"");
        out.attribute("class", &class);
        out.attribute("x", &at(LEGEND_X));
        out.attribute("y", &at(row - 6.0));
        out.markup("/><text class=\"antilia-chart-legend\" dominant-baseline=\"middle\"");
        out.attribute("x", &at(LEGEND_X + 20.0));
        out.attribute("y", &at(row));
        out.markup(">");
        out.text(&format!("{}: {measured}", cut(point.label())));
        out.markup("</text>");
        if link.is_some() {
            out.markup("</a>");
        }
    }
    out.markup("</svg>");
}

/// Writes the SVG of the bars or the line of `points`, the link and the event URL of each in `links`.
fn draw(
    out: &mut HtmlWriter,
    kind: ChartKind,
    Axis { whole, values }: Axis,
    points: &[Point],
    links: &[Option<(String, String)>],
    title: &str,
) {
    let low = points.iter().map(|point| point.value).fold(f64::INFINITY, f64::min);
    let high = points.iter().map(|point| point.value).fold(f64::NEG_INFINITY, f64::max);
    let (bottom, top, step) = axis(low, high, whole);
    let plot_width = WIDTH - LEFT - RIGHT;
    let plot_height = HEIGHT - TOP - BOTTOM;
    let y = |value: f64| TOP + plot_height * (top - value) / (top - bottom);
    #[allow(clippy::cast_precision_loss)]
    let band = plot_width / points.len() as f64;
    #[allow(clippy::cast_precision_loss)]
    let x = |n: usize| LEFT + band * (n as f64 + 0.5);

    open(out, title);
    // The grid and the values of the axis.
    let mut tick = bottom;
    while tick <= top + step / 2.0 {
        out.markup("<line class=\"antilia-chart-grid");
        if tick == 0.0 {
            out.markup(" antilia-chart-zero");
        }
        out.markup("\"");
        out.attribute("x1", &at(LEFT));
        out.attribute("x2", &at(WIDTH - RIGHT));
        out.attribute("y1", &at(y(tick)));
        out.attribute("y2", &at(y(tick)));
        out.markup("/><text class=\"antilia-chart-tick\" text-anchor=\"end\" dominant-baseline=\"middle\"");
        out.attribute("x", &at(LEFT - 6.0));
        out.attribute("y", &at(y(tick)));
        out.markup(">");
        out.text(&shown(tick));
        out.markup("</text>");
        tick += step;
    }
    if kind == ChartKind::Line {
        let line: Vec<String> = points
            .iter()
            .enumerate()
            .map(|(n, point)| format!("{},{}", at(x(n)), at(y(point.value))))
            .collect();
        out.markup("<polyline class=\"antilia-chart-line\" fill=\"none\"");
        out.attribute("points", &line.join(" "));
        out.markup("/>");
    }
    // Every label when they fit, else one in so many.
    let every = points.len().div_ceil(24).max(1);
    let slanted = points.len() > 6;
    // Below the values of the bars under zero.
    let labels_y = HEIGHT - BOTTOM + if values && low < 0.0 { 28.0 } else { 14.0 };
    let longest = points.iter().map(|point| shown(point.value).len()).max().unwrap_or(0);
    #[allow(clippy::cast_precision_loss)]
    let needed = DIGIT * (longest as f64 + 1.0);
    let mut written = 0;
    for (n, point) in points.iter().enumerate() {
        let told = format!("{}: {}", point.label(), shown(point.value));
        let link = links.get(n).and_then(Option::as_ref);
        if let Some(link) = link {
            open_link(out, link, &told);
        }
        match kind {
            ChartKind::Bars => {
                let (from, to) = (y(point.value.max(0.0)), y(point.value.min(0.0)));
                out.markup("<rect class=\"antilia-chart-bar\"");
                out.attribute("x", &at(x(n) - band * 0.35));
                out.attribute("y", &at(from));
                out.attribute("width", &at(band * 0.7));
                out.attribute("height", &at((to - from).max(0.5)));
                out.markup(">");
            }
            ChartKind::Line | ChartKind::Pie => {
                out.markup("<circle class=\"antilia-chart-point\" r=\"4\"");
                out.attribute("cx", &at(x(n)));
                out.attribute("cy", &at(y(point.value)));
                out.markup(">");
            }
        }
        out.markup("<title>");
        out.text(&told);
        out.markup("</title>");
        out.markup(if kind == ChartKind::Bars {
            "</rect>"
        } else {
            "</circle>"
        });
        // One in so many as leave each its room.
        #[allow(clippy::cast_precision_loss)]
        let room = n == 0 || band * (n - written) as f64 >= needed;
        if values && room {
            written = n;
            let y = if point.value < 0.0 {
                y(point.value) + 14.0
            } else {
                y(point.value) - if kind == ChartKind::Bars { 4.0 } else { 8.0 }
            };
            out.markup("<text class=\"antilia-chart-value\" text-anchor=\"middle\"");
            out.attribute("x", &at(x(n)));
            out.attribute("y", &at(y));
            out.markup(">");
            out.text(&shown(point.value));
            out.markup("</text>");
        }
        if link.is_some() {
            out.markup("</a>");
        }
        if n % every == 0 {
            let (label_x, label_y) = (x(n), labels_y);
            out.markup("<text class=\"antilia-chart-label\"");
            out.attribute("x", &at(label_x));
            out.attribute("y", &at(label_y));
            if slanted {
                out.markup(" text-anchor=\"end\"");
                out.attribute("transform", &format!("rotate(-40 {} {})", at(label_x), at(label_y)));
            } else {
                out.markup(" text-anchor=\"middle\"");
            }
            out.markup(">");
            out.text(&cut(point.label()));
            out.markup("</text>");
        }
    }
    out.markup("</svg>");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_through_its_event_and_back() {
        let event = point_event("2026-02 <ü>");
        assert!(event.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        assert_eq!(
            unhex(event.strip_prefix(POINT_EVENT).unwrap()).as_deref(),
            Some("2026-02 <ü>")
        );
        assert_eq!(unhex("4"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn the_axis_is_of_round_numbers_from_zero() {
        assert_eq!(axis(3.0, 17.0, false), (0.0, 20.0, 5.0));
        assert_eq!(axis(-3.0, 9.0, false), (-5.0, 10.0, 5.0));
        assert_eq!(axis(5.0, 5.0, false), (0.0, 6.0, 2.0));
        assert_eq!(axis(0.0, 0.0, false), (0.0, 0.5, 0.5));
    }

    #[test]
    fn the_axis_of_whole_numbers_has_no_halves() {
        assert_eq!(axis(1.0, 1.0, true), (0.0, 1.0, 1.0));
        assert_eq!(axis(0.0, 0.0, true), (0.0, 1.0, 1.0));
        assert_eq!(axis(-1.0, 5.0, true), (-2.0, 6.0, 2.0));
        assert_eq!(axis(3.0, 17.0, true), (0.0, 20.0, 5.0));
    }

    fn drawn(kind: ChartKind, values: bool, points: &[Point]) -> String {
        let mut out = HtmlWriter::new();
        draw(&mut out, kind, Axis { whole: true, values }, points, &[], "");
        out.into_string()
    }

    #[test]
    fn a_value_is_written_on_its_bar_when_asked() {
        let points = [Point::new("Yes", 3.0), Point::new("No", -1.0)];
        assert!(!drawn(ChartKind::Bars, false, &points).contains("antilia-chart-value"));
        let svg = drawn(ChartKind::Bars, true, &points);
        assert_eq!(svg.matches("class=\"antilia-chart-value\"").count(), 2, "{svg}");
        assert!(svg.contains(">3</text>") && svg.contains(">-1</text>"), "{svg}");
    }

    #[test]
    fn values_too_close_are_written_one_in_so_many() {
        let points: Vec<Point> = (0..100).map(|n| Point::new("x", 1000.0 + f64::from(n))).collect();
        let written = drawn(ChartKind::Line, true, &points)
            .matches("antilia-chart-value")
            .count();
        assert!((10..=16).contains(&written), "{written}");
    }

    fn pie(points: &[Point]) -> String {
        let mut out = HtmlWriter::new();
        draw_pie(&mut out, points, &[], "");
        out.into_string()
    }

    #[test]
    fn a_pie_has_a_slice_and_a_row_of_its_legend_for_each_part() {
        let svg = pie(&[Point::new("Yes", 3.0), Point::new("No", 1.0), Point::new("Blank", 0.0)]);
        assert_eq!(svg.matches("<path").count(), 2, "{svg}");
        assert_eq!(svg.matches("<text").count(), 3, "{svg}");
        assert!(
            svg.contains("d=\"M160 160L160.00 24.00A136 136 0 1 1 24.00 160.00Z\""),
            "{svg}"
        );
        assert!(svg.contains("Yes: 3 (75%)") && svg.contains("Blank: 0 (0%)"), "{svg}");
    }

    #[test]
    fn a_part_that_is_the_whole_is_a_circle_and_none_is_an_empty_one() {
        let whole = pie(&[Point::new("Yes", 3.0), Point::new("No", 0.0)]);
        assert_eq!(whole.matches("<circle").count(), 2, "{whole}");
        let none = pie(&[Point::new("Yes", 0.0)]);
        assert_eq!(none.matches("<circle").count(), 1, "{none}");
        assert!(none.contains("Yes: 0 (0%)"), "{none}");
    }

    #[test]
    fn the_smallest_of_many_parts_are_one_and_those_below_zero_none() {
        let points = (1..=10)
            .map(|n| Point::new(n.to_string(), f64::from(n)).key("k"))
            .chain([Point::new("debt", -5.0)])
            .collect();
        let parts = parts(points, || Ok("Others".to_owned())).unwrap();
        let labels: Vec<&str> = parts.iter().map(|part| part.label()).collect();
        assert_eq!(labels, ["4", "5", "6", "7", "8", "9", "10", "Others"]);
        assert_eq!((parts[7].value, &parts[7].key), (6.0, &None));
    }

    #[test]
    fn values_show_whole_or_with_two_decimals() {
        assert_eq!(shown(12.0), "12");
        assert_eq!(shown(12.5), "12.5");
        assert_eq!(shown(1.0 / 3.0), "0.33");
    }

    #[test]
    fn the_svg_escapes_what_it_writes() {
        let mut out = HtmlWriter::new();
        let points = [Point::new("<b>&", 2.0), Point::new("\"x\"", 1.0)];
        draw(
            &mut out,
            ChartKind::Bars,
            Axis::default(),
            &points,
            &[None, None],
            "a <title>",
        );
        let svg = out.into_string();
        assert!(!svg.contains("<b>"), "{svg}");
        assert!(svg.contains("&lt;b&gt;&amp;"), "{svg}");
        assert!(svg.contains("aria-label=\"a &lt;title&gt;\""), "{svg}");
        assert_eq!(svg.matches("<rect").count(), 2);
    }
}

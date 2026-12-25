//! A chart the server draws as SVG (#881): bars for categories, or a line for periods, each point a link that sends
//! its key to the server, with JavaScript or without. No script draws it; the style sheet `chart.css` colors it.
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

/// The size of the drawing, in the units of its `viewBox`, and the room around the plot for the axis' labels.
const WIDTH: f64 = 640.0;
const HEIGHT: f64 = 320.0;
const LEFT: f64 = 64.0;
const RIGHT: f64 = 16.0;
const TOP: f64 = 16.0;
const BOTTOM: f64 = 80.0;

/// How a chart draws its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChartKind {
    /// A bar for each, as for categories.
    #[default]
    Bars,
    /// A line through them, as for periods.
    Line,
}

/// A point of a chart: its label, its value, and the key its link sends, if it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// What it shows as, under its bar.
    pub label: String,
    /// Its value, finite.
    pub value: f64,
    /// The key its link sends to the chart's handler; `None` for a point without a link.
    pub key: Option<String>,
}

impl Point {
    /// A point labelled `label` of `value`, without a link.
    pub fn new(label: impl Into<String>, value: f64) -> Self {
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

type Points<S> = dyn Fn(&S) -> Vec<Point> + Send + Sync;
type KindOf<S> = dyn Fn(&S) -> ChartKind + Send + Sync;
type TitleOf<S> = dyn Fn(&S) -> String + Send + Sync;
type Clicked<S> = dyn Fn(&mut S, &str, &mut EventContext<'_>) -> Result<()> + Send + Sync;

/// A chart of the points of the state, drawn by the server as SVG: see the [module](self).
pub struct Chart<S> {
    points: Box<Points<S>>,
    kind: Box<KindOf<S>>,
    title: Box<TitleOf<S>>,
    on_click: Option<Box<Clicked<S>>>,
}

impl<S> Chart<S> {
    /// A chart of bars of the points `points` gives, without a title, whose points are no links.
    pub fn new(points: impl Fn(&S) -> Vec<Point> + Send + Sync + 'static) -> Self {
        Self {
            points: Box::new(points),
            kind: Box::new(|_| ChartKind::Bars),
            title: Box::new(|_| String::new()),
            on_click: None,
        }
    }

    /// The same chart, drawn as `kind` gives.
    pub fn kind(mut self, kind: impl Fn(&S) -> ChartKind + Send + Sync + 'static) -> Self {
        self.kind = Box::new(kind);
        self
    }

    /// The same chart, with the title `title` gives, which assistive technologies tell.
    pub fn title(mut self, title: impl Fn(&S) -> String + Send + Sync + 'static) -> Self {
        self.title = Box::new(title);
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
        points.truncate(MAX_POINTS);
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
            let title = (self.title)(state);
            draw(cx.out(), (self.kind)(state), &points, &links, &title);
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
        let shown = (self.points)(state)
            .into_iter()
            .take(MAX_POINTS)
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

/// The bounds and the step of the axis of values from `low` to `high`: round numbers, 0 within them.
fn axis(low: f64, high: f64) -> (f64, f64, f64) {
    let (low, high) = (low.min(0.0), high.max(0.0));
    let span = if high > low { high - low } else { 1.0 };
    let raw = span / 4.0;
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

/// Writes the SVG of `points`, the link and the event URL of each in `links`.
fn draw(out: &mut HtmlWriter, kind: ChartKind, points: &[Point], links: &[Option<(String, String)>], title: &str) {
    let low = points.iter().map(|point| point.value).fold(f64::INFINITY, f64::min);
    let high = points.iter().map(|point| point.value).fold(f64::NEG_INFINITY, f64::max);
    let (bottom, top, step) = axis(low, high);
    let plot_width = WIDTH - LEFT - RIGHT;
    let plot_height = HEIGHT - TOP - BOTTOM;
    let y = |value: f64| TOP + plot_height * (top - value) / (top - bottom);
    #[allow(clippy::cast_precision_loss)]
    let band = plot_width / points.len() as f64;
    #[allow(clippy::cast_precision_loss)]
    let x = |n: usize| LEFT + band * (n as f64 + 0.5);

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
    for (n, point) in points.iter().enumerate() {
        let told = format!("{}: {}", point.label, shown(point.value));
        let link = links.get(n).and_then(Option::as_ref);
        if let Some((href, url)) = link {
            out.markup("<a class=\"antilia-chart-link\"");
            out.attribute("href", href);
            // A link of the page with its key holds its event's URL; the client takes it from there.
            if href == url {
                out.attribute("data-bails-on-click", url);
            } else {
                out.markup(" data-bails-on-click");
            }
            out.attribute("aria-label", &told);
            out.markup(">");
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
            ChartKind::Line => {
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
        if link.is_some() {
            out.markup("</a>");
        }
        if n % every == 0 {
            let (label_x, label_y) = (x(n), HEIGHT - BOTTOM + 14.0);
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
            out.text(&cut(&point.label));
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
        assert_eq!(axis(3.0, 17.0), (0.0, 20.0, 5.0));
        assert_eq!(axis(-3.0, 9.0), (-5.0, 10.0, 5.0));
        assert_eq!(axis(5.0, 5.0), (0.0, 6.0, 2.0));
        assert_eq!(axis(0.0, 0.0), (0.0, 0.5, 0.5));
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
        draw(&mut out, ChartKind::Bars, &points, &[None, None], "a <title>");
        let svg = out.into_string();
        assert!(!svg.contains("<b>"), "{svg}");
        assert!(svg.contains("&lt;b&gt;&amp;"), "{svg}");
        assert!(svg.contains("aria-label=\"a &lt;title&gt;\""), "{svg}");
        assert_eq!(svg.matches("<rect").count(), 2);
    }
}

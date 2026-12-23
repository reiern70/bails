//! The bounds and the step of a field's validators in its element (#1159): `min`, `max` and `step`.

use crate::{Markup, RenderContext};

/// What a [`Validator`](super::Validator) lets a value be, for a [`TextField`](crate::TextField) to write into its
/// element (#1159).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds<T> {
    /// The smallest value it takes.
    pub min: Option<T>,
    /// The largest value it takes.
    pub max: Option<T>,
    /// The `step` of its values, as HTML writes it, counted from `min`, or where HTML counts from without one.
    pub step: Option<String>,
}

impl<T> Default for Bounds<T> {
    fn default() -> Self {
        Self {
            min: None,
            max: None,
            step: None,
        }
    }
}

/// What a [`Validator`](super::Validator) lets a text be, for its field to write into its element (#1396).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextBounds {
    /// The fewest characters it takes, as `minlength`.
    pub min_length: Option<usize>,
    /// The most characters it takes, as `maxlength`.
    pub max_length: Option<usize>,
    /// What the whole text matches, as `pattern`: a regular expression of JavaScript's.
    pub pattern: Option<String>,
}

impl TextBounds {
    /// What both these bounds and `other` let a text be: the strictest lengths, and the first pattern, as an element has
    /// one.
    pub fn and(self, other: Self) -> Self {
        Self {
            min_length: self.min_length.max(other.min_length),
            max_length: match (self.max_length, other.max_length) {
                (Some(own), Some(other)) => Some(own.min(other)),
                (own, other) => own.or(other),
            },
            pattern: self.pattern.or(other.pattern),
        }
    }
}

/// The types of `<input>` with a `min`, a `max` and a `step` whose text Bails writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Date,
    Time,
    DateTime,
}

impl Kind {
    fn of(markup: &Markup) -> Option<Self> {
        let written = markup.element()?.attribute("type")?;
        let kinds = [
            ("number", Self::Number),
            ("range", Self::Number),
            ("date", Self::Date),
            ("time", Self::Time),
            ("datetime-local", Self::DateTime),
        ];
        kinds
            .into_iter()
            .find(|(name, _)| written.eq_ignore_ascii_case(name))
            .map(|(_, kind)| kind)
    }

    /// Whether `text` is a value of the type, as HTML writes it.
    fn takes(self, text: &str) -> bool {
        let shaped = |shape: &[u8], text: &str| {
            text.len() == shape.len()
                && text.bytes().zip(shape).all(|(byte, shape)| match shape {
                    b'0' => byte.is_ascii_digit(),
                    other => byte == *other,
                })
        };
        let date = |text: &str| shaped(b"0000-00-00", text);
        let time = |text: &str| {
            let (clock, fraction) = text.split_once('.').map_or((text, None), |(clock, f)| (clock, Some(f)));
            (fraction.is_none() && shaped(b"00:00", clock))
                || (shaped(b"00:00:00", clock)
                    && fraction.is_none_or(|f| (1..=3).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit())))
        };
        match self {
            Self::Number => number(text).is_some(),
            Self::Date => date(text),
            Self::Time => time(text),
            Self::DateTime => text
                .split_once('T')
                .is_some_and(|(day, clock)| date(day) && time(clock)),
        }
    }

    /// Whether `a` is less than `b`, both [taken](Self::takes).
    fn less(self, a: &str, b: &str) -> bool {
        match self {
            Self::Number => number(a) < number(b),
            _ => a < b,
        }
    }
}

/// The number HTML reads in `text`.
fn number(text: &str) -> Option<f64> {
    let plain = text
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'-' | b'.' | b'e' | b'E' | b'+'));
    let number: f64 = text.parse().ok()?;
    (plain && !text.starts_with('+') && number.is_finite()).then_some(number)
}

/// Whether `value` is a whole number of `step`s.
fn multiple(value: &str, step: &str) -> bool {
    number(value)
        .zip(number(step))
        .is_some_and(|(value, step)| step > 0.0 && on_step(value / step))
}

/// Whether `steps` is a whole number, but for what a float loses.
pub(super) fn on_step(steps: f64) -> bool {
    (steps - steps.round()).abs() <= 1e-9 * steps.abs().max(1.0)
}

/// Writes the bounds of a field's validators into the next element, `markup`'s, whose value is `value`: `min` and `max`
/// in place of the template's unless those are stricter, and `step`. `whole` says whether the values are whole numbers.
///
/// Where the browser counts its steps from is the `min`, else the `value`: a step is written only where that gives the
/// server's values, and a `min` brings `step="any"` to a field of fractions, whose value the browser would refuse.
pub(super) fn write(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    value: &str,
    whole: bool,
    bounds: impl Iterator<Item = Bounds<String>>,
) {
    let Some(kind) = Kind::of(markup) else { return };
    let written = |name: &str| markup.element().and_then(|element| element.attribute(name));
    let mut min: Option<String> = None;
    let mut max: Option<String> = None;
    let mut step = None;
    for bounds in bounds {
        let Bounds {
            min: low,
            max: high,
            step: own,
        } = bounds;
        let low = low.filter(|low| kind.takes(low));
        if let Some(own) = own {
            step = Some((own, low.clone()));
        }
        if let Some(low) = low
            && min.as_ref().is_none_or(|min| kind.less(min, &low))
        {
            min = Some(low);
        }
        if let Some(high) = high.filter(|high| kind.takes(high))
            && max.as_ref().is_none_or(|max| kind.less(&high, max))
        {
            max = Some(high);
        }
    }
    let own_min = written("min").map(str::trim).filter(|own| kind.takes(own));
    let min = min.filter(|min| own_min.is_none_or(|own| kind.less(own, min)));
    if let Some(min) = &min {
        cx.set_attribute("min", min);
    }
    let own_max = written("max").map(str::trim).filter(|own| kind.takes(own));
    if let Some(max) = max.filter(|max| own_max.is_none_or(|own| kind.less(max, own))) {
        cx.set_attribute("max", &max);
    }
    let own_step = written("step").map(str::trim);
    if let Some((step, from)) = step {
        let base = min.as_deref().or(own_min);
        let same = match (base, &from) {
            (Some(base), Some(from)) => base == from,
            (Some(base), None) => kind == Kind::Number && multiple(base, &step),
            (None, _) => value.is_empty() || (kind == Kind::Number && multiple(value, &step)),
        };
        if !same {
            if own_step.is_none() {
                cx.set_attribute("step", "any");
            }
        } else if own_step.is_none_or(|own| !multiple(own, &step)) {
            cx.set_attribute("step", &step);
        }
    } else if let Some(min) = &min
        && own_step.is_none()
    {
        // Only a time with its seconds is no whole number of minutes.
        let fine = |text: &str| text.rsplit('T').next().is_some_and(|clock| clock.len() > "00:00".len());
        let fractions = match kind {
            Kind::Number => !whole,
            Kind::Date => false,
            Kind::Time | Kind::DateTime => fine(min) || fine(value),
        };
        if fractions {
            cx.set_attribute("step", "any");
        }
    }
}

/// Writes the lengths and the pattern of a text's validators into the next element, `markup`'s, which takes at most
/// `most` characters: the strictest lengths, the template's among them, and the template's `pattern`, else the first.
pub(super) fn write_text(
    markup: &Markup,
    cx: &mut RenderContext<'_>,
    most: usize,
    bounds: impl Iterator<Item = TextBounds>,
) {
    let written = |name: &str| markup.element().and_then(|element| element.attribute(name));
    let length = |name: &str| written(name).and_then(|own| own.trim().parse::<usize>().ok());
    let TextBounds {
        min_length: min,
        max_length,
        pattern,
    } = bounds.fold(TextBounds::default(), TextBounds::and);
    let max = max_length.map_or(most, |own| own.min(most));
    if length("maxlength").is_none_or(|own| own > max) {
        cx.set_attribute("maxlength", &max.to_string());
    }
    if let Some(min) = min.filter(|min| length("minlength").is_none_or(|own| own < *min)) {
        cx.set_attribute("minlength", &min.to_string());
    }
    // A text area has no pattern.
    let takes = markup
        .element()
        .is_some_and(|element| element.name().eq_ignore_ascii_case("input"));
    if let Some(pattern) = pattern.filter(|_| takes && written("pattern").is_none()) {
        cx.set_attribute("pattern", &pattern);
    }
}

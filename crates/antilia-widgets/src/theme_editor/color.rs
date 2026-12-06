//! The values a [theme editor](super) takes (#231): colors and shadows, each read from a strict grammar and written
//! back from the numbers it was read into, so nothing the user typed ever reaches a style sheet.
//!
//! # Colors
//!
//! A color is at most [`MAX_COLOR_LEN`] ASCII characters, in any case, with white space around it:
//!
//! - `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`: hexadecimal digits only;
//! - `rgb(…)` or `rgba(…)`: three channels, all numbers from 0 to 255 or all percentages from 0% to 100%, and an
//!   optional opacity, a number from 0 to 1 or a percentage; either all apart by commas, `rgb(31, 42, 92)`, or by
//!   spaces with the opacity after a `/`, `rgb(31 42 92 / 0.5)`, never both;
//! - `hsl(…)` or `hsla(…)`: a hue from 0 to 360, a number or degrees (`deg`), and the saturation and the lightness as
//!   percentages, with an optional opacity, apart by commas or by spaces as `rgb(…)`;
//! - `transparent`.
//!
//! A number is digits with an optional fraction, `12`, `0.5` or `.5`, at most [`MAX_NUMBER_LEN`] characters with its
//! unit: no sign, no exponent. A value out of its range is refused, never clamped. Nothing else is a color: no other
//! names, no `var()`, `calc()`, `url()`, comments or escapes.
//!
//! A color is written back as `#rrggbb` when it is opaque, else as `rgba(r, g, b, a)`.
//!
//! # Shadows
//!
//! A shadow, as a `box-shadow`, is `none` or one to [`MAX_SHADOW_LAYERS`] layers apart by commas, each two to four
//! lengths, the horizontal and vertical offsets, the blur, never negative, and the spread, then a color as above, with
//! an optional `inset` first or last. A length is `0`, or a number with an optional `-` and the unit `px`, `rem` or
//! `em`, at most [`MAX_LENGTH`] of it. At most [`MAX_SHADOW_LEN`] characters in all.

use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

/// The longest color the editor reads, in characters.
pub const MAX_COLOR_LEN: usize = 64;

/// The longest shadow the editor reads, in characters.
pub const MAX_SHADOW_LEN: usize = 240;

/// The most layers of a shadow.
pub const MAX_SHADOW_LAYERS: usize = 3;

/// The longest number, with its unit, in characters.
pub const MAX_NUMBER_LEN: usize = 10;

/// The largest length of a shadow, in its unit, either way.
pub const MAX_LENGTH: u32 = 100;

/// Why a value was refused; each has its text, `antilia-theme-editor-<key>` ([`ValueError::key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueError {
    /// Nothing was typed.
    Empty,
    /// Longer than the grammar takes.
    TooLong,
    /// Not a color the editor reads.
    NotAColor,
    /// A color whose number is out of its range, such as `rgb(256, 0, 0)`.
    OutOfRange,
    /// Not a shadow the editor reads.
    NotAShadow,
}

impl ValueError {
    /// The key of the error's text, after `antilia-theme-editor-`: `empty`, `too-long`, `not-a-color`,
    /// `out-of-range` or `not-a-shadow`.
    pub fn key(self) -> &'static str {
        match self {
            ValueError::Empty => "empty",
            ValueError::TooLong => "too-long",
            ValueError::NotAColor => "not-a-color",
            ValueError::OutOfRange => "out-of-range",
            ValueError::NotAShadow => "not-a-shadow",
        }
    }
}

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ValueError::Empty => "no value",
            ValueError::TooLong => "too long",
            ValueError::NotAColor => "not a color",
            ValueError::OutOfRange => "a number out of its range",
            ValueError::NotAShadow => "not a shadow",
        })
    }
}

impl std::error::Error for ValueError {}

/// A color: its red, green and blue, from 0 to 255, and its opacity in thousandths, from 0, transparent, to 1000,
/// opaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(u8, u8, u8, u16)", into = "(u8, u8, u8, u16)")]
pub struct Rgba {
    red: u8,
    green: u8,
    blue: u8,
    alpha: u16,
}

impl TryFrom<(u8, u8, u8, u16)> for Rgba {
    type Error = ValueError;

    fn try_from((red, green, blue, alpha): (u8, u8, u8, u16)) -> Result<Self, ValueError> {
        if alpha > 1000 {
            return Err(ValueError::OutOfRange);
        }
        Ok(Rgba {
            red,
            green,
            blue,
            alpha,
        })
    }
}

impl From<Rgba> for (u8, u8, u8, u16) {
    fn from(color: Rgba) -> Self {
        (color.red, color.green, color.blue, color.alpha)
    }
}

impl Rgba {
    /// Black.
    pub const BLACK: Rgba = Rgba::rgb(0, 0, 0);
    /// White.
    pub const WHITE: Rgba = Rgba::rgb(255, 255, 255);

    /// The opaque color of `red`, `green` and `blue`.
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Rgba {
        Rgba {
            red,
            green,
            blue,
            alpha: 1000,
        }
    }

    /// The color of `red`, `green` and `blue` with the opacity `alpha`, in thousandths; `None` above 1000.
    pub const fn translucent(red: u8, green: u8, blue: u8, alpha: u16) -> Option<Rgba> {
        if alpha > 1000 {
            None
        } else {
            Some(Rgba {
                red,
                green,
                blue,
                alpha,
            })
        }
    }

    /// The color `text` writes, from the [grammar](self).
    pub fn parse(text: &str) -> Result<Rgba, ValueError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ValueError::Empty);
        }
        if text.len() > MAX_COLOR_LEN {
            return Err(ValueError::TooLong);
        }
        if !text.is_ascii() {
            return Err(ValueError::NotAColor);
        }
        parse_color(&text.to_ascii_lowercase())
    }

    /// Its red, green and blue.
    pub fn channels(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }

    /// Its opacity, in thousandths.
    pub fn alpha(self) -> u16 {
        self.alpha
    }

    /// Whether it is opaque.
    pub fn is_opaque(self) -> bool {
        self.alpha == 1000
    }

    /// The same color with the opacity `alpha`, in thousandths, at most 1000.
    pub fn with_alpha(self, alpha: u16) -> Rgba {
        Rgba {
            alpha: alpha.min(1000),
            ..self
        }
    }

    /// Its red, green and blue as `#rrggbb`, without its opacity: the value of an `<input type="color">`.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }

    /// The color as CSS: `#rrggbb` when it is opaque, else `rgba(r, g, b, a)`.
    pub fn css(self) -> String {
        if self.is_opaque() {
            self.hex()
        } else {
            format!(
                "rgba({}, {}, {}, {})",
                self.red,
                self.green,
                self.blue,
                decimal(u32::from(self.alpha), 1000)
            )
        }
    }

    /// Its red, green and blue as a theme's `-rgb` variables give them: `r, g, b`.
    pub fn triplet(self) -> String {
        format!("{}, {}, {}", self.red, self.green, self.blue)
    }

    /// The color seen over `background`, which is opaque or seen over white.
    pub fn over(self, background: Rgba) -> Rgba {
        let background = if background.is_opaque() {
            background
        } else {
            background.over(Rgba::WHITE)
        };
        let alpha = u32::from(self.alpha);
        let mix = |front: u8, back: u8| {
            let value = (u32::from(front) * alpha + u32::from(back) * (1000 - alpha) + 500) / 1000;
            value as u8
        };
        Rgba::rgb(
            mix(self.red, background.red),
            mix(self.green, background.green),
            mix(self.blue, background.blue),
        )
    }

    /// Its relative luminance, as WCAG 2 defines it, from 0, black, to 1, white; of the color seen over white when it
    /// is not opaque.
    pub fn luminance(self) -> f64 {
        let color = if self.is_opaque() { self } else { self.over(Rgba::WHITE) };
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.red) + 0.7152 * linear(color.green) + 0.0722 * linear(color.blue)
    }

    /// The contrast ratio of the color over `background`, as WCAG 2 defines it, from 1 to 21: the color is seen over
    /// the background first, when it is not opaque.
    pub fn contrast(self, background: Rgba) -> f64 {
        let background = if background.is_opaque() {
            background
        } else {
            background.over(Rgba::WHITE)
        };
        let (front, back) = (self.over(background).luminance(), background.luminance());
        let (light, dark) = if front > back { (front, back) } else { (back, front) };
        (light + 0.05) / (dark + 0.05)
    }
}

impl fmt::Display for Rgba {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.css())
    }
}

/// `value` in units of `1 / scale` as a decimal number without trailing zeros: `25` of `1000` is `0.025`.
fn decimal(value: u32, scale: u32) -> String {
    let whole = value / scale;
    let mut fraction = value % scale;
    if fraction == 0 {
        return whole.to_string();
    }
    let mut digits = scale.ilog10() as usize;
    while fraction.is_multiple_of(10) {
        fraction /= 10;
        digits -= 1;
    }
    format!("{whole}.{fraction:0digits$}")
}

/// A number of the grammar: digits with an optional fraction and its unit, if any.
struct Number<'a> {
    value: f64,
    unit: &'a str,
}

/// Reads `token` as a number of the grammar, with one of `units`, or none when `units` holds `""`.
fn number<'a>(token: &'a str, units: &[&str]) -> Option<Number<'a>> {
    if token.is_empty() || token.len() > MAX_NUMBER_LEN {
        return None;
    }
    let end = token
        .bytes()
        .position(|byte| !(byte.is_ascii_digit() || byte == b'.'))
        .unwrap_or(token.len());
    let (digits, unit) = token.split_at(end);
    if !units.contains(&unit) {
        return None;
    }
    let (whole, fraction) = match digits.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (digits, None),
    };
    let fraction_ok = fraction.is_none_or(|fraction| fraction.bytes().all(|byte| byte.is_ascii_digit()));
    if !whole.bytes().all(|byte| byte.is_ascii_digit()) || !fraction_ok {
        return None;
    }
    if whole.is_empty() && fraction.is_none_or(str::is_empty) {
        return None;
    }
    if fraction == Some("") {
        return None;
    }
    let value: f64 = digits.parse().ok()?;
    value.is_finite().then_some(Number { value, unit })
}

/// A whole number from 0 to 255 for `value` from 0 to `top`.
fn scaled(value: f64, top: f64) -> u8 {
    (value / top * 255.0).round().clamp(0.0, 255.0) as u8
}

fn parse_color(text: &str) -> Result<Rgba, ValueError> {
    if text == "transparent" {
        return Ok(Rgba {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0,
        });
    }
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    let (name, inner) = text
        .split_once('(')
        .and_then(|(name, rest)| Some((name, rest.strip_suffix(')')?)))
        .ok_or(ValueError::NotAColor)?;
    if inner.contains(['(', ')']) {
        return Err(ValueError::NotAColor);
    }
    let (channels, alpha) = arguments(inner)?;
    let alpha = match alpha {
        None => 1000,
        Some(token) => {
            let number = number(token, &["", "%"]).ok_or(ValueError::NotAColor)?;
            let top = if number.unit == "%" { 100.0 } else { 1.0 };
            if number.value > top {
                return Err(ValueError::OutOfRange);
            }
            (number.value / top * 1000.0).round() as u16
        }
    };
    let color = match name {
        "rgb" | "rgba" => rgb(&channels)?,
        "hsl" | "hsla" => hsl(&channels)?,
        _ => return Err(ValueError::NotAColor),
    };
    Ok(color.with_alpha(alpha))
}

fn parse_hex(hex: &str) -> Result<Rgba, ValueError> {
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ValueError::NotAColor);
    }
    let digit = |index: usize| u8::from_str_radix(&hex[index..=index], 16).unwrap_or(0);
    let pair = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).unwrap_or(0);
    let alpha = |byte: u8| ((f64::from(byte) / 255.0) * 1000.0).round() as u16;
    match hex.len() {
        3 | 4 => {
            let short = |index| digit(index) * 17;
            let color = Rgba::rgb(short(0), short(1), short(2));
            Ok(if hex.len() == 4 {
                color.with_alpha(alpha(short(3)))
            } else {
                color
            })
        }
        6 | 8 => {
            let color = Rgba::rgb(pair(0), pair(2), pair(4));
            Ok(if hex.len() == 8 {
                color.with_alpha(alpha(pair(6)))
            } else {
                color
            })
        }
        _ => Err(ValueError::NotAColor),
    }
}

/// The three channels of a function's arguments and its opacity, apart by commas or by spaces and a `/`.
fn arguments(inner: &str) -> Result<([&str; 3], Option<&str>), ValueError> {
    let parts: Vec<&str> = if inner.contains(',') {
        if inner.contains('/') {
            return Err(ValueError::NotAColor);
        }
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts
            .iter()
            .any(|part| part.is_empty() || part.contains(char::is_whitespace))
        {
            return Err(ValueError::NotAColor);
        }
        parts
    } else {
        let (channels, alpha) = match inner.split_once('/') {
            Some((channels, alpha)) => (channels, Some(alpha.trim())),
            None => (inner, None),
        };
        let mut parts: Vec<&str> = channels.split_whitespace().collect();
        if parts.len() != 3 {
            return Err(ValueError::NotAColor);
        }
        if let Some(alpha) = alpha {
            if alpha.is_empty() || alpha.contains(char::is_whitespace) || alpha.contains('/') {
                return Err(ValueError::NotAColor);
            }
            parts.push(alpha);
        }
        parts
    };
    match parts.as_slice() {
        [a, b, c] => Ok(([a, b, c], None)),
        [a, b, c, alpha] => Ok(([a, b, c], Some(alpha))),
        _ => Err(ValueError::NotAColor),
    }
}

fn rgb(channels: &[&str; 3]) -> Result<Rgba, ValueError> {
    let numbers = channels
        .iter()
        .map(|token| number(token, &["", "%"]).ok_or(ValueError::NotAColor))
        .collect::<Result<Vec<_>, _>>()?;
    let percent = numbers[0].unit == "%";
    if numbers.iter().any(|number| (number.unit == "%") != percent) {
        return Err(ValueError::NotAColor);
    }
    let top = if percent { 100.0 } else { 255.0 };
    if numbers.iter().any(|number| number.value > top) {
        return Err(ValueError::OutOfRange);
    }
    Ok(Rgba::rgb(
        scaled(numbers[0].value, top),
        scaled(numbers[1].value, top),
        scaled(numbers[2].value, top),
    ))
}

fn hsl(channels: &[&str; 3]) -> Result<Rgba, ValueError> {
    let hue = number(channels[0], &["", "deg"]).ok_or(ValueError::NotAColor)?.value;
    let percent = |token: &str| {
        number(token, &["%"])
            .map(|number| number.value)
            .ok_or(ValueError::NotAColor)
    };
    let (saturation, lightness) = (percent(channels[1])?, percent(channels[2])?);
    if hue > 360.0 || saturation > 100.0 || lightness > 100.0 {
        return Err(ValueError::OutOfRange);
    }
    let (saturation, lightness) = (saturation / 100.0, lightness / 100.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let channel = |n: f64| {
        let k = (n + hue / 30.0) % 12.0;
        let value = lightness - chroma / 2.0 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        scaled(value, 1.0)
    };
    Ok(Rgba::rgb(channel(0.0), channel(8.0), channel(4.0)))
}

/// A length of a shadow: in hundredths of its unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(i32, Unit)", into = "(i32, Unit)")]
pub struct Length {
    hundredths: i32,
    unit: Unit,
}

/// The unit of a [`Length`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Unit {
    /// Pixels, `px`.
    Px,
    /// The root element's font size, `rem`.
    Rem,
    /// The element's font size, `em`.
    Em,
}

impl Unit {
    fn named(name: &str) -> Option<Unit> {
        match name {
            "px" | "" => Some(Unit::Px),
            "rem" => Some(Unit::Rem),
            "em" => Some(Unit::Em),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Unit::Px => "px",
            Unit::Rem => "rem",
            Unit::Em => "em",
        }
    }
}

impl TryFrom<(i32, Unit)> for Length {
    type Error = ValueError;

    fn try_from((hundredths, unit): (i32, Unit)) -> Result<Self, ValueError> {
        if hundredths.unsigned_abs() > MAX_LENGTH * 100 {
            return Err(ValueError::OutOfRange);
        }
        Ok(Length { hundredths, unit })
    }
}

impl From<Length> for (i32, Unit) {
    fn from(length: Length) -> Self {
        (length.hundredths, length.unit)
    }
}

impl Length {
    fn parse(token: &str) -> Option<Length> {
        let (negative, token) = match token.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, token),
        };
        let number = number(token, &["", "px", "rem", "em"])?;
        if number.unit.is_empty() && number.value != 0.0 {
            return None;
        }
        if number.value > f64::from(MAX_LENGTH) {
            return None;
        }
        let hundredths = (number.value * 100.0).round() as i32;
        Some(Length {
            hundredths: if negative { -hundredths } else { hundredths },
            unit: Unit::named(number.unit)?,
        })
    }

    fn css(self) -> String {
        if self.hundredths == 0 {
            return "0".to_owned();
        }
        let sign = if self.hundredths < 0 { "-" } else { "" };
        format!(
            "{sign}{}{}",
            decimal(self.hundredths.unsigned_abs(), 100),
            self.unit.name()
        )
    }
}

/// A layer of a [`Shadow`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "(bool, Vec<Length>, Rgba)", into = "(bool, Vec<Length>, Rgba)")]
pub struct ShadowLayer {
    inset: bool,
    lengths: Vec<Length>,
    color: Rgba,
}

impl TryFrom<(bool, Vec<Length>, Rgba)> for ShadowLayer {
    type Error = ValueError;

    fn try_from((inset, lengths, color): (bool, Vec<Length>, Rgba)) -> Result<Self, ValueError> {
        if !(2..=4).contains(&lengths.len()) || lengths.get(2).is_some_and(|blur| blur.hundredths < 0) {
            return Err(ValueError::NotAShadow);
        }
        Ok(ShadowLayer { inset, lengths, color })
    }
}

impl From<ShadowLayer> for (bool, Vec<Length>, Rgba) {
    fn from(layer: ShadowLayer) -> Self {
        (layer.inset, layer.lengths, layer.color)
    }
}

/// A shadow, as a `box-shadow`: none, or its layers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Vec<ShadowLayer>", into = "Vec<ShadowLayer>")]
pub struct Shadow {
    layers: Vec<ShadowLayer>,
}

impl TryFrom<Vec<ShadowLayer>> for Shadow {
    type Error = ValueError;

    fn try_from(layers: Vec<ShadowLayer>) -> Result<Self, ValueError> {
        if layers.len() > MAX_SHADOW_LAYERS {
            return Err(ValueError::NotAShadow);
        }
        Ok(Shadow { layers })
    }
}

impl From<Shadow> for Vec<ShadowLayer> {
    fn from(shadow: Shadow) -> Self {
        shadow.layers
    }
}

impl Shadow {
    /// No shadow.
    pub const NONE: Shadow = Shadow { layers: Vec::new() };

    /// The shadow `text` writes, from the [grammar](self).
    pub fn parse(text: &str) -> Result<Shadow, ValueError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ValueError::Empty);
        }
        if text.len() > MAX_SHADOW_LEN {
            return Err(ValueError::TooLong);
        }
        if !text.is_ascii() {
            return Err(ValueError::NotAShadow);
        }
        let text = text.to_ascii_lowercase();
        if text == "none" {
            return Ok(Shadow::NONE);
        }
        let layers = split_outside(&text, ',')
            .ok_or(ValueError::NotAShadow)?
            .into_iter()
            .map(layer)
            .collect::<Result<Vec<_>, _>>()?;
        if layers.len() > MAX_SHADOW_LAYERS {
            return Err(ValueError::NotAShadow);
        }
        Ok(Shadow { layers })
    }

    /// Whether it is no shadow.
    pub fn is_none(&self) -> bool {
        self.layers.is_empty()
    }

    /// The shadow as CSS: `none`, or its layers, `0 1px 2px rgba(16, 24, 40, 0.05)`.
    pub fn css(&self) -> String {
        if self.layers.is_empty() {
            return "none".to_owned();
        }
        let mut css = String::new();
        for (index, layer) in self.layers.iter().enumerate() {
            if index > 0 {
                css.push_str(", ");
            }
            if layer.inset {
                css.push_str("inset ");
            }
            for length in &layer.lengths {
                let _ = write!(css, "{} ", length.css());
            }
            css.push_str(&layer.color.css());
        }
        css
    }
}

impl fmt::Display for Shadow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.css())
    }
}

/// `text` split at each `separator` outside parentheses, each part trimmed; `None` when a parenthesis is not closed in
/// order, or a part is empty.
fn split_outside(text: &str, separator: char) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            _ if character == separator && depth == 0 => {
                parts.push(text[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    parts.push(text[start..].trim());
    (!parts.iter().any(|part| part.is_empty())).then_some(parts)
}

/// The words of `text` apart by white space outside parentheses.
fn words(text: &str) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if character.is_whitespace() && depth == 0 {
            if let Some(begin) = start.take() {
                words.push(&text[begin..index]);
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if depth != 0 {
        return None;
    }
    if let Some(begin) = start {
        words.push(&text[begin..]);
    }
    Some(words)
}

fn layer(text: &str) -> Result<ShadowLayer, ValueError> {
    let mut words = words(text).ok_or(ValueError::NotAShadow)?;
    let inset = if words.first() == Some(&"inset") {
        words.remove(0);
        true
    } else if words.last() == Some(&"inset") {
        words.pop();
        true
    } else {
        false
    };
    let color = words.pop().ok_or(ValueError::NotAShadow)?;
    let color = parse_color(color).map_err(|error| match error {
        ValueError::OutOfRange => ValueError::OutOfRange,
        _ => ValueError::NotAShadow,
    })?;
    let lengths = words
        .iter()
        .map(|word| Length::parse(word).ok_or(ValueError::NotAShadow))
        .collect::<Result<Vec<_>, _>>()?;
    ShadowLayer::try_from((inset, lengths, color))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(text: &str) -> String {
        Rgba::parse(text)
            .map(Rgba::css)
            .unwrap_or_else(|error| format!("error: {}", error.key()))
    }

    #[test]
    fn the_grammars_colors_are_written_back_from_their_numbers() {
        let read = [
            ("#c2410c", "#c2410c"),
            ("  #C2410C ", "#c2410c"),
            ("#abc", "#aabbcc"),
            ("#abc8", "rgba(170, 187, 204, 0.533)"),
            ("#11223380", "rgba(17, 34, 51, 0.502)"),
            ("#112233ff", "#112233"),
            ("rgb(31, 42, 92)", "#1f2a5c"),
            ("RGB(31,42,92)", "#1f2a5c"),
            ("rgba(255, 255, 255, .6)", "rgba(255, 255, 255, 0.6)"),
            ("rgba(194, 65, 12, 0.25)", "rgba(194, 65, 12, 0.25)"),
            ("rgb(31 42 92)", "#1f2a5c"),
            ("rgb(31 42 92 / 50%)", "rgba(31, 42, 92, 0.5)"),
            ("rgb(100%, 0%, 50%)", "#ff0080"),
            ("rgba(0, 0, 0, 1)", "#000000"),
            ("rgb(12.6, 0, 0)", "#0d0000"),
            ("hsl(0, 100%, 50%)", "#ff0000"),
            ("hsl(120deg 100% 25%)", "#008000"),
            ("hsla(240, 100%, 50%, 0.5)", "rgba(0, 0, 255, 0.5)"),
            ("hsl(360 0% 100%)", "#ffffff"),
            ("transparent", "rgba(0, 0, 0, 0)"),
        ];
        for (text, css) in read {
            assert_eq!(color(text), css, "{text}");
            assert_eq!(color(css), css, "{css} reads back as itself");
        }
    }

    #[test]
    fn anything_else_is_refused_never_written() {
        let refused = [
            ("", "empty"),
            ("   ", "empty"),
            ("red", "not-a-color"),
            ("#c2410c;}body{background:red", "not-a-color"),
            ("red;}body{color:red}", "not-a-color"),
            ("url(https://example.com/x)", "not-a-color"),
            ("var(--x)", "not-a-color"),
            ("calc(1px)", "not-a-color"),
            ("rgb(var(--x), 0, 0)", "not-a-color"),
            ("expression(alert(1))", "not-a-color"),
            ("\\72 ed", "not-a-color"),
            ("#c2410c/**/", "not-a-color"),
            ("/* */#fff", "not-a-color"),
            ("#ggg", "not-a-color"),
            ("#c2410", "not-a-color"),
            ("#", "not-a-color"),
            ("# fff", "not-a-color"),
            ("#fff\u{0}", "not-a-color"),
            ("#ffé", "not-a-color"),
            ("rgb(1e309, 0, 0)", "not-a-color"),
            ("rgb(1e2, 0, 0)", "not-a-color"),
            ("rgb(00000000000255, 0, 0)", "not-a-color"),
            ("rgb(-1, 0, 0)", "not-a-color"),
            ("rgb(+1, 0, 0)", "not-a-color"),
            ("rgb(256, 0, 0)", "out-of-range"),
            ("rgb(0, 0, 0, 1.5)", "out-of-range"),
            ("rgb(101%, 0%, 0%)", "out-of-range"),
            ("rgb(10%, 0, 0)", "not-a-color"),
            ("rgb(1, 2 3)", "not-a-color"),
            ("rgb(1 2, 3)", "not-a-color"),
            ("rgb(1, 2, 3 / 0.5)", "not-a-color"),
            ("rgb(1 2 3 4)", "not-a-color"),
            ("rgb(1 2 / 3)", "not-a-color"),
            ("rgb(1, 2)", "not-a-color"),
            ("rgb(1, 2, 3, 4, 5)", "not-a-color"),
            ("rgb(1, , 3)", "not-a-color"),
            ("rgb(1. , 2, 3)", "not-a-color"),
            ("rgb(.,2,3)", "not-a-color"),
            ("rgb(1,2,3", "not-a-color"),
            ("rgb((1),2,3)", "not-a-color"),
            ("rgb(1,2,3))", "not-a-color"),
            ("rgb(NaN, 0, 0)", "not-a-color"),
            ("rgb(inf, 0, 0)", "not-a-color"),
            ("color(srgb 1 0 0)", "not-a-color"),
            ("hsl(400, 10%, 10%)", "out-of-range"),
            ("hsl(10, 10, 10)", "not-a-color"),
            ("hsl(10rad, 10%, 10%)", "not-a-color"),
            ("#c2410c #c2410c", "not-a-color"),
        ];
        for (text, key) in refused {
            assert_eq!(color(text), format!("error: {key}"), "{text:?}");
        }
        assert_eq!(color(&format!("#{}", "f".repeat(70))), "error: too-long");
    }

    #[test]
    fn shadows_are_read_from_their_grammar_and_written_back() {
        let read = [
            (
                "0 1px 2px rgba(16, 24, 40, .05), 0 1px 3px rgba(16, 24, 40, .06)",
                "0 1px 2px rgba(16, 24, 40, 0.05), 0 1px 3px rgba(16, 24, 40, 0.06)",
            ),
            ("none", "none"),
            ("NONE", "none"),
            ("inset 0 0 0 1px #000", "inset 0 0 0 1px #000000"),
            (
                "2px -2px 0.5rem 1.25em rgb(0 0 0 / 30%) inset",
                "inset 2px -2px 0.5rem 1.25em rgba(0, 0, 0, 0.3)",
            ),
        ];
        for (text, css) in read {
            assert_eq!(
                Shadow::parse(text).map(|shadow| shadow.css()),
                Ok(css.to_owned()),
                "{text}"
            );
            assert_eq!(Shadow::parse(css).map(|shadow| shadow.css()), Ok(css.to_owned()));
        }
        let refused = [
            ("", ValueError::Empty),
            ("1px #000", ValueError::NotAShadow),
            ("1px 2px 3px 4px 5px #000", ValueError::NotAShadow),
            ("1px 2px", ValueError::NotAShadow),
            ("1 2px #000", ValueError::NotAShadow),
            ("1px 2px -3px #000", ValueError::NotAShadow),
            ("1px 2px 101px #000", ValueError::NotAShadow),
            ("1px 2px 3vw #000", ValueError::NotAShadow),
            ("1px 2px red", ValueError::NotAShadow),
            ("1px 2px #000, ", ValueError::NotAShadow),
            ("1px 2px #000; color: red", ValueError::NotAShadow),
            ("1px 2px #000 inset inset", ValueError::NotAShadow),
            ("1px 2px var(--x)", ValueError::NotAShadow),
            ("1px 2px rgb(300, 0, 0)", ValueError::OutOfRange),
            (
                "1px 1px #000, 1px 1px #000, 1px 1px #000, 1px 1px #000",
                ValueError::NotAShadow,
            ),
            ("1px 2px rgb(0 0 0", ValueError::NotAShadow),
        ];
        for (text, error) in refused {
            assert_eq!(Shadow::parse(text), Err(error), "{text:?}");
        }
    }

    #[test]
    fn contrast_follows_wcag() {
        let ratio = |a: Rgba, b: Rgba| (a.contrast(b) * 100.0).round() / 100.0;
        assert_eq!(ratio(Rgba::BLACK, Rgba::WHITE), 21.0);
        assert_eq!(ratio(Rgba::WHITE, Rgba::WHITE), 1.0);
        assert_eq!(ratio(Rgba::rgb(0x77, 0x77, 0x77), Rgba::WHITE), 4.48);
        assert_eq!(ratio(Rgba::WHITE, Rgba::rgb(0x77, 0x77, 0x77)), 4.48);
        let half_black = Rgba::translucent(0, 0, 0, 500).unwrap();
        assert_eq!(half_black.over(Rgba::WHITE), Rgba::rgb(128, 128, 128));
        assert_eq!(
            ratio(half_black, Rgba::WHITE),
            ratio(Rgba::rgb(128, 128, 128), Rgba::WHITE)
        );
    }

    #[test]
    fn kept_values_out_of_their_ranges_are_refused() {
        assert!(Rgba::try_from((0, 0, 0, 1001)).is_err());
        assert!(Length::try_from((10_001, Unit::Px)).is_err());
        assert!(ShadowLayer::try_from((false, vec![], Rgba::BLACK)).is_err());
        let kept = postcard::to_allocvec(&Shadow::parse("0 1px 2px #000").unwrap()).unwrap();
        assert_eq!(
            postcard::from_bytes::<Shadow>(&kept).unwrap().css(),
            "0 1px 2px #000000"
        );
    }
}

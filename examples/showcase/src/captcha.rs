//! The letters a visitor types to show being a person (#1179), as Advanced Widgets' demo asks them: a token that names
//! them without telling them, which answers once, and the image that shows them.
//!
//! The letters never travel: they are derived from the token with a key made anew at every start, which a token's MAC
//! binds to when it expires.

use std::collections::{HashSet, VecDeque};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bails::{Answer, Error, ErrorKind, Resource, ResourceContext, Result};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// The letters: none that look like another, as 0 and O, 1 and I, or 5 and S.
pub const LETTERS: &str = "ACDEFHJKLMNPRTUWXY346789";

/// How many letters a captcha has.
pub const LENGTH: usize = 5;

/// How long a token may be answered.
pub const VALID: Duration = Duration::from_secs(10 * 60);

/// The width the image is shown in, in CSS pixels.
pub const WIDTH: usize = 240;

/// The height the image is shown in, in CSS pixels.
pub const HEIGHT: usize = 80;

/// How much larger than shown the image is drawn.
const SCALE: usize = 2;

/// The letters, in the color of the text of the light themes.
const DARK_INK: [u8; 3] = [0x1c, 0x23, 0x33];

/// The letters in a dark theme.
const LIGHT_INK: [u8; 3] = [0xe6, 0xe9, 0xf0];

/// The most tokens answered that are remembered: beyond, the oldest go, and they expire anyway.
const MAXIMUM_ANSWERED: usize = 100_000;

const NONCE: usize = 8;
const EXPIRES: usize = 8;
const TAG: usize = 16;

/// How long a token is: its nonce, when it expires and its MAC, in hexadecimal.
const TOKEN: usize = 2 * (NONCE + EXPIRES + TAG);

static KEY: LazyLock<[u8; 32]> = LazyLock::new(random);

static ANSWERED: LazyLock<Mutex<Answered>> = LazyLock::new(Mutex::default);

/// The nonces of the tokens answered, oldest first, with when each expires.
#[derive(Default)]
struct Answered {
    order: VecDeque<(String, u64)>,
    nonces: HashSet<String>,
}

impl Answered {
    /// Remembers that the token of `nonce` answered: `false` when it had already.
    fn first(&mut self, nonce: &str, expires: u64, now: u64) -> bool {
        while let Some((oldest, expired)) = self.order.front()
            && (*expired <= now || self.order.len() >= MAXIMUM_ANSWERED)
        {
            self.nonces.remove(oldest);
            self.order.pop_front();
        }
        if !self.nonces.insert(nonce.to_owned()) {
            return false;
        }
        self.order.push_back((nonce.to_owned(), expires));
        true
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    bytes
}

/// The time on the server's clock, in seconds since the epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn keyed(domain: &[u8], body: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(&*KEY).expect("HMAC takes keys of any length");
    mac.update(domain);
    mac.update(body);
    mac
}

/// A token of new letters, which expires [`VALID`] after `now`.
pub fn issue_at(now: u64) -> String {
    let mut body = [0; NONCE + EXPIRES];
    body[..NONCE].copy_from_slice(&random::<NONCE>());
    body[NONCE..].copy_from_slice(&(now + VALID.as_secs()).to_be_bytes());
    let tag = keyed(b"token", &body).finalize().into_bytes();
    let mut token = String::with_capacity(TOKEN);
    for byte in body.iter().chain(&tag[..TAG]) {
        let _ = write!(token, "{byte:02x}");
    }
    token
}

/// A token of new letters, which expires [`VALID`] from now.
pub fn issue() -> String {
    issue_at(now())
}

/// The bytes of `token` while it is valid at `now`: its body, nonce and when it expires, and when it expires.
fn opened(token: &str, now: u64) -> Option<([u8; NONCE + EXPIRES], u64)> {
    if token.len() != TOKEN || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..token.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&token[at..at + 2], 16))
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    let (body, tag) = bytes.split_at(NONCE + EXPIRES);
    keyed(b"token", body).verify_truncated_left(tag).ok()?;
    let expires = u64::from_be_bytes(body[NONCE..].try_into().ok()?);
    let body: [u8; NONCE + EXPIRES] = body.try_into().ok()?;
    (now < expires).then_some((body, expires))
}

/// The letters of `token` while it is valid at `now`: `None` for one the showcase did not issue since it started, or
/// that expired.
pub fn letters_at(token: &str, now: u64) -> Option<String> {
    let (body, _) = opened(token, now)?;
    let derived = keyed(b"letters", &body).finalize().into_bytes();
    let letters = LETTERS.as_bytes();
    Some(
        derived
            .iter()
            .take(LENGTH)
            .map(|byte| char::from(letters[usize::from(*byte) % letters.len()]))
            .collect(),
    )
}

/// The letters of `token` while it is valid.
pub fn letters(token: &str) -> Option<String> {
    letters_at(token, now())
}

/// Answers `token` with what the visitor `typed` at `now`: whether it is its letters, in any case and with any spaces.
/// The token answers no more, right or wrong.
pub fn answer_at(token: &str, typed: &str, now: u64) -> bool {
    let (Some(letters), Some((_, expires))) = (letters_at(token, now), opened(token, now)) else {
        return false;
    };
    let first = ANSWERED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .first(&token[..2 * NONCE], expires, now);
    let typed: String = typed
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    first && typed == letters
}

/// Answers `token` with what the visitor `typed`, as [`answer_at`] now.
pub fn answer(token: &str, typed: &str) -> bool {
    answer_at(token, typed, now())
}

/// The image of the letters of a token, a PNG drawn anew for each request; a token that is not one, or that expired,
/// gets a `404`.
pub struct CaptchaImage;

/// The parameters of [`CaptchaImage`]: the token, and whether the page is in a dark theme, which draws the letters light.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CaptchaParams {
    /// The token of the letters.
    pub t: String,
    /// Whether the page is in a dark theme.
    #[serde(default)]
    pub dark: bool,
}

impl Resource for CaptchaImage {
    type Params = CaptchaParams;

    async fn respond(params: CaptchaParams, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let letters = letters(&params.t).ok_or_else(|| Error::new(ErrorKind::NotFound, "no such letters"))?;
        Ok(Answer::bytes("image/png", draw(&letters, params.dark)).cache_control("no-store"))
    }
}

/// A point of the image, in its pixels.
type Point = (f64, f64);

/// The strokes of `letter` in a box of 1 by 1, down from its top left corner.
fn glyph(letter: char) -> &'static [&'static [Point]] {
    const P: &[Point] = &[
        (0.0, 1.0),
        (0.0, 0.0),
        (0.7, 0.0),
        (0.95, 0.12),
        (1.0, 0.27),
        (0.95, 0.42),
        (0.7, 0.54),
        (0.0, 0.54),
    ];
    const SIX: &[Point] = &[
        (0.9, 0.08),
        (0.6, 0.0),
        (0.3, 0.05),
        (0.08, 0.3),
        (0.0, 0.6),
        (0.1, 0.88),
        (0.45, 1.0),
        (0.85, 0.9),
        (1.0, 0.68),
        (0.88, 0.47),
        (0.5, 0.4),
        (0.15, 0.5),
        (0.02, 0.66),
    ];
    const NINE: &[Point] = &[
        (0.1, 0.92),
        (0.4, 1.0),
        (0.7, 0.95),
        (0.92, 0.7),
        (1.0, 0.4),
        (0.9, 0.12),
        (0.55, 0.0),
        (0.15, 0.1),
        (0.0, 0.32),
        (0.12, 0.53),
        (0.5, 0.6),
        (0.85, 0.5),
        (0.98, 0.34),
    ];
    match letter {
        'A' => &[&[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)], &[(0.22, 0.62), (0.78, 0.62)]],
        'C' => &[&[
            (0.95, 0.18),
            (0.75, 0.02),
            (0.4, 0.0),
            (0.12, 0.15),
            (0.0, 0.5),
            (0.12, 0.85),
            (0.4, 1.0),
            (0.75, 0.98),
            (0.95, 0.82),
        ]],
        'D' => &[&[
            (0.0, 0.0),
            (0.0, 1.0),
            (0.5, 1.0),
            (0.85, 0.85),
            (1.0, 0.5),
            (0.85, 0.15),
            (0.5, 0.0),
            (0.0, 0.0),
        ]],
        'E' => &[
            &[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
            &[(0.0, 0.5), (0.75, 0.5)],
        ],
        'F' => &[&[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)], &[(0.0, 0.5), (0.75, 0.5)]],
        'H' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 0.0), (1.0, 1.0)],
            &[(0.0, 0.5), (1.0, 0.5)],
        ],
        'J' => &[&[
            (1.0, 0.0),
            (1.0, 0.75),
            (0.85, 0.95),
            (0.5, 1.0),
            (0.15, 0.95),
            (0.0, 0.75),
        ]],
        'K' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 0.0), (0.0, 0.6)],
            &[(0.3, 0.42), (1.0, 1.0)],
        ],
        'L' => &[&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]],
        'M' => &[&[(0.0, 1.0), (0.0, 0.0), (0.5, 0.6), (1.0, 0.0), (1.0, 1.0)]],
        'N' => &[&[(0.0, 1.0), (0.0, 0.0), (1.0, 1.0), (1.0, 0.0)]],
        'P' => &[P],
        'R' => &[P, &[(0.45, 0.54), (1.0, 1.0)]],
        'T' => &[&[(0.0, 0.0), (1.0, 0.0)], &[(0.5, 0.0), (0.5, 1.0)]],
        'U' => &[&[
            (0.0, 0.0),
            (0.0, 0.7),
            (0.15, 0.93),
            (0.5, 1.0),
            (0.85, 0.93),
            (1.0, 0.7),
            (1.0, 0.0),
        ]],
        'W' => &[&[(0.0, 0.0), (0.25, 1.0), (0.5, 0.35), (0.75, 1.0), (1.0, 0.0)]],
        'X' => &[&[(0.0, 0.0), (1.0, 1.0)], &[(1.0, 0.0), (0.0, 1.0)]],
        'Y' => &[&[(0.0, 0.0), (0.5, 0.5), (1.0, 0.0)], &[(0.5, 0.5), (0.5, 1.0)]],
        '3' => &[
            &[
                (0.05, 0.1),
                (0.35, 0.0),
                (0.75, 0.02),
                (0.95, 0.2),
                (0.9, 0.38),
                (0.65, 0.48),
                (0.4, 0.48),
            ],
            &[
                (0.65, 0.48),
                (0.95, 0.62),
                (1.0, 0.8),
                (0.8, 0.97),
                (0.4, 1.0),
                (0.05, 0.9),
            ],
        ],
        '4' => &[&[(0.75, 1.0), (0.75, 0.0), (0.0, 0.68), (1.0, 0.68)]],
        '6' => &[SIX],
        '7' => &[&[(0.0, 0.0), (1.0, 0.0), (0.4, 1.0)]],
        '8' => &[&[
            (0.5, 0.47),
            (0.15, 0.38),
            (0.08, 0.2),
            (0.25, 0.03),
            (0.5, 0.0),
            (0.75, 0.03),
            (0.92, 0.2),
            (0.85, 0.38),
            (0.5, 0.47),
            (0.12, 0.6),
            (0.0, 0.8),
            (0.18, 0.97),
            (0.5, 1.0),
            (0.82, 0.97),
            (1.0, 0.8),
            (0.88, 0.6),
            (0.5, 0.47),
        ]],
        '9' => &[NINE],
        _ => &[],
    }
}

/// Numbers that only have to look random, from the system's random numbers.
struct Dice(u64);

impl Dice {
    fn new() -> Self {
        Self(u64::from_le_bytes(random()))
    }

    /// A number between `low` and `high`.
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        let unit = f64::from(u32::try_from(mixed >> 32).unwrap_or(u32::MAX)) / f64::from(u32::MAX);
        low + (high - low) * unit
    }
}

/// How opaque each pixel of the image is, from 0 to 1.
struct Canvas {
    width: usize,
    height: usize,
    alpha: Vec<f64>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            alpha: vec![0.0; width * height],
        }
    }

    /// Strokes the line through `points`, `half` a pixel wide on each side, its edges smoothed.
    fn stroke(&mut self, points: &[Point], half: f64) {
        match points {
            [point] => self.segment(*point, *point, half),
            _ => points.windows(2).for_each(|pair| self.segment(pair[0], pair[1], half)),
        }
    }

    fn segment(&mut self, from: Point, to: Point, half: f64) {
        let reach = half + 1.0;
        let columns = span(from.0.min(to.0) - reach, from.0.max(to.0) + reach, self.width);
        let rows = span(from.1.min(to.1) - reach, from.1.max(to.1) + reach, self.height);
        for row in rows {
            for column in columns.clone() {
                let center = (pixel(column) + 0.5, pixel(row) + 0.5);
                let covered = (half + 0.5 - distance(center, from, to)).clamp(0.0, 1.0);
                let cell = &mut self.alpha[row * self.width + column];
                *cell = cell.max(covered);
            }
        }
    }
}

/// `value` as a coordinate.
fn pixel(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

/// The pixels from `low` to `high` within `0..limit`.
fn span(low: f64, high: f64, limit: usize) -> std::ops::Range<usize> {
    let bound = |value: f64| value.clamp(0.0, pixel(limit)) as usize;
    bound(low.floor())..bound(high.ceil())
}

/// The distance from `point` to the segment from `from` to `to`.
fn distance(point: Point, from: Point, to: Point) -> f64 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx * dx + dy * dy;
    let along = match length {
        0.0 => 0.0,
        _ => (((point.0 - from.0) * dx + (point.1 - from.1) * dy) / length).clamp(0.0, 1.0),
    };
    (point.0 - from.0 - along * dx).hypot(point.1 - from.1 - along * dy)
}

/// `points` with no piece longer than `longest`, so that a wave bends them smoothly.
fn divided(points: &[Point], longest: f64) -> Vec<Point> {
    let mut all = points.first().copied().into_iter().collect::<Vec<_>>();
    for pair in points.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let pieces = ((to.0 - from.0).hypot(to.1 - from.1) / longest).ceil().max(1.0);
        let mut step = 1.0;
        while step <= pieces {
            let along = step / pieces;
            all.push((from.0 + (to.0 - from.0) * along, from.1 + (to.1 - from.1) * along));
            step += 1.0;
        }
    }
    all
}

/// Draws `letters` as a PNG: large bold letters, each a little turned, moved and slanted, never so much that two
/// touch, the whole row bent by a soft wave, with two thin curves through it and a few dots, enough to keep out robots
/// that read the text of a page but not a person. Its background is transparent, so it takes the surface of the page;
/// in a `dark` theme the letters are light.
pub fn draw(letters: &str, dark: bool) -> Vec<u8> {
    let (width, height) = (WIDTH * SCALE, HEIGHT * SCALE);
    let (wide, high) = (pixel(width), pixel(height));
    let mut canvas = Canvas::new(width, height);
    let mut dice = Dice::new();
    let count = pixel(letters.chars().count().max(1));
    let cell = wide / count;
    let (amplitude, period, phase) = (
        dice.between(4.0, 7.0),
        dice.between(180.0, 280.0),
        dice.between(0.0, 2.0 * PI),
    );
    let wave = |(x, y): Point| (x, y + amplitude * (2.0 * PI * x / period + phase).sin());
    let mut place = 0.0;
    for letter in letters.chars() {
        let size = dice.between(0.92, 1.08);
        let (tall, broad) = (high * 0.5 * size, high * 0.5 * 0.55 * size);
        let (angle, slant) = (dice.between(-14.0, 14.0).to_radians(), dice.between(-0.12, 0.12));
        let center = (
            cell * (place + 0.5) + dice.between(-5.0, 5.0),
            high / 2.0 + dice.between(-8.0, 8.0),
        );
        let (sin, cos) = angle.sin_cos();
        let turned = |&(x, y): &Point| {
            let (u, v) = ((x - 0.5) * broad, (y - 0.5) * tall);
            let u = u + slant * v;
            (center.0 + u * cos - v * sin, center.1 + u * sin + v * cos)
        };
        for stroke in glyph(letter) {
            let points: Vec<Point> = stroke.iter().map(turned).collect();
            let bent: Vec<Point> = divided(&points, 4.0).into_iter().map(wave).collect();
            canvas.stroke(&bent, 5.5);
        }
        place += 1.0;
    }
    for _ in 0..2 {
        let (start, end) = (
            (0.0, high * dice.between(0.3, 0.7)),
            (wide, high * dice.between(0.3, 0.7)),
        );
        let (first, second) = (
            (wide / 3.0, high * dice.between(0.0, 1.0)),
            (wide * 2.0 / 3.0, high * dice.between(0.0, 1.0)),
        );
        let curve: Vec<Point> = (0..=64)
            .map(|step| {
                let t = f64::from(step) / 64.0;
                let s = 1.0 - t;
                let blend = |a: f64, b: f64, c: f64, d: f64| {
                    s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d
                };
                (
                    blend(start.0, first.0, second.0, end.0),
                    blend(start.1, first.1, second.1, end.1),
                )
            })
            .collect();
        canvas.stroke(&curve, 1.5);
    }
    for _ in 0..12 {
        let dot = (dice.between(0.0, wide), dice.between(0.0, high));
        canvas.stroke(&[dot], dice.between(1.5, 3.0));
    }
    png(&canvas, if dark { LIGHT_INK } else { DARK_INK })
}

/// `canvas` as a PNG of `ink`, each pixel as opaque as the canvas says.
fn png(canvas: &Canvas, ink: [u8; 3]) -> Vec<u8> {
    let mut rows = Vec::with_capacity(canvas.height * (1 + canvas.width * 4));
    for row in canvas.alpha.chunks(canvas.width) {
        rows.push(0);
        for alpha in row {
            rows.extend_from_slice(&ink);
            rows.push((alpha * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
    zlib.write_all(&rows).expect("writes to memory");
    let data = zlib.finish().expect("writes to memory");
    let mut header = Vec::with_capacity(13);
    for side in [canvas.width, canvas.height] {
        header.extend_from_slice(&u32::try_from(side).unwrap_or(u32::MAX).to_be_bytes());
    }
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &data);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.sum().to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_names_letters_until_it_expires_and_answers_once() {
        let token = issue_at(1_000);
        let letters = letters_at(&token, 1_000).expect("the letters of a fresh token");
        assert_eq!(letters.len(), LENGTH);
        assert!(letters.chars().all(|letter| LETTERS.contains(letter)));
        assert_eq!(letters_at(&token, 1_000 + VALID.as_secs()), None, "expired");

        assert!(answer_at(&token, &format!(" {} ", letters.to_lowercase()), 1_001));
        assert!(!answer_at(&token, &letters, 1_002), "a token answers once");

        let other = issue_at(1_000);
        assert!(!answer_at(&other, "", 1_000));
        let letters = letters_at(&other, 1_000).expect("still valid");
        assert!(!answer_at(&other, &letters, 1_000), "a wrong answer spent it");
    }

    #[test]
    fn a_token_the_showcase_did_not_issue_names_nothing() {
        let token = issue_at(1_000);
        let mut forged = token.clone().into_bytes();
        forged[2 * NONCE + 1] = if forged[2 * NONCE + 1] == b'f' { b'e' } else { b'f' };
        let forged = String::from_utf8(forged).unwrap();
        assert_eq!(letters_at(&forged, 1_000), None, "its expiry changed");
        assert_eq!(letters_at(&token[1..], 1_000), None);
        assert_eq!(letters_at(&format!("{}zz", &token[2..]), 1_000), None);
        assert_eq!(letters_at("", 1_000), None);
    }

    #[test]
    fn every_letter_has_strokes_and_the_image_is_a_png_of_its_size() {
        assert!(LETTERS.chars().all(|letter| !glyph(letter).is_empty()));
        let image = draw("AC3XY", true);
        assert_eq!(&image[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&image[12..16], b"IHDR");
        let side = |at: usize| u32::from_be_bytes(image[at..at + 4].try_into().unwrap());
        assert_eq!((side(16), side(20)), (480, 160));
    }
}

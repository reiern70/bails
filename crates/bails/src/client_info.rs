//! What the browser tells of itself (#186), as Wicket's `ClientInfo`, which its `AjaxClientInfoBehavior` gathers: the
//! visitor's time zone, languages and screen, kept in the session.
//!
//! A component asks for it with [`ComponentExt::on_client_info`](crate::ComponentExt::on_client_info): its element gets
//! `data-bails-on-client-info` with the URL of its event [`CLIENT_INFO_EVENT`], and once the page shows the element,
//! when it loads or when an Ajax answer adds it, the client sends that event with what the browser tells, without the
//! veil. The server reads it into a [`ClientInfo`], keeps it in the session, in place of the one before, and runs the
//! component's handler; from then on every request of the session reads it with
//! [`EventContext::client_info`](crate::EventContext::client_info) or
//! [`PageContext::client_info`](crate::PageContext::client_info), the latter while a page renders too.
//!
//! ```
//! # use bails::{ComponentExt, Label};
//! # struct Visit;
//! // Renders the time in the visitor's time zone, once the browser said which it is.
//! let clock = Label::new(|_: &Visit| "09:00 UTC").on_client_info(|_: &mut Visit, cx| cx.add("clock"));
//! ```
//!
//! # What is kept
//!
//! Only what the browser sent and the fields below allow, each checked, and none of it trusted: a script can send
//! anything as any field, so what the application does with it must hold for any value the type allows. A field whose
//! value does not fit is left out, as if the browser had not sent it; the others are kept. The whole fits in a few
//! hundred bytes, so a session kept in a cookie stays small. It is kept with the session's data and goes with it: a
//! logout ([`EventContext::end_session`](crate::EventContext::end_session)) drops it, a login
//! ([`renew_session`](crate::EventContext::renew_session)) keeps it, and it ends when the session expires.
//!
//! Together these tell browsers apart, as fingerprints do: an application that asks for them says so in its privacy
//! notice. Bails itself keeps them in the session alone; what an application copies elsewhere, into a page's state or
//! a database, is the application's to keep and to drop.
//!
//! | Field | From the browser's | Kept as |
//! |---|---|---|
//! | `time-zone` | `Intl.DateTimeFormat().resolvedOptions().timeZone` | [`time_zone`](ClientInfo::time_zone): an IANA name, at most 64 ASCII letters, digits, `/`, `_`, `+` and `-` |
//! | `utc-offset` | `-new Date().getTimezoneOffset()` | [`utc_offset`](ClientInfo::utc_offset): minutes east of UTC, within 18 hours |
//! | `language`, each | `navigator.languages` | [`languages`](ClientInfo::languages): the first 8, each a language tag of at most 35 ASCII letters, digits and `-` |
//! | `screen-width`, `screen-height` | `screen.width`, `screen.height` | [`screen`](ClientInfo::screen), in CSS pixels, each at most 100 000 |
//! | `window-width`, `window-height` | `innerWidth`, `innerHeight` | [`window`](ClientInfo::window), as the screen's |
//! | `pixel-ratio` | `devicePixelRatio` | [`pixel_ratio`](ClientInfo::pixel_ratio): from 0.1 to 16 |
//! | `dark` | `matchMedia('(prefers-color-scheme: dark)')` | [`dark`](ClientInfo::dark) |
//! | `reduced-motion` | `matchMedia('(prefers-reduced-motion: reduce)')` | [`reduced_motion`](ClientInfo::reduced_motion) |
//! | `touch` | `navigator.maxTouchPoints > 0` | [`touch`](ClientInfo::touch) |
//!
//! Wicket's `ClientProperties` has more, which Bails leaves out: the user agent, which every request brings in its
//! `User-Agent` header; the host name, in its `Host`; whether cookies are enabled, which the session's cookie tells;
//! the colour depth and Java, which tell nothing today; and the offset in summer time, which the time zone's name gives.
//! Wicket gathers them too by sending the browser to a page of its own before the first, `BrowserInfoPage`, when its
//! settings ask (`setGatherExtendedBrowserInfo`); Bails has no such page, since a page that needs them asks by Ajax.

use serde::{Deserialize, Serialize};

use crate::event::Params;

/// The event a component that asks for the client's information sends (#186): the client sends it from an element with
/// `data-bails-on-client-info="<url>"` once the page shows the element, never from the browser's own events.
pub const CLIENT_INFO_EVENT: &str = "client-info";

/// The field of the IANA time zone.
pub const TIME_ZONE_FIELD: &str = "time-zone";
/// The field of the offset from UTC, in minutes east of it.
pub const UTC_OFFSET_FIELD: &str = "utc-offset";
/// The field of a language the browser prefers, once for each, the first preferred first.
pub const LANGUAGE_FIELD: &str = "language";
/// The field of the screen's width, in CSS pixels.
pub const SCREEN_WIDTH_FIELD: &str = "screen-width";
/// The field of the screen's height, in CSS pixels.
pub const SCREEN_HEIGHT_FIELD: &str = "screen-height";
/// The field of the window's width, in CSS pixels.
pub const WINDOW_WIDTH_FIELD: &str = "window-width";
/// The field of the window's height, in CSS pixels.
pub const WINDOW_HEIGHT_FIELD: &str = "window-height";
/// The field of the ratio of device pixels to CSS pixels.
pub const PIXEL_RATIO_FIELD: &str = "pixel-ratio";
/// The field of whether the user prefers a dark colour scheme: `true` or `false`.
pub const DARK_FIELD: &str = "dark";
/// The field of whether the user prefers reduced motion: `true` or `false`.
pub const REDUCED_MOTION_FIELD: &str = "reduced-motion";
/// The field of whether the device has a touch screen: `true` or `false`.
pub const TOUCH_FIELD: &str = "touch";

/// The longest time zone name kept, in bytes.
const TIME_ZONE_LIMIT: usize = 64;
/// The most languages kept.
const LANGUAGES_LIMIT: usize = 8;
/// The longest language tag kept, in bytes: BCP 47's longest usual tag.
const LANGUAGE_LIMIT: usize = 35;
/// The farthest offset from UTC kept, in minutes: 18 hours, as the farthest an offset may be.
const OFFSET_LIMIT: i16 = 18 * 60;
/// The longest side kept, in CSS pixels.
const SIDE_LIMIT: u32 = 100_000;

/// What the browser told of itself (#186): see [the module](self). Each part is `None`, or empty, when the browser did
/// not send it, or sent what does not fit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClientInfo {
    time_zone: Option<String>,
    utc_offset: Option<i16>,
    languages: Vec<String>,
    screen: Option<Size>,
    window: Option<Size>,
    pixel_ratio: Option<f32>,
    dark: Option<bool>,
    reduced_motion: Option<bool>,
    touch: Option<bool>,
}

/// A width and a height, in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

impl ClientInfo {
    /// Reads what a browser sent in `fields`, keeping each value only if it fits ([the module](self)), and leaving out
    /// the fields it does not know.
    pub fn from_fields(fields: &Params) -> Self {
        let size = |width: &str, height: &str| {
            Some(Size {
                width: side(fields.get(width))?,
                height: side(fields.get(height))?,
            })
        };
        Self {
            time_zone: fields
                .get(TIME_ZONE_FIELD)
                .filter(|zone| is_time_zone(zone))
                .map(str::to_owned),
            utc_offset: fields
                .get(UTC_OFFSET_FIELD)
                .and_then(|offset| offset.parse::<i16>().ok())
                .filter(|offset| (-OFFSET_LIMIT..=OFFSET_LIMIT).contains(offset)),
            languages: fields
                .get_all(LANGUAGE_FIELD)
                .filter(|tag| is_language(tag))
                .take(LANGUAGES_LIMIT)
                .map(str::to_owned)
                .collect(),
            screen: size(SCREEN_WIDTH_FIELD, SCREEN_HEIGHT_FIELD),
            window: size(WINDOW_WIDTH_FIELD, WINDOW_HEIGHT_FIELD),
            pixel_ratio: fields
                .get(PIXEL_RATIO_FIELD)
                .and_then(|ratio| ratio.parse::<f32>().ok())
                .filter(|ratio| (0.1..=16.0).contains(ratio))
                .map(|ratio| (ratio * 100.0).round() / 100.0),
            dark: flag(fields.get(DARK_FIELD)),
            reduced_motion: flag(fields.get(REDUCED_MOTION_FIELD)),
            touch: flag(fields.get(TOUCH_FIELD)),
        }
    }

    /// The visitor's time zone, an IANA name such as `Europe/Madrid`, which the browser's settings give. A crate such as
    /// `chrono-tz` parses it, and refuses one it does not know.
    pub fn time_zone(&self) -> Option<&str> {
        self.time_zone.as_deref()
    }

    /// How far the browser's clock was from UTC when it sent this, in minutes east of it: `120` in Madrid in summer.
    pub fn utc_offset(&self) -> Option<i16> {
        self.utc_offset
    }

    /// The languages the browser prefers, the first preferred first, as language tags such as `es-ES`. The request's
    /// `Accept-Language` usually says the same, and chooses the [language](crate::EventContext::language) of its texts.
    pub fn languages(&self) -> &[String] {
        &self.languages
    }

    /// The screen's size.
    pub fn screen(&self) -> Option<Size> {
        self.screen
    }

    /// The size of the window's page, when the browser sent this: it changes as the user resizes it.
    pub fn window(&self) -> Option<Size> {
        self.window
    }

    /// How many device pixels a CSS pixel takes, rounded to hundredths: `2` on most phones.
    pub fn pixel_ratio(&self) -> Option<f32> {
        self.pixel_ratio
    }

    /// Whether the user prefers a dark colour scheme.
    pub fn dark(&self) -> Option<bool> {
        self.dark
    }

    /// Whether the user prefers reduced motion.
    pub fn reduced_motion(&self) -> Option<bool> {
        self.reduced_motion
    }

    /// Whether the device has a touch screen.
    pub fn touch(&self) -> Option<bool> {
        self.touch
    }
}

fn is_time_zone(zone: &str) -> bool {
    !zone.is_empty()
        && zone.len() <= TIME_ZONE_LIMIT
        && zone
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'+' | b'-'))
}

fn is_language(tag: &str) -> bool {
    tag.len() <= LANGUAGE_LIMIT
        && tag.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && tag.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn side(value: Option<&str>) -> Option<u32> {
    value?.parse::<u32>().ok().filter(|side| *side <= SIDE_LIMIT)
}

fn flag(value: Option<&str>) -> Option<bool> {
    match value? {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(all: &[(&str, &str)]) -> Params {
        let mut fields = Params::new();
        for (name, value) in all {
            fields.push(*name, *value);
        }
        fields
    }

    #[test]
    fn reads_what_the_browser_sent() {
        let info = ClientInfo::from_fields(&fields(&[
            ("time-zone", "America/Argentina/Buenos_Aires"),
            ("utc-offset", "-180"),
            ("language", "es-AR"),
            ("language", "en"),
            ("screen-width", "1920"),
            ("screen-height", "1080"),
            ("window-width", "1280"),
            ("window-height", "720"),
            ("pixel-ratio", "1.3333333"),
            ("dark", "true"),
            ("reduced-motion", "false"),
            ("touch", "false"),
            ("other", "x"),
        ]));

        assert_eq!(info.time_zone(), Some("America/Argentina/Buenos_Aires"));
        assert_eq!(info.utc_offset(), Some(-180));
        assert_eq!(info.languages(), ["es-AR", "en"]);
        assert_eq!(
            info.screen(),
            Some(Size {
                width: 1920,
                height: 1080
            })
        );
        assert_eq!(
            info.window(),
            Some(Size {
                width: 1280,
                height: 720
            })
        );
        assert_eq!(info.pixel_ratio(), Some(1.33));
        assert_eq!(info.dark(), Some(true));
        assert_eq!(info.reduced_motion(), Some(false));
        assert_eq!(info.touch(), Some(false));
    }

    #[test]
    fn leaves_out_what_does_not_fit_and_keeps_the_rest() {
        let long = "a".repeat(65);
        let info = ClientInfo::from_fields(&fields(&[
            ("time-zone", "Europe/Madrid<script>"),
            ("utc-offset", "1081"),
            ("language", "<b>"),
            ("language", "1en"),
            ("language", "de-CH"),
            ("screen-width", "100001"),
            ("screen-height", "800"),
            ("window-width", "-5"),
            ("window-height", "600"),
            ("pixel-ratio", "NaN"),
            ("dark", "yes"),
            ("touch", "true"),
        ]));

        assert_eq!(info.time_zone(), None);
        assert_eq!(info.utc_offset(), None);
        assert_eq!(info.languages(), ["de-CH"]);
        assert_eq!(info.screen(), None);
        assert_eq!(info.window(), None);
        assert_eq!(info.pixel_ratio(), None);
        assert_eq!(info.dark(), None);
        assert_eq!(info.touch(), Some(true));

        assert_eq!(
            ClientInfo::from_fields(&fields(&[("time-zone", &long)])).time_zone(),
            None
        );
        assert_eq!(
            ClientInfo::from_fields(&fields(&[("pixel-ratio", "inf")])).pixel_ratio(),
            None
        );
        assert_eq!(ClientInfo::from_fields(&fields(&[])), ClientInfo::default());
    }

    #[test]
    fn keeps_an_offset_within_eighteen_hours_alone() {
        for (sent, kept) in [
            ("1080", Some(1080)),
            ("-1080", Some(-1080)),
            ("-1081", None),
            ("32767", None),
            // Whose absolute value an `i16` does not hold (#1672).
            ("-32768", None),
        ] {
            let info = ClientInfo::from_fields(&fields(&[("utc-offset", sent)]));
            assert_eq!(info.utc_offset(), kept, "{sent}");
        }
    }

    #[test]
    fn keeps_eight_languages_at_most() {
        let all: Vec<(&str, &str)> = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]
            .iter()
            .map(|tag| ("language", *tag))
            .collect();

        assert_eq!(
            ClientInfo::from_fields(&fields(&all)).languages(),
            ["a", "b", "c", "d", "e", "f", "g", "h"]
        );
    }
}

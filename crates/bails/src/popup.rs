//! A link's popup window (#1143), as Wicket's `PopupSettings`: [`Popup`].

use std::fmt::Write;

/// The attribute of an `<a>` that opens a popup window (#1143): the window's features, which the client checks.
pub const POPUP_ATTRIBUTE: &str = "data-bails-popup";

/// The attribute of an `<a>` that opens a popup window: the topic the client publishes once it closed (#1395).
pub const POPUP_CLOSED_ATTRIBUTE: &str = "data-bails-popup-closed";

/// The attribute of an `<a>` that closes the popup window it is in (#1395).
pub const POPUP_CLOSE_ATTRIBUTE: &str = "data-bails-popup-close";

/// The most characters of the topic of a window's closing.
const TOPIC_LIMIT: usize = 128;

/// The most characters of a window's name.
const NAME_LIMIT: usize = 64;

/// The largest width, height, left or top, in CSS pixels.
const PIXELS_LIMIT: i32 = 99_999;

/// The window a link opens, with [`ComponentExt::opens_popup`](crate::ComponentExt::opens_popup): its name, size,
/// place and bars, as Wicket's `PopupSettings` (#1143).
///
/// ```
/// use bails::popup::{Bar, Popup};
///
/// let help = Popup::new("help").size(640, 480).at(40, 40).with(Bar::Scroll);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    name: String,
    features: String,
    closed: Option<String>,
}

/// A bar, or a frame the user resizes it by, a [`Popup`] asks the browser for. A browser of today decides itself which
/// it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Bar {
    /// The bar with the page's address.
    Location,
    /// The bar with the browser's menu.
    Menu,
    /// The frame that resizes it.
    Resize,
    /// The bars that scroll it.
    Scroll,
    /// The bar at its foot.
    Status,
    /// The bar with the browser's buttons.
    Tool,
}

impl Popup {
    /// A window named `name`: the next link that names it so shows its page there, in front of the others.
    ///
    /// # Panics
    ///
    /// When `name` is no name for a window: 1 to 64 ASCII letters, digits, `-` and `_`, a letter or a digit first.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(
            name.len() <= NAME_LIMIT
                && name.starts_with(|first: char| first.is_ascii_alphanumeric())
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
            "`{name}` is no window's name: 1 to {NAME_LIMIT} ASCII letters, digits, `-` and `_`, a letter or a digit first"
        );
        Self {
            name,
            features: "popup".to_owned(),
            closed: None,
        }
    }

    /// The same window, `width` by `height` CSS pixels inside.
    pub fn size(self, width: u16, height: u16) -> Self {
        self.pixels("width", width.into()).pixels("height", height.into())
    }

    /// The same window, its corner `left` and `top` CSS pixels from the screen's.
    ///
    /// # Panics
    ///
    /// When either is 100 000 or more.
    pub fn at(self, left: i32, top: i32) -> Self {
        self.pixels("left", left).pixels("top", top)
    }

    /// The same window, which asks for `bar` too.
    pub fn with(mut self, bar: Bar) -> Self {
        self.features.push_str(match bar {
            Bar::Location => ",location",
            Bar::Menu => ",menubar",
            Bar::Resize => ",resizable",
            Bar::Scroll => ",scrollbars",
            Bar::Status => ",status",
            Bar::Tool => ",toolbar",
        });
        self
    }

    /// The same window, whose closing the page that opened it hears (#1395), however it was closed: the client publishes
    /// `topic` there, which its scripts subscribe to with `Bails.Event.subscribe(topic, (event, name) => …)`, `name` being
    /// the window's.
    ///
    /// ```
    /// use bails::popup::Popup;
    ///
    /// let order = Popup::new("order").publishes_closed("/orders/closed");
    /// ```
    ///
    /// # Panics
    ///
    /// When `topic` is not 1 to 128 ASCII letters, digits, `-`, `_`, `.`, `:` and `/`.
    pub fn publishes_closed(mut self, topic: impl Into<String>) -> Self {
        let topic = topic.into();
        assert!(
            (1..=TOPIC_LIMIT).contains(&topic.len())
                && topic
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/')),
            "`{topic}` is no topic of a window's closing: 1 to {TOPIC_LIMIT} ASCII letters, digits, `-`, `_`, `.`, `:` and `/`"
        );
        self.closed = Some(topic);
        self
    }

    fn pixels(mut self, feature: &str, pixels: i32) -> Self {
        assert!(
            (-PIXELS_LIMIT..=PIXELS_LIMIT).contains(&pixels),
            "a popup's {feature} of {pixels} pixels is off every screen"
        );
        let _ = write!(self.features, ",{feature}={pixels}");
        self
    }

    /// The window's name, the link's `target`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the link's [`POPUP_ATTRIBUTE`] holds.
    pub(crate) fn features(&self) -> &str {
        &self.features
    }

    /// What the link's [`POPUP_CLOSED_ATTRIBUTE`] holds, if it has one.
    pub(crate) fn closed(&self) -> Option<&str> {
        self.closed.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_features_are_its_size_its_place_and_its_bars() {
        let popup = Popup::new("help").size(640, 480).at(-1280, 0).with(Bar::Scroll);
        assert_eq!(popup.name(), "help");
        assert_eq!(
            popup.features(),
            "popup,width=640,height=480,left=-1280,top=0,scrollbars"
        );
    }

    #[test]
    #[should_panic(expected = "no window's name")]
    fn its_name_is_no_keyword_of_target() {
        let _ = Popup::new("_self");
    }

    #[test]
    #[should_panic(expected = "no topic")]
    fn its_closing_is_no_subscription_to_every_topic() {
        let _ = Popup::new("help").publishes_closed("*");
    }

    #[test]
    #[should_panic(expected = "off every screen")]
    fn its_place_is_on_a_screen() {
        let _ = Popup::new("help").at(100_000, 0);
    }
}

//! The page's veil while a request waits or is on its way (#462), as Wicket's `PageVeilBehavior`.

use std::time::Duration;

/// The longest delay the page writes; a longer one is this.
const LONGEST: Duration = Duration::from_millis(999_999);

/// Whether the client veils the whole page while its requests wait or are on their way, and after how long: for the
/// application ([`AppBuilder::veil`](crate::AppBuilder::veil)) or for one render of a page
/// ([`RenderContext::page_veil`](crate::RenderContext::page_veil)). The calls of an element with an
/// [indicator](super::AjaxAttributes::indicator) show it in place of the veil; those that say
/// [`no_veil`](super::AjaxAttributes::no_veil) show none.
///
/// Without the JavaScript client, the browser loads a page, and shows it is busy as it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Veil {
    /// The veil shows once a request waited this long, at most 999 999 milliseconds; zero for at once.
    After(Duration),
    /// No veil: the page is marked busy, `bails-busy` on its `<html>`, and nothing covers it.
    Off,
}

impl Veil {
    /// The content of the page's [`VEIL_META`](super::VEIL_META).
    pub(crate) fn content(self) -> String {
        match self {
            Self::After(delay) => delay.min(LONGEST).as_millis().to_string(),
            Self::Off => "none".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_milliseconds_or_none() {
        assert_eq!(Veil::After(Duration::from_millis(1500)).content(), "1500");
        assert_eq!(Veil::After(Duration::ZERO).content(), "0");
        assert_eq!(Veil::After(Duration::from_secs(3600)).content(), "999999");
        assert_eq!(Veil::Off.content(), "none");
    }
}

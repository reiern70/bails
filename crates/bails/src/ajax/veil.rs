//! The page's veil while a request waits or is on its way (#462, #800), as Advanced Widgets' `PageVeilBehavior`:
//! invisible for a delay, so that a quick request flashes nothing, then a veil over the page with a spinner.

use std::time::Duration;

use crate::{Component, Markup, RenderContext, Result};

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
    /// The delay before the veil shows, unless the application or a page says otherwise: 300 milliseconds.
    pub const DEFAULT_DELAY: Duration = Duration::from_millis(300);

    /// The content of the page's [`VEIL_META`](super::VEIL_META).
    pub(crate) fn content(self) -> String {
        match self {
            Self::After(delay) => delay.min(LONGEST).as_millis().to_string(),
            Self::Off => "none".to_owned(),
        }
    }
}

impl Default for Veil {
    /// The veil after [`DEFAULT_DELAY`](Self::DEFAULT_DELAY).
    fn default() -> Self {
        Self::After(Self::DEFAULT_DELAY)
    }
}

/// The page's veil as a component a page adds (#800), as Advanced Widgets' `PageVeilBehavior`: while the page's
/// requests wait or are on their way, nothing shows for its delay, 300 milliseconds unless [`after`](Self::after)
/// says otherwise, then a veil over the page with a spinner, until the request is done or failed. It renders nothing
/// of its own: put it on an empty element of the page's template, such as `<div bails:id="veil"></div>`; it chooses
/// the page's veil with [`RenderContext::page_veil`], over the application's
/// ([`AppBuilder::veil`](crate::AppBuilder::veil)).
///
/// ```
/// use std::time::Duration;
///
/// use bails::ajax::PageVeil;
///
/// // A page whose veil waits half a second.
/// let veil = PageVeil::after(Duration::from_millis(500));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageVeil(Veil);

impl PageVeil {
    /// The veil after [`Veil::DEFAULT_DELAY`].
    pub fn new() -> Self {
        Self::default()
    }

    /// The veil once a request waited `delay`, at most 999 999 milliseconds; zero for at once.
    pub fn after(delay: Duration) -> Self {
        Self(Veil::After(delay))
    }

    /// No veil: the page is marked busy, and nothing covers it.
    pub fn off() -> Self {
        Self(Veil::Off)
    }

    /// The veil it chooses.
    pub fn veil(self) -> Veil {
        self.0
    }
}

impl<S> Component<S> for PageVeil {
    fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.page_veil(self.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_300_milliseconds_unless_told() {
        assert_eq!(Veil::default().content(), "300");
        assert_eq!(PageVeil::new().veil(), Veil::After(Duration::from_millis(300)));
        assert_eq!(PageVeil::off().veil(), Veil::Off);
    }

    #[test]
    fn writes_the_milliseconds_or_none() {
        assert_eq!(Veil::After(Duration::from_millis(1500)).content(), "1500");
        assert_eq!(Veil::After(Duration::ZERO).content(), "0");
        assert_eq!(Veil::After(Duration::from_secs(3600)).content(), "999999");
        assert_eq!(Veil::Off.content(), "none");
    }
}

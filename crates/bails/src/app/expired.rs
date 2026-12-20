//! What a request for a page whose version expired is answered with (#184): the "page expired" error page, or the page
//! started again from its URL.

use std::sync::atomic::Ordering;

use http::Response;

use super::pages::PageHandler;
use super::routes::{Route, UrlParams};
use super::{Exchange, Inner};
use crate::lifecycle::{PageStart, tell_pages};
use crate::{Body, Error, ErrorKind, Result, StateToken, StoredState};

/// What a request for a version of a page whose state is gone is answered with, set with
/// [`AppBuilder::expired_pages`](crate::AppBuilder::expired_pages): a page left open past the
/// [state's time to live](crate::AppBuilder::state_ttl), evicted from the store, of a session that ended or was renewed,
/// or after the server restarted with a store in memory.
///
/// Wicket starts such a page again by default (`recreateBookmarkablePagesAfterExpiry`). Bails answers with the error
/// page by default, as it did before this setting: a page's [`init`](crate::Page::init) may do more than read, as
/// count a visit, reserve a seat or send a message, and a page started again runs it without the user asking. An
/// application whose pages' `init` only read turns [`Recreate`](Self::Recreate) on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExpiredPages {
    /// The "page expired" [error page](crate::ErrorPages), `410 Gone`, which links to the page's bookmarkable URL to
    /// start again, and to the application's [home page](crate::AppBuilder::home). An Ajax request gets `reload`, so
    /// the client loads the page's URL, which answers with it.
    #[default]
    ErrorPage,
    /// The page started again: a fresh visit to its bookmarkable URL, its state made by
    /// [`init`](crate::Page::init) from the parameters of the URL asked for alone, without Bails' own (`s`, `e`, `r`),
    /// in a new instance, as Wicket's `recreateBookmarkablePagesAfterExpiry`. The [access rules](crate::access) and the
    /// page listeners' [`making`](crate::lifecycle::PageListener::making) guard it, as any fresh visit, and the page
    /// listeners hear it [expired](crate::lifecycle::PageListener::expired) first.
    ///
    /// - A version asked for by `GET` or `HEAD`, a reload or a bookmark of a page's `?s=` URL, renders the page started
    ///   again, at once.
    /// - An event never runs on the page started again, unless the application
    ///   [runs the page's](crate::AppBuilder::run_expired_events_of), as Wicket's `callListenerAfterExpiry` is off by
    ///   default: its handler is for a state that is gone. An event without the client, a form's post or a link, is answered with a
    ///   `303` to the page's bookmarkable URL with the state token it brought, which starts the page again, as above;
    ///   without that token, one that is not made as Bails' tokens are, or one longer than 2 KiB, as a
    ///   [`SealedStore`](crate::SealedStore)'s of a large state, to the bookmarkable URL alone, a fresh visit without
    ///   the notice. An Ajax event gets `reload`, as with [`ErrorPage`](Self::ErrorPage), and the client loads the
    ///   page's URL, which starts it again too.
    /// - A component's resource of a version that is gone stays `410`: it is not a page.
    ///
    /// With `notice`, the page started again shows a warning at its root, which its
    /// [`FeedbackPanel`](crate::form::FeedbackPanel) renders: "This page had expired, so it was started again.", the
    /// text `page-recreated`, which the application's [texts](crate::AppBuilder::texts) may give in each language.
    Recreate {
        /// Whether the page started again shows that it was.
        notice: bool,
    },
}

/// The longest state token that goes back into the URL of a page started again: a URL longer than about 2 KiB is cut
/// or refused on the way by some proxies, as the token of a [`SealedStore`](crate::SealedStore) with a large state
/// would make it.
const MAX_TOKEN: usize = 2048;

/// Whether `token`, a state token a request brought, may go back into the URL of a page started again: the letters,
/// digits and punctuation Bails' stores make their tokens of, and up to [`MAX_TOKEN`] bytes, so a forged one never
/// writes into the `Location` what Bails would not.
pub(crate) fn is_token_like(token: &str) -> bool {
    token.len() <= MAX_TOKEN && is_token_text(token)
}

/// Whether `token` is made of the letters, digits and punctuation Bails' stores make their tokens of.
pub(crate) fn is_token_text(token: &str) -> bool {
    !token.is_empty()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

/// A page started again for an event whose version was gone (#1126).
pub(crate) enum Restarted {
    /// The version the event runs on, which no store keeps: the one the event makes is the first saved.
    Made(StoredState),
    /// The page was refused, or sent the browser elsewhere.
    Answered(Response<Body>),
}

impl Inner {
    /// Whether an event of `page` that `error` stopped runs on the page started again (#1126).
    pub(super) fn restarts(&self, page: &dyn PageHandler, error: &Error) -> bool {
        error.kind() == ErrorKind::Expired && self.expired_events.contains(&page.page_type().1)
    }

    /// Starts `page` again for the event of `render`, of the version of `token`, which is gone (#1126). Its instance is
    /// derived from the two, so an event sent twice spends one render of one page, and runs once.
    pub(super) async fn restart(
        &self,
        page: &dyn PageHandler,
        route: &Route,
        exchange: &Exchange,
        (path, query): UrlParams<'_>,
        (token, render): (&StateToken, u64),
    ) -> Result<Restarted> {
        tracing::debug!(
            path = exchange.parts.uri.path(),
            "an event of a page whose version expired runs on the page started again"
        );
        self.tell_expired(page, route, exchange);
        exchange.restarted.store(true, Ordering::Relaxed);
        let instance = exchange.session.render_keys().restarted(token.as_str(), render);
        page.restart(self, route, exchange, path, query, instance).await
    }

    /// Tells the page listeners of a page whose state is gone (#181).
    pub(super) fn tell_expired(&self, page: &dyn PageHandler, route: &Route, exchange: &Exchange) {
        if self.page_listeners.is_empty() {
            return;
        }
        let start = PageStart::new(page.page_type(), route.pattern(), None, &exchange.parts.extensions);
        tell_pages(&self.page_listeners, self.forward_panics, |listener| {
            listener.expired(&start)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_token_is_made_of_goes_back_into_the_url() {
        for token in ["7f3a.4", "AbC-12_x.0", "1", &"a".repeat(MAX_TOKEN)] {
            assert!(is_token_like(token), "{token}");
        }
        for token in [
            "",
            "a b",
            "7f3a.4\r\nSet-Cookie: x",
            "a&e=x.click",
            "a%20b",
            "é",
            &"a".repeat(MAX_TOKEN + 1),
        ] {
            assert!(!is_token_like(token), "{token:?}");
        }
    }

    #[test]
    fn the_error_page_is_the_default() {
        assert_eq!(ExpiredPages::default(), ExpiredPages::ErrorPage);
    }
}

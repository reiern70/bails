//! Where a page opened in a second browser tab goes (#180): the application's home page, a fresh visit of the page, a
//! copy of the page (#318), or nowhere.

use std::any::TypeId;
use std::collections::HashMap;

use super::routes::Routes;

/// Where the client sends a page instance that a second browser tab shows, set for the application with
/// [`AppBuilder::duplicate_tabs`](crate::AppBuilder::duplicate_tabs) and for a page with
/// [`AppBuilder::duplicate_tabs_of`](crate::AppBuilder::duplicate_tabs_of).
///
/// A page instance belongs to the tab that opened it. A duplicated tab, or the page's `?s=` URL opened in a new tab or
/// window while the tab that has it is open, would act on the same instance: the same numbering of versions, the same
/// spent renders, the same pushes. With the JavaScript client, the second tab finds out as it loads, before it sends
/// any event, and leaves for the URL this setting names. Wicket 1.4 had the like, its automatic multi-window support,
/// which gave the new window a page of its own.
///
/// How the client finds out: each tab keeps a random id, and the public ids of the page instances it opened, in the
/// browser's `sessionStorage`, which is the tab's own, and the tabs of the application's origin speak on a
/// `BroadcastChannel`, or through `localStorage` where there is none. A page that a live tab of another id opened, or
/// one shown by a tab whose id another live tab holds, as a duplicated tab copies it, is a duplicate; a reload, the
/// back and forward buttons, and a fresh visit never are. `docs/ajax-protocol.md` says how, and the client's topic
/// `/tab/duplicate` lets a page's script show a message in place of leaving.
///
/// Without JavaScript nothing is found out, and the renders' ids (#176) keep each render's events to one run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum DuplicateTabs {
    /// The second tab goes to the application's [home page](crate::AppBuilder::home); to the page's bookmarkable URL,
    /// as with [`Recreate`](Self::Recreate), when the application has none.
    #[default]
    Home,
    /// The second tab goes to the page's bookmarkable URL, its URL without `s`, with the parameters
    /// [`Page::params`](crate::Page::params) gives, or those it was opened with: a fresh visit that makes an instance
    /// of its own, its state from those parameters, as [`ExpiredPages::Recreate`](crate::ExpiredPages::Recreate) does.
    Recreate,
    /// The second tab gets a copy of the page (#318): a new instance with the state of the version it shows, guarded as
    /// an event is. What the user typed and did not send is not in it. When the server makes none, it goes as with
    /// [`Recreate`](Self::Recreate). Not for a page whose `init` reserved something, which two instances would share.
    Fork,
    /// Both tabs keep the instance, as without the client.
    Allow,
}

/// Where a page a second tab shows goes (#180): the application's choice, and the pages' that differ.
pub(crate) struct Tabs {
    app: DuplicateTabs,
    pages: HashMap<TypeId, DuplicateTabs>,
}

impl Tabs {
    /// The application's choice `app`, and the `pages`' own, each of a type `routes` mounts as a page.
    ///
    /// # Panics
    ///
    /// When a type of `pages` is not mounted as a page: a mistake of the code, found at startup.
    pub(crate) fn new(app: DuplicateTabs, routes: &Routes, pages: Vec<(TypeId, &'static str, DuplicateTabs)>) -> Self {
        let pages = pages
            .into_iter()
            .map(|(type_id, name, tabs)| {
                assert!(
                    routes.mounts_page(type_id),
                    "duplicate_tabs_of names {name}, which is not mounted as a page"
                );
                (type_id, tabs)
            })
            .collect();
        Self { app, pages }
    }

    /// Where a page of type `page` goes.
    pub(crate) fn of(&self, page: TypeId) -> DuplicateTabs {
        self.pages.get(&page).copied().unwrap_or(self.app)
    }
}

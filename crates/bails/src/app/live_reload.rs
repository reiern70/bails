//! Pages that reload by themselves in development (#255): with [`AppBuilder::live_reload`](crate::AppBuilder::live_reload),
//! the pages of an application in [`Mode::Development`](crate::Mode::Development) reload when a file that development
//! reads again changes. The file can be a template a page rendered, an asset a page or a browser asked for, or a `.ftl`
//! file of the texts' directories.
//!
//! It is built on server push (#13), with no endpoint of its own:
//!
//! - Every page of such an application subscribes to the application's own topic of development,
//!   `bails-development:<16 random hexadecimal digits>`, with a token signed for the page and its session, as any
//!   subscription. The random digits come from the operating system, as the session ids'. The token is written into
//!   the page's `<html>`, so the page opens its connection.
//! - The connection is a request as any other: an application in development answers it only from the machines near
//!   it (#272).
//! - Each open connection looks at the files at the [poll interval](crate::AppBuilder::poll_interval), and at least
//!   100 ms apart, with the runtime's [`Timer`](crate::push::Timer). One connection looks at a time.
//! - When a file changed since the last look, the application pushes a reload to its topic, and so to its own pages
//!   only. The next render, asset or request then reads the file again, however recently it looked.
//!
//! The files looked at are those development reads again: the templates rendered so far, the assets served or written
//! so far, and the texts' directories. A file is looked at by its time and size, never read. The push goes through the
//! application's [`PushBus`](crate::push::PushBus) to the pages of every server. Production never subscribes, looks or
//! pushes.

use std::collections::HashMap;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;

use crate::clock::Instant;

use crate::push::Topic;
use crate::reread::{self, Stamp, stamp};
use crate::text::{Files, Shelf};

/// The least time between two looks, whatever the poll interval: the connections look at their timer's pace.
pub(crate) const LEAST: Duration = Duration::from_millis(100);

/// Held by [`look_again`], and by a test that checks a file is not looked at again within its poll interval: the tests
/// share the process, and so the lists of templates and assets.
#[cfg(test)]
pub(crate) static LOOKING_AGAIN: Mutex<()> = Mutex::new(());

/// The pages' live reload of an application.
pub(crate) struct LiveReload {
    /// The application's own topic of development, which each of its pages subscribes to.
    pub(crate) topic: Topic,
    watch: Mutex<Watch>,
}

/// Files of templates and assets, each with its time and size when development read it.
type Watched = Vec<(&'static str, Option<Stamp>)>;

/// What the live reload looked at last, and when.
#[derive(Default)]
struct Watch {
    looked: Option<Instant>,
    /// The files of templates and assets, each with its time and size.
    known: HashMap<&'static str, Option<Stamp>>,
    /// The files of the texts' directories.
    texts: Option<Files>,
}

impl LiveReload {
    /// A live reload whose topic's random part comes from the operating system, as the session ids'. The files of
    /// `texts`' directories are taken as the texts were read, so a change that a request reads before the first look
    /// is still a change (#514).
    pub(crate) fn new(texts: &Shelf) -> Self {
        let random = crate::state::random_bytes::<8>();
        Self {
            topic: Topic::new(format!("bails-development:{}", crate::state::hex(&random))),
            watch: Mutex::new(Watch {
                texts: texts.watched().map(|(_, seen)| seen),
                ..Watch::default()
            }),
        }
    }

    /// Whether a file development reads again changed since the live reload looked last: a template's or an asset's
    /// changed or went, or a file of the texts' directories came, changed or went. It looks only when `poll`, and
    /// [`LEAST`], passed since, and another connection is not looking; a file it sees for the first time is taken as it
    /// was when development read it.
    pub(crate) fn changed(&self, texts: &Shelf, poll: Duration) -> bool {
        self.looked_at(poll, Instant::now(), || {
            let files = reread::watched().into_iter().chain(crate::asset::watched()).collect();
            (files, texts.watched())
        })
    }

    /// Whether the files `watched` gives changed since the live reload looked last: those of templates and assets,
    /// each with its time and size when development read it, and those of the texts' directories as they are now and
    /// as development looked at them last. Called only when the live reload looks, `now`: when `poll`, and [`LEAST`],
    /// passed since it looked last.
    fn looked_at(
        &self,
        poll: Duration,
        now: Instant,
        watched: impl FnOnce() -> (Watched, Option<(Files, Files)>),
    ) -> bool {
        let mut watch = match self.watch.try_lock() {
            Ok(watch) => watch,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        if watch
            .looked
            .is_some_and(|looked| now.saturating_duration_since(looked) < poll.max(LEAST))
        {
            return false;
        }
        watch.looked = Some(now);
        let (files, texts) = watched();
        let mut changed = false;
        let mut known = HashMap::new();
        for (file, read) in files {
            let stamp = stamp(file);
            let before = watch.known.get(file).copied().unwrap_or(read);
            changed |= stamp != before;
            known.insert(file, stamp);
        }
        watch.known = known;
        if let Some((files, seen)) = texts {
            let before = watch.texts.take().unwrap_or(seen);
            changed |= files != before;
            watch.texts = Some(files);
        }
        changed
    }
}

/// Has the next render, request for an asset and request look at their files, however recently they did: one of them
/// changed.
pub(crate) fn look_again(texts: &Shelf) {
    #[cfg(test)]
    let _alone = LOOKING_AGAIN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    reread::look_again();
    crate::asset::look_again();
    texts.look_again();
}

impl std::fmt::Debug for LiveReload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveReload")
            .field("topic", &self.topic)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;

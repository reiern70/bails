//! Texts read again while the application runs (#246, #255): on demand, with
//! [`App::reload_texts`](crate::App::reload_texts), and in [`Mode::Development`](crate::Mode::Development) when a
//! file of their directories changes, as Wicket's resource poll reads a changed `.properties` again.
//!
//! The application keeps its texts on a [`Shelf`]. Each request takes the texts on it when it starts, an `Arc`, and
//! answers with them to its end, so new texts are taken at once, by the requests that start after, and a request never
//! mixes the two. The texts read again are taken unless they cannot be read, as
//! [`TextsBuilder::build`](super::TextsBuilder::build) reports, or [`Texts::check`] finds a problem in them that the
//! texts on the shelf did not have: then they stay as they were, and, in development, the problem is logged.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, TryLockError};
use std::time::Duration;

use crate::clock::Instant;

use super::{Files, Loaded, Texts};
use crate::Result;

/// The application's texts, which can be read again while it runs.
pub(crate) struct Shelf {
    current: RwLock<Arc<Texts>>,
    /// What development looked at last; also held while texts are read again, so that one request reads them.
    watch: Mutex<Watch>,
    /// How many times [`reload_async`](Self::reload_async) started.
    started: AtomicU64,
}

/// The files of the texts' directories as development looked at them last, and when.
struct Watch {
    seen: Files,
    looked: Option<Instant>,
    /// The last start of [`Shelf::reload_async`] whose texts were taken (#1870).
    taken: u64,
}

impl Shelf {
    /// A shelf with `texts`.
    pub(crate) fn new(texts: Texts) -> Self {
        let seen = texts.files.clone();
        Self {
            current: RwLock::new(Arc::new(texts)),
            watch: Mutex::new(Watch {
                seen,
                looked: None,
                taken: 0,
            }),
            started: AtomicU64::new(0),
        }
    }

    /// The texts a request starting now answers with. In development (`poll`), the files of the texts' directories are
    /// looked at first, at most once per `poll`, and the texts are read again when one was added, removed or changed;
    /// while another request does so, this one takes the texts as they are.
    pub(crate) fn current(&self, poll: Option<Duration>) -> Arc<Texts> {
        if let Some(poll) = poll {
            self.look(poll, Instant::now());
        }
        self.texts()
    }

    /// The texts on the shelf.
    pub(crate) fn texts(&self) -> Arc<Texts> {
        Arc::clone(&self.current.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Reads the texts again from their sources, and takes them unless they cannot be read or have a problem the
    /// texts on the shelf did not have. Those of asynchronous sources are as they were when last read.
    pub(crate) fn reload(&self) -> Result<()> {
        let mut watch = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        self.take(&mut watch, None)
    }

    /// As [`reload`](Self::reload), once the asynchronous sources gave their texts (#1870). The texts of a call that
    /// started after this one, and were taken before, stay: they were read later.
    pub(crate) async fn reload_async(&self) -> Result<()> {
        let started = self.started.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(recipe) = self.texts().recipe.clone() else {
            return Ok(());
        };
        let loaded = recipe.load().await?;
        let mut watch = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        if watch.taken > started {
            return Ok(());
        }
        self.take(&mut watch, Some(loaded))?;
        watch.taken = started;
        Ok(())
    }

    /// The files of the texts' directories as they are now, and as development looked at them last; `None` for texts
    /// without directories. What the pages' live reload looks at (#255).
    pub(crate) fn watched(&self) -> Option<(Files, Files)> {
        let texts = self.texts();
        let recipe = texts.recipe.as_ref().filter(|recipe| recipe.reads_dirs())?;
        let now = recipe.files();
        let seen = self.watch.lock().unwrap_or_else(PoisonError::into_inner).seen.clone();
        Some((now, seen))
    }

    /// Has the next request look at the files of the texts' directories, however recently one did: one of them changed.
    pub(crate) fn look_again(&self) {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner).looked = None;
    }

    /// Looks at the files of the texts' directories, unless another request is, or it looked less than `poll` ago, and
    /// reads the texts again when they changed since it looked last.
    fn look(&self, poll: Duration, now: Instant) {
        let mut watch = match self.watch.try_lock() {
            Ok(watch) => watch,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        if watch
            .looked
            .is_some_and(|looked| now.saturating_duration_since(looked) < poll)
        {
            return;
        }
        watch.looked = Some(now);
        let texts = self.texts();
        let Some(recipe) = texts.recipe.as_ref().filter(|recipe| recipe.reads_dirs()) else {
            return;
        };
        let files = recipe.files();
        if files == watch.seen {
            return;
        }
        // Seen, so that texts that cannot be taken are not read again until a file changes again.
        watch.seen = files;
        match self.take(&mut watch, None) {
            Ok(()) => tracing::info!("the texts were read again, since a file of theirs changed"),
            Err(error) => tracing::warn!("a file of the texts changed, but they stay as they were: {error}"),
        }
    }

    /// Reads the texts again, and takes them unless they cannot be read or have a problem the texts on the shelf did
    /// not have; `watch` gets the files they were read from. The asynchronous sources give `loaded`, or what they gave
    /// the texts on the shelf.
    fn take(&self, watch: &mut Watch, loaded: Option<Loaded>) -> Result<()> {
        let texts = self.texts();
        let Some(recipe) = &texts.recipe else {
            return Ok(());
        };
        let loaded = loaded.or_else(|| texts.loaded.clone()).unwrap_or_default();
        let read = Arc::clone(recipe).read(loaded)?.warning_of_hidden(texts.warns_hidden);
        watch.seen.clone_from(&read.files);
        read.problems()
            .since(&texts.problems())
            .into_result("the texts read again have problems the texts before did not:\n")?;
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(read);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

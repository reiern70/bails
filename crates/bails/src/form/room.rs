//! The room the uploaded files Bails keeps may take at once, across requests (#307): the bytes of every file of its file
//! fields and of resources' multipart bodies kept with [`Files::Kept`](crate::multipart::Files::Kept), in memory and on
//! disk, counted as they come against an optional limit of the application's, and one of each session's.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

use crate::SessionKey;

/// How often, at most, a refusal for want of room is logged.
const LOG_EVERY: Duration = Duration::from_secs(60);

/// What the files Bails keeps take now of the room the application gives them (#307), as
/// [`App::upload_room`](crate::App::upload_room) reads it: a copy, taken without waiting for any request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UploadRoom {
    kept: u64,
    limit: Option<u64>,
    per_session: Option<u64>,
    sessions: usize,
    refused: u64,
}

impl UploadRoom {
    /// The bytes of the files kept now, in memory and on disk, of the requests that are being handled.
    pub fn kept(&self) -> u64 {
        self.kept
    }

    /// The most bytes kept at once, [`AppBuilder::upload_room`](crate::AppBuilder::upload_room); `None` when only each
    /// session has a limit.
    pub fn limit(&self) -> Option<u64> {
        self.limit
    }

    /// The most bytes a session keeps at once,
    /// [`AppBuilder::upload_room_per_session`](crate::AppBuilder::upload_room_per_session); `None` when sessions have no
    /// limit of their own.
    pub fn per_session(&self) -> Option<u64> {
        self.per_session
    }

    /// How many sessions keep files now, the requests without a session counting as one; 0 when sessions have no limit
    /// of their own, as they are not counted then.
    pub fn sessions(&self) -> usize {
        self.sessions
    }

    /// How many files, and resources' bodies, were refused for want of room since the application started.
    pub fn refused(&self) -> u64 {
        self.refused
    }
}

/// The room of the files Bails keeps (#307): the bytes they take now, all and each session's, the requests without one
/// as one, against their limits. Each count is changed in a step that holds no lock across an `.await`: the bytes of
/// all in an atomic, those of the sessions, when they have a limit, under a lock held for the change alone.
pub(crate) struct Room {
    limit: u64,
    per_session: Option<u64>,
    kept: AtomicU64,
    sessions: Mutex<HashMap<Option<SessionKey>, u64>>,
    refused: AtomicU64,
    /// When the room was made, from which [`next_log`](Self::next_log) counts.
    made: Instant,
    /// When, in seconds after [`made`](Self::made), a refusal is logged again, and the refusals logged so far.
    next_log: AtomicU64,
    logged: AtomicU64,
}

impl Room {
    /// A room of `limit` bytes in all, none for no limit, and `per_session` each session.
    pub(crate) fn new(limit: Option<u64>, per_session: Option<u64>) -> Self {
        Self {
            limit: limit.unwrap_or(u64::MAX),
            per_session,
            kept: AtomicU64::new(0),
            sessions: Mutex::new(HashMap::new()),
            refused: AtomicU64::new(0),
            made: Instant::now(),
            next_log: AtomicU64::new(0),
            logged: AtomicU64::new(0),
        }
    }

    /// What the files take now.
    pub(crate) fn snapshot(&self) -> UploadRoom {
        let sessions = if self.per_session.is_some() {
            self.sessions().len()
        } else {
            0
        };
        UploadRoom {
            kept: self.kept.load(Ordering::SeqCst),
            limit: (self.limit != u64::MAX).then_some(self.limit),
            per_session: self.per_session,
            sessions,
            refused: self.refused.load(Ordering::SeqCst),
        }
    }

    /// A reservation of no bytes yet, for the files of `bucket`'s request: its session's key, `None` without one.
    pub(crate) fn reserve(self: &Arc<Self>, bucket: Option<&SessionKey>) -> Reservation {
        Reservation {
            room: Some(Arc::clone(self)),
            bucket: bucket.cloned(),
            bytes: 0,
        }
    }

    /// Whether `bytes` more fit now, of `bucket`'s and of all.
    pub(crate) fn fits(&self, bucket: Option<&SessionKey>, bytes: u64) -> bool {
        let all = self
            .kept
            .load(Ordering::SeqCst)
            .checked_add(bytes)
            .is_some_and(|kept| kept <= self.limit);
        let own = self.per_session.is_none_or(|share| {
            let held = self.sessions().get(&bucket.cloned()).copied().unwrap_or_default();
            held.checked_add(bytes).is_some_and(|held| held <= share)
        });
        all && own
    }

    /// Takes `bytes` more for `bucket`, when they fit of its own and of all; else takes nothing.
    fn take(&self, bucket: &Option<SessionKey>, bytes: u64) -> bool {
        let Some(share) = self.per_session else {
            return self.take_of_all(bytes);
        };
        // The session's bytes and all change together, under the lock, so a refusal of all leaves the session's as
        // they were.
        let mut sessions = self.sessions();
        let held = sessions.get(bucket).copied().unwrap_or_default();
        let Some(more) = held.checked_add(bytes).filter(|more| *more <= share) else {
            return false;
        };
        if !self.take_of_all(bytes) {
            return false;
        }
        match sessions.get_mut(bucket) {
            Some(held) => *held = more,
            None => {
                sessions.insert(bucket.clone(), more);
            }
        }
        true
    }

    fn take_of_all(&self, bytes: u64) -> bool {
        let mut kept = self.kept.load(Ordering::SeqCst);
        loop {
            let Some(more) = kept.checked_add(bytes).filter(|more| *more <= self.limit) else {
                return false;
            };
            match self
                .kept
                .compare_exchange_weak(kept, more, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return true,
                Err(now) => kept = now,
            }
        }
    }

    /// Gives back `bytes` that `bucket` took.
    fn give_back(&self, bucket: &Option<SessionKey>, bytes: u64) {
        if bytes == 0 {
            return;
        }
        if self.per_session.is_some() {
            let mut sessions = self.sessions();
            if let Some(held) = sessions.get_mut(bucket) {
                *held = held.saturating_sub(bytes);
                if *held == 0 {
                    sessions.remove(bucket);
                }
            }
        }
        // Each reservation gives back what it took, once: never more than is kept.
        self.kept.fetch_sub(bytes, Ordering::SeqCst);
    }

    /// Counts a file, or a resource's body, refused for want of room, and logs it, at most once a minute with the
    /// refusals since: the numbers of the room alone, never a name, a session or a path.
    pub(crate) fn refused(&self) {
        let refused = self.refused.fetch_add(1, Ordering::SeqCst) + 1;
        let now = self.made.elapsed().as_secs();
        let next = self.next_log.load(Ordering::SeqCst);
        if now < next
            || self
                .next_log
                .compare_exchange(next, now + LOG_EVERY.as_secs(), Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
        {
            return;
        }
        let since = refused - self.logged.swap(refused, Ordering::SeqCst);
        let limit = (self.limit != u64::MAX).then_some(self.limit);
        tracing::warn!(
            refused = since,
            kept = self.kept.load(Ordering::SeqCst),
            limit,
            per_session = self.per_session,
            "uploaded files were refused: no room is left for them now (AppBuilder::upload_room)"
        );
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<Option<SessionKey>, u64>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The room a file kept takes, from its first bytes until it is gone (#307): it grows as the bytes come, before they
/// are kept, and gives it all back when it drops, with the file's bytes, however that happens: its request ended, it
/// was refused, its body broke off, its request's future was dropped as its client went away, it was
/// [persisted](crate::UploadedFile::persist), or a panic unwound. It keeps the key of the session it was taken for, so
/// it gives back to that session even if the session has a new id since.
pub(crate) struct Reservation {
    /// The room, when the application has one.
    room: Option<Arc<Room>>,
    bucket: Option<SessionKey>,
    bytes: u64,
}

/// No room left for the bytes of a file.
#[derive(Debug)]
pub(crate) struct NoRoom;

impl Reservation {
    /// A reservation that counts nothing, for an application without a room.
    pub(crate) fn unbounded() -> Self {
        Self {
            room: None,
            bucket: None,
            bytes: 0,
        }
    }

    /// Takes `bytes` more; when they do not fit, takes nothing, counts the refusal, and fails.
    pub(crate) fn grow(&mut self, bytes: u64) -> Result<(), NoRoom> {
        let Some(room) = &self.room else {
            return Ok(());
        };
        if bytes == 0 {
            return Ok(());
        }
        if room.take(&self.bucket, bytes) {
            self.bytes += bytes;
            Ok(())
        } else {
            room.refused();
            Err(NoRoom)
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some(room) = &self.room {
            room.give_back(&self.bucket, std::mem::take(&mut self.bytes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> SessionKey {
        SessionKey::new(name.to_owned())
    }

    #[test]
    fn a_reservation_grows_within_the_limit_and_gives_it_all_back_when_it_drops() {
        let room = Arc::new(Room::new(Some(100), None));
        let mut first = room.reserve(None);
        let mut second = room.reserve(Some(&key("a")));
        first.grow(60).unwrap();
        second.grow(40).unwrap();
        assert_eq!(room.snapshot().kept(), 100);
        assert!(second.grow(1).is_err(), "past the limit");
        assert_eq!(room.snapshot().kept(), 100, "a refusal takes nothing");
        assert_eq!(room.snapshot().refused(), 1);

        drop(first);
        assert_eq!(room.snapshot().kept(), 40);
        second.grow(60).unwrap();
        drop(second);
        assert_eq!(room.snapshot().kept(), 0);
    }

    #[test]
    fn a_session_keeps_its_share_and_others_get_the_rest() {
        let room = Arc::new(Room::new(Some(100), Some(60)));
        let mut ana = room.reserve(Some(&key("ana")));
        let mut ana_again = room.reserve(Some(&key("ana")));
        let mut bea = room.reserve(Some(&key("bea")));
        let mut nobody = room.reserve(None);
        ana.grow(50).unwrap();
        assert!(
            ana_again.grow(11).is_err(),
            "past ana's share, her two requests together"
        );
        ana_again.grow(10).unwrap();
        assert!(!room.fits(Some(&key("ana")), 1));
        assert!(room.fits(Some(&key("bea")), 40));
        bea.grow(30).unwrap();
        // All is full before nobody's share: 90 of 100 kept.
        assert!(nobody.grow(11).is_err());
        assert_eq!(
            room.snapshot().kept(),
            90,
            "a refusal of all leaves the session's bytes as they were"
        );
        nobody.grow(10).unwrap();
        let snapshot = room.snapshot();
        assert_eq!((snapshot.kept(), snapshot.sessions(), snapshot.refused()), (100, 3, 2));

        drop((ana, ana_again));
        let snapshot = room.snapshot();
        assert_eq!(
            (snapshot.kept(), snapshot.sessions()),
            (40, 2),
            "a session that keeps nothing is not counted"
        );
        drop((bea, nobody));
        assert_eq!((room.snapshot().kept(), room.snapshot().sessions()), (0, 0));
    }

    #[test]
    fn a_share_alone_bounds_each_session_and_not_all() {
        let room = Arc::new(Room::new(None, Some(10)));
        let mut many: Vec<_> = (0..20).map(|n| room.reserve(Some(&key(&n.to_string())))).collect();
        for reservation in &mut many {
            reservation.grow(10).unwrap();
        }
        assert_eq!(room.snapshot().kept(), 200);
        assert_eq!(room.snapshot().limit(), None);
        drop(many);
        assert_eq!(room.snapshot().kept(), 0);
    }

    #[test]
    fn an_unbounded_reservation_counts_nothing() {
        let mut reservation = Reservation::unbounded();
        reservation.grow(u64::MAX).unwrap();
        reservation.grow(u64::MAX).unwrap();
    }

    #[test]
    fn a_reservation_gives_back_to_the_session_it_was_taken_for() {
        let room = Arc::new(Room::new(None, Some(10)));
        let mut reservation = room.reserve(Some(&key("before")));
        reservation.grow(10).unwrap();
        // Whatever the session is called later, the reservation names the one it took for.
        drop(reservation);
        assert_eq!(room.snapshot().sessions(), 0);
        assert!(room.fits(Some(&key("before")), 10));
    }
}

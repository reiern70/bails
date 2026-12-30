//! Values kept by session, in the order they expire (#1009).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Bound;

use crate::clock::Instant;
use crate::state::SessionId;

/// The part of the sessions a store keeps, one in so many, that the blank ones have for themselves: past it, they go
/// first. A request without a session makes a blank one, and a login one that is not, so whoever only sends requests
/// takes the places of others who did the same, not of the users who signed in.
const BLANK_SHARE: usize = 4;

/// A map by session that finds what expires first without walking the rest.
#[derive(Debug)]
pub(super) struct ByExpiry<V> {
    entries: HashMap<SessionId, Entry<V>>,
    /// The session of each entry, by its place.
    order: BTreeMap<Place, SessionId>,
    /// The places of those that are blank.
    blank: BTreeSet<Place>,
    inserted: u64,
}

/// When an entry expires, then its number, so those that expire together stay apart.
type Place = (Instant, u64);

#[derive(Debug)]
struct Entry<V> {
    value: V,
    place: Place,
}

impl<V> Default for ByExpiry<V> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            order: BTreeMap::new(),
            blank: BTreeSet::new(),
            inserted: 0,
        }
    }
}

impl<V> ByExpiry<V> {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// How many have not expired: it walks those that have.
    pub(super) fn live(&self, now: Instant) -> usize {
        self.len() - self.order.range(..=(now, u64::MAX)).count()
    }

    /// Those that have not expired.
    pub(super) fn living(&self, now: Instant) -> Vec<SessionId> {
        let after = (Bound::Excluded((now, u64::MAX)), Bound::Unbounded);
        self.order.range(after).map(|(_, id)| id.clone()).collect()
    }

    pub(super) fn get(&self, id: &SessionId) -> Option<(&V, Instant)> {
        self.entries.get(id).map(|entry| (&entry.value, entry.place.0))
    }

    /// Keeps `value` for `id`, in place of the one it had; `blank` when its session holds nothing of the application's.
    pub(super) fn insert(&mut self, id: SessionId, value: V, expires: Instant, blank: bool) {
        self.inserted += 1;
        let place = (expires, self.inserted);
        if let Some(replaced) = self.entries.insert(id.clone(), Entry { value, place }) {
            self.order.remove(&replaced.place);
            self.blank.remove(&replaced.place);
        }
        self.order.insert(place, id);
        if blank {
            self.blank.insert(place);
        }
    }

    pub(super) fn remove(&mut self, id: &SessionId) -> Option<(V, Instant)> {
        let entry = self.entries.remove(id)?;
        self.order.remove(&entry.place);
        self.blank.remove(&entry.place);
        Some((entry.value, entry.place.0))
    }

    /// The one to let go so that `limit` are left, `but` aside: the one that expires first, of the blank ones while they
    /// are more than their share, else of all.
    pub(super) fn first(&self, limit: usize, but: Option<&SessionId>) -> Option<&SessionId> {
        let share = (limit / BLANK_SHARE).max(1);
        let blank = self.blank.iter().filter_map(|place| self.order.get(place));
        blank
            .take(if self.blank.len() > share { usize::MAX } else { 0 })
            .chain(self.order.values())
            .find(|id| Some(*id) != but)
    }

    /// Up to `limit` of those that expired, the first to expire first.
    pub(super) fn expired(&self, now: Instant, limit: usize) -> Vec<SessionId> {
        self.order
            .range(..=(now, u64::MAX))
            .take(limit)
            .map(|(_, id)| id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_order_follows_what_is_inserted_replaced_and_removed() {
        let now = Instant::now();
        let at = |seconds| now + Duration::from_secs(seconds);
        let ids: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
        let mut kept = ByExpiry::default();
        for (id, expires) in ids.iter().zip([3, 1, 1, 2]) {
            kept.insert(id.clone(), expires, at(expires), false);
        }

        assert_eq!(kept.first(4, None), Some(&ids[1]));
        assert_eq!(kept.first(4, Some(&ids[1])), Some(&ids[2]), "both expire together");
        assert!(kept.expired(now, usize::MAX).is_empty());
        assert!(kept.expired(at(1), usize::MAX) == ids[1..3]);
        assert!(kept.expired(at(3), 1) == ids[1..2]);
        assert_eq!(kept.live(at(1)), 2);

        kept.insert(ids[1].clone(), 4, at(4), false);
        assert_eq!(kept.remove(&ids[2]), Some((1, at(1))));
        assert_eq!(kept.remove(&ids[2]), None);

        assert_eq!(kept.get(&ids[1]), Some((&4, at(4))));
        assert_eq!(kept.len(), 3);
        assert_eq!(kept.order.len(), 3, "no place outlives its entry");
        assert!(kept.expired(at(4), usize::MAX) == [ids[3].clone(), ids[0].clone(), ids[1].clone()]);
    }

    #[test]
    fn the_blank_ones_go_first_while_they_are_more_than_their_share() {
        let now = Instant::now();
        let at = |seconds| now + Duration::from_secs(seconds);
        let ids: Vec<SessionId> = (0..4).map(|_| SessionId::generate()).collect();
        let mut kept = ByExpiry::default();
        for (n, blank) in [false, true, true, false].into_iter().enumerate() {
            kept.insert(ids[n].clone(), (), at(n as u64), blank);
        }

        assert_eq!(kept.first(4, None), Some(&ids[1]), "two blank ones, whose share is one");
        assert_eq!(kept.first(4, Some(&ids[1])), Some(&ids[2]));
        assert_eq!(kept.first(8, None), Some(&ids[0]), "their share is two");

        kept.insert(ids[1].clone(), (), at(1), false);
        assert_eq!(kept.first(4, None), Some(&ids[0]), "it is blank no longer");
        kept.remove(&ids[2]);
        assert!(kept.blank.is_empty(), "no place outlives its entry");
    }
}

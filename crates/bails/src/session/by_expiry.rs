//! Values kept by session, in the order they expire (#1009).

use std::collections::{BTreeMap, HashMap};

use crate::clock::Instant;
use crate::state::SessionId;

/// A map by session that finds what expires first without walking the rest.
#[derive(Debug)]
pub(super) struct ByExpiry<V> {
    entries: HashMap<SessionId, Entry<V>>,
    /// The session of each entry, by its place.
    order: BTreeMap<Place, SessionId>,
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

    pub(super) fn get(&self, id: &SessionId) -> Option<(&V, Instant)> {
        self.entries.get(id).map(|entry| (&entry.value, entry.place.0))
    }

    /// Keeps `value` for `id`, in place of the one it had.
    pub(super) fn insert(&mut self, id: SessionId, value: V, expires: Instant) {
        self.inserted += 1;
        let place = (expires, self.inserted);
        if let Some(replaced) = self.entries.insert(id.clone(), Entry { value, place }) {
            self.order.remove(&replaced.place);
        }
        self.order.insert(place, id);
    }

    pub(super) fn remove(&mut self, id: &SessionId) -> Option<(V, Instant)> {
        let entry = self.entries.remove(id)?;
        self.order.remove(&entry.place);
        Some((entry.value, entry.place.0))
    }

    /// The one that expires first, `but` aside.
    pub(super) fn first(&self, but: Option<&SessionId>) -> Option<&SessionId> {
        self.order.values().find(|id| Some(*id) != but)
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
            kept.insert(id.clone(), expires, at(expires));
        }

        assert_eq!(kept.first(None), Some(&ids[1]));
        assert_eq!(kept.first(Some(&ids[1])), Some(&ids[2]), "both expire together");
        assert!(kept.expired(now, usize::MAX).is_empty());
        assert!(kept.expired(at(1), usize::MAX) == ids[1..3]);
        assert!(kept.expired(at(3), 1) == ids[1..2]);
        assert_eq!(kept.live(at(1)), 2);

        kept.insert(ids[1].clone(), 4, at(4));
        assert_eq!(kept.remove(&ids[2]), Some((1, at(1))));
        assert_eq!(kept.remove(&ids[2]), None);

        assert_eq!(kept.get(&ids[1]), Some((&4, at(4))));
        assert_eq!(kept.len(), 3);
        assert_eq!(kept.order.len(), 3, "no place outlives its entry");
        assert!(kept.expired(at(4), usize::MAX) == [ids[3].clone(), ids[0].clone(), ids[1].clone()]);
    }
}

//! The sessions a backing keeps on disk: the bytes each takes, and which was written longest ago.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The sessions by name, each with what its backing knows of it, `T`.
#[derive(Debug)]
pub(super) struct Sessions<T> {
    slots: HashMap<String, Slot<T>>,
    /// The sessions by when they were last written, oldest first.
    used: BTreeMap<u64, String>,
    total: u64,
    clock: u64,
}

#[derive(Debug)]
struct Slot<T> {
    session: Arc<Mutex<T>>,
    bytes: u64,
    used: u64,
}

impl<T> Default for Sessions<T> {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
            used: BTreeMap::new(),
            total: 0,
            clock: 0,
        }
    }
}

impl<T> Sessions<T> {
    /// The bytes of all.
    pub(super) fn total(&self) -> u64 {
        self.total
    }

    pub(super) fn get(&self, name: &str) -> Option<Arc<Mutex<T>>> {
        self.slots.get(name).map(|slot| Arc::clone(&slot.session))
    }

    /// The session `name`, made with `make` when there is none.
    pub(super) fn get_or_add(&mut self, name: &str, make: impl FnOnce() -> T) -> Arc<Mutex<T>> {
        self.get(name).unwrap_or_else(|| self.add(name.to_owned(), make(), 0))
    }

    /// Adds the session `name` of `bytes` bytes, as the one written last.
    pub(super) fn add(&mut self, name: String, session: T, bytes: u64) -> Arc<Mutex<T>> {
        let session = Arc::new(Mutex::new(session));
        self.clock += 1;
        self.total = self.total.saturating_add(bytes);
        self.used.insert(self.clock, name.clone());
        self.slots.insert(
            name,
            Slot {
                session: Arc::clone(&session),
                bytes,
                used: self.clock,
            },
        );
        session
    }

    /// Counts `session` as of `bytes` bytes and written last: gives the bytes of all.
    pub(super) fn wrote(&mut self, name: &str, session: &Arc<Mutex<T>>, bytes: u64) -> u64 {
        self.resize(name, session, bytes);
        if let Some(slot) = self.slots.get_mut(name)
            && Arc::ptr_eq(&slot.session, session)
        {
            self.clock += 1;
            let name = self.used.remove(&slot.used).unwrap_or_else(|| name.to_owned());
            slot.used = self.clock;
            self.used.insert(self.clock, name);
        }
        self.total
    }

    /// Counts `session` as of `bytes` bytes.
    pub(super) fn resize(&mut self, name: &str, session: &Arc<Mutex<T>>, bytes: u64) {
        if let Some(slot) = self.slots.get_mut(name)
            && Arc::ptr_eq(&slot.session, session)
        {
            self.total = self.total.saturating_sub(slot.bytes).saturating_add(bytes);
            slot.bytes = bytes;
        }
    }

    pub(super) fn forget(&mut self, name: &str, session: &Arc<Mutex<T>>) {
        if self
            .slots
            .get(name)
            .is_some_and(|slot| Arc::ptr_eq(&slot.session, session))
        {
            let slot = self.slots.remove(name).expect("the slot was just found");
            self.used.remove(&slot.used);
            self.total = self.total.saturating_sub(slot.bytes);
        }
    }

    /// The session written longest ago, but `newest`.
    pub(super) fn oldest(&self, newest: &str) -> Option<(String, Arc<Mutex<T>>)> {
        let name = self.used.values().find(|name| *name != newest)?;
        Some((name.clone(), self.get(name)?))
    }

    pub(super) fn all(&self) -> Vec<(String, Arc<Mutex<T>>)> {
        self.slots
            .iter()
            .map(|(name, slot)| (name.clone(), Arc::clone(&slot.session)))
            .collect()
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

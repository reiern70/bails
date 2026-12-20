//! A backing that encrypts what another one keeps (#1144).

use std::fmt;

use bytes::Bytes;

use super::sealed::{SealingKey, check_keys};
use super::{Backing, Found, InstanceId, Record, SessionId, StateKey};
use crate::{BoxFuture, Result};

/// Encrypts the states another [`Backing`] keeps (#1144), as a [`FileBacking`](super::FileBacking)'s or a
/// [`SessionFileBacking`](super::SessionFileBacking)'s, so whoever reads the disk or its backup reads none of them.
///
/// Each is encrypted with ChaCha20-Poly1305 and a key of its session's, and opens only as the version of the page it
/// was written for. The first key encrypts and every key opens, as a [`SealedStore`](super::SealedStore)'s: a version
/// whose key is gone, that was changed, or that was written without encryption, has expired. What else a backing
/// writes stays as it is: the numbers of the pages and of their versions, when they expire, the renders spent, and the
/// ids of the browser tabs.
///
/// Give it the application's secret, and those before it:
///
/// ```no_run
/// use bails::App;
/// use bails::state::{BackedStore, EncryptedBacking, FileBacking, SealingKey};
///
/// # fn example(secret: [u8; 32], previous: [u8; 32]) -> std::io::Result<()> {
/// let keys = vec![SealingKey::new(2, secret), SealingKey::new(1, previous)];
/// let pages = EncryptedBacking::new(FileBacking::open("/var/lib/shop/pages")?, keys);
/// let app = App::builder()
///     .secret(secret)
///     .previous_secrets([previous])
///     .store(BackedStore::new(pages));
/// # Ok(())
/// # }
/// ```
pub struct EncryptedBacking<B> {
    backing: B,
    keys: Vec<SealingKey>,
}

impl<B> EncryptedBacking<B> {
    /// `backing`, with its states encrypted with the first of `keys`.
    ///
    /// # Panics
    ///
    /// When `keys` is empty or two keys share an id.
    pub fn new(backing: B, keys: Vec<SealingKey>) -> Self {
        check_keys(&keys);
        Self { backing, keys }
    }

    /// The backing that keeps the states.
    pub fn backing(&self) -> &B {
        &self.backing
    }

    /// The state `sealed` for `key`, `None` when it does not open.
    fn open(&self, key: &StateKey, sealed: &[u8]) -> Option<Bytes> {
        let state = SealingKey::open_at_rest(
            &self.keys,
            key.session.as_str(),
            &place(key.instance, key.version),
            sealed,
        );
        if state.is_none() {
            tracing::debug!("a version of a page does not open with the keys of its backing, so it has expired");
        }
        state.map(Bytes::from)
    }
}

impl<B: fmt::Debug> fmt::Debug for EncryptedBacking<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncryptedBacking")
            .field("backing", &self.backing)
            .field("keys", &self.keys)
            .finish()
    }
}

/// What binds a state to its version.
fn place(instance: InstanceId, version: u32) -> Vec<u8> {
    let mut place = b"page".to_vec();
    place.extend_from_slice(&instance.0.to_le_bytes());
    place.extend_from_slice(&version.to_le_bytes());
    place
}

impl<B: Backing> Backing for EncryptedBacking<B> {
    fn write(&self, mut record: Record) -> BoxFuture<'_, Result<()>> {
        let key = &record.key;
        record.state = self.keys[0]
            .seal_at_rest(key.session.as_str(), &place(key.instance, key.version), &record.state)
            .into();
        self.backing.write(record)
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        Box::pin(async move {
            let mut found = self.backing.read(key).await?;
            found.version = found.version.and_then(|mut version| {
                version.state = self.open(key, &version.state)?;
                Some(version)
            });
            Ok(found)
        })
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.backing.forget(key)
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.backing.remove_session(session)
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        self.backing.clean_up()
    }

    fn lists_pages(&self) -> bool {
        self.backing.lists_pages()
    }

    fn pages<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<Vec<Record>>> {
        Box::pin(async move {
            let mut records = self.backing.pages(session).await?;
            records.retain_mut(|record| match self.open(&record.key, &record.state) {
                Some(state) => {
                    record.state = state;
                    true
                }
                None => false,
            });
            Ok(records)
        })
    }
}

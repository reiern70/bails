//! Page trees kept in memory between requests (#767).

use std::any::Any;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Mutex, PoisonError};

use crate::state::StateKey;
use crate::{Component, DataPage, Loaded};

/// Where a page's requests get its tree and data (#767): built anew, or kept in memory as a soft cache.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageHost {
    /// The tree built anew for each request.
    #[default]
    Stateless,
    /// The tree kept in memory between requests, as a cache.
    Kept,
}

/// The data and the tree of a kept version of a page `P`.
pub(crate) struct KeptTree<P: DataPage> {
    pub(crate) data: P::Data,
    pub(crate) root: Box<dyn Component<Loaded<P::State, P::Data>>>,
}

/// Kept trees by version, sharded, least recently kept forgotten first; a request takes its tree out, so none is shared.
pub(crate) struct KeptTrees {
    shards: Box<[Mutex<Shard>]>,
    per_shard: usize,
    hasher: RandomState,
}

#[derive(Default)]
struct Shard {
    trees: HashMap<StateKey, (u64, Box<dyn Any + Send + Sync>)>,
    tick: u64,
}

impl KeptTrees {
    const SHARDS: usize = 16;

    /// Room for about `limit` trees; none for 0.
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            shards: (0..Self::SHARDS).map(|_| Mutex::default()).collect(),
            per_shard: limit.div_ceil(Self::SHARDS),
            hasher: RandomState::new(),
        }
    }

    fn shard(&self, key: &StateKey) -> &Mutex<Shard> {
        let at = self.hasher.hash_one(key) as usize % self.shards.len();
        &self.shards[at]
    }

    /// Keeps the tree of the version `key`, in place of one kept for it before.
    pub(crate) fn put<P: DataPage>(&self, key: StateKey, tree: KeptTree<P>) {
        if self.per_shard == 0 {
            return;
        }
        let mut shard = self.shard(&key).lock().unwrap_or_else(PoisonError::into_inner);
        shard.tick += 1;
        let tick = shard.tick;
        shard.trees.insert(key, (tick, Box::new(tree)));
        if shard.trees.len() > self.per_shard
            && let Some(oldest) = shard
                .trees
                .iter()
                .min_by_key(|(_, (tick, _))| *tick)
                .map(|(key, _)| key.clone())
        {
            shard.trees.remove(&oldest);
        }
    }

    /// Takes the tree of the version `key` out, when one is kept.
    pub(crate) fn take<P: DataPage>(&self, key: &StateKey) -> Option<KeptTree<P>> {
        let (_, tree) = self
            .shard(key)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .trees
            .remove(key)?;
        tree.downcast::<KeptTree<P>>().ok().map(|tree| *tree)
    }

    /// How many trees are kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| shard.lock().unwrap_or_else(PoisonError::into_inner).trees.len())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{InstanceId, SessionId};
    use crate::{Label, PageContext, Result};

    struct One;
    struct Other;

    macro_rules! page {
        ($page:ident) => {
            impl DataPage for $page {
                type Params = ();
                type State = ();
                type Data = u32;

                async fn init(_: (), _: &PageContext<'_>) -> Result<()> {
                    Ok(())
                }

                async fn load(_: &(), _: &PageContext<'_>) -> Result<u32> {
                    Ok(0)
                }

                fn build(_: &Loaded<(), u32>) -> Box<dyn Component<Loaded<(), u32>>> {
                    Box::new(Label::new(|page: &Loaded<(), u32>| *page.data()))
                }
            }
        };
    }
    page!(One);
    page!(Other);

    fn key(version: u32) -> StateKey {
        StateKey {
            session: SessionId::generate(),
            instance: InstanceId::generate(),
            version,
            tab: None,
        }
    }

    fn tree<P: DataPage<State = (), Data = u32>>(data: u32) -> KeptTree<P> {
        KeptTree {
            data,
            root: P::build(&Loaded::new((), data)),
        }
    }

    #[test]
    fn a_tree_kept_is_taken_once() {
        let trees = KeptTrees::new(10);
        let key = key(1);
        trees.put::<One>(key.clone(), tree(7));

        assert_eq!(trees.take::<One>(&key).map(|tree| tree.data), Some(7));
        assert!(trees.take::<One>(&key).is_none());
    }

    #[test]
    fn a_tree_of_another_page_or_version_is_not_found() {
        let trees = KeptTrees::new(10);
        let key = key(1);
        trees.put::<One>(key.clone(), tree(7));

        assert!(
            trees
                .take::<One>(&StateKey {
                    version: 2,
                    ..key.clone()
                })
                .is_none()
        );
        assert!(trees.take::<Other>(&key).is_none());
    }

    #[test]
    fn past_the_limit_the_least_recently_kept_trees_go() {
        let trees = KeptTrees::new(KeptTrees::SHARDS);
        let keys: Vec<StateKey> = (0..200).map(key).collect();
        for (at, key) in keys.iter().enumerate() {
            trees.put::<One>(key.clone(), tree(at as u32));
        }

        assert!(trees.len() <= KeptTrees::SHARDS);
        assert!(trees.take::<One>(&keys[199]).is_some());
        assert!(trees.take::<One>(&keys[0]).is_none());
    }

    #[test]
    fn no_room_keeps_nothing() {
        let trees = KeptTrees::new(0);
        trees.put::<One>(key(1), tree(7));

        assert_eq!(trees.len(), 0);
    }
}

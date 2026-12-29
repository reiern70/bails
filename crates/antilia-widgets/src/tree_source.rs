//! The nodes of a tree or a tree grid loaded for the request it renders in, as rows of a database (#1887): a
//! [`TreeSource`] loads the roots and the children of a branch, and [`LoadedTree`] gives them to a
//! [`Tree`](crate::Tree) or a [`TreeGrid`](crate::TreeGrid), which loads those of its open branches alone, before it
//! renders and before it handles an event, on any page.
//!
//! ```
//! use antilia_widgets::{LoadedTree, Tree, TreeSource, TreeState};
//! use bails::{PageContext, Result, lens};
//! use serde::Serialize;
//!
//! #[derive(Clone, Serialize)]
//! struct Folder {
//!     id: u64,
//!     name: String,
//!     folders: u64,
//! }
//!
//! /// The folders of a user.
//! #[derive(Clone, PartialEq, Eq, Hash)]
//! struct Folders {
//!     owner: u64,
//! }
//!
//! # struct Db;
//! # impl Db { async fn folders(&self, _owner: u64, _parent: Option<u64>) -> Result<Vec<Folder>> { Ok(vec![]) } }
//! # fn db<'r>(_: &PageContext<'r>) -> &'r Db { &Db }
//! impl TreeSource for Folders {
//!     type Node = Folder;
//!
//!     async fn roots(&self, cx: &PageContext<'_>) -> Result<Vec<Folder>> {
//!         let mut roots = db(cx).folders(self.owner, None).await?;
//!         if let Some(mine) = roots.first_mut() {
//!             mine.name = cx.text("my-files")?;
//!         }
//!         Ok(roots)
//!     }
//!
//!     async fn children(&self, folder: &Folder, cx: &PageContext<'_>) -> Result<Vec<Folder>> {
//!         db(cx).folders(self.owner, Some(folder.id)).await
//!     }
//!
//!     fn has_children(folder: &Folder) -> bool {
//!         folder.folders > 0
//!     }
//!
//!     fn key(folder: &Folder) -> String {
//!         folder.id.to_string()
//!     }
//! }
//!
//! struct Files {
//!     user: u64,
//!     tree: TreeState,
//! }
//!
//! let tree = Tree::new(
//!     lens!(Files => tree),
//!     LoadedTree::new(|files: &Files| Folders { owner: files.user }),
//! );
//! # let _ = tree;
//! ```

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::future::Future;
use std::hash::Hash;
use std::sync::Arc;

use bails::load::{Load, Loader, Loads};
use bails::{BoxFuture, Error, ErrorKind, Model, PageContext, Result};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde::Serialize;

use crate::tree::{MOST_LEVEL, MOST_NODES};
use crate::tree_grid::TreeProvider;

/// How many branches load their children at once.
const AT_ONCE: usize = 8;

/// Loads the nodes of a tree for a request: see the [module](self). Two sources that are equal load the same nodes,
/// so it holds what they hang on, as the user whose folders they are.
pub trait TreeSource: Clone + Eq + Hash + Send + Sync + 'static {
    /// A node, whose fields the tree's template writes.
    type Node: Serialize + Clone + Send + Sync + 'static;

    /// Loads the roots of the tree.
    fn roots(&self, cx: &PageContext<'_>) -> impl Future<Output = Result<Vec<Self::Node>>> + Send;

    /// Loads the children of `node`, a branch that is open; those of several branches at once.
    fn children(&self, node: &Self::Node, cx: &PageContext<'_>)
    -> impl Future<Output = Result<Vec<Self::Node>>> + Send;

    /// Whether `node` is a branch, which has children, or a leaf: loaded with it, as a count.
    fn has_children(node: &Self::Node) -> bool;

    /// The key of a node, unique in the tree, of at most [`MOST_KEY`](crate::tree::MOST_KEY) bytes.
    fn key(node: &Self::Node) -> String;
}

/// The [`TreeProvider`] of the nodes a [`TreeSource`] loads: see the [module](self).
pub struct LoadedTree<F> {
    source: F,
}

impl<F> LoadedTree<F> {
    /// The nodes of the source that `source` gives for the page's state.
    pub fn new<S, T>(source: F) -> Self
    where
        F: Fn(&S) -> T + Send + Sync,
        T: TreeSource,
    {
        Self { source }
    }
}

impl<F> fmt::Debug for LoadedTree<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedTree").finish_non_exhaustive()
    }
}

impl<S, F, T> TreeProvider<S> for LoadedTree<F>
where
    F: Fn(&S) -> T + Send + Sync,
    T: TreeSource,
{
    type Node = T::Node;

    const LOADS: bool = true;

    fn roots(&self, _state: &S) -> Result<Vec<T::Node>> {
        Err(not_loaded())
    }

    fn children(&self, _state: &S, _node: &T::Node) -> Result<Vec<T::Node>> {
        Err(not_loaded())
    }

    fn has_children(&self, _state: &S, node: &T::Node) -> bool {
        T::has_children(node)
    }

    fn key(&self, node: &T::Node) -> String {
        T::key(node)
    }

    fn loading(&self, state: &S) -> Option<Loading<T::Node>> {
        Some(Loading(Box::new((self.source)(state))))
    }
}

fn not_loaded() -> Error {
    Error::new(ErrorKind::Internal, "the nodes of the tree were not loaded")
}

/// What loads the nodes of a [`LoadedTree`], whatever its source.
pub struct Loading<N>(Box<dyn Source<N>>);

impl<N> fmt::Debug for Loading<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Loading").finish_non_exhaustive()
    }
}

/// The nodes loaded: the roots, and the children of each branch loaded, by its key.
struct Loaded<N> {
    roots: Vec<N>,
    children: HashMap<String, Vec<N>>,
}

/// The nodes loaded, whether or not a node's type tells that it is cloned.
trait Read<N>: Send + Sync {
    fn roots(&self) -> Vec<N>;

    /// Those of the branch `key`: none when they are more than a tree shows.
    fn children(&self, key: &str) -> Vec<N>;
}

impl<N: Clone + Send + Sync> Read<N> for Loaded<N> {
    fn roots(&self) -> Vec<N> {
        self.roots.clone()
    }

    fn children(&self, key: &str) -> Vec<N> {
        self.children.get(key).cloned().unwrap_or_default()
    }
}

trait Source<N>: Send + Sync {
    fn declare(&self, open: &BTreeSet<String>, loads: &mut Loads<'_>);

    fn loaded(&self, open: &BTreeSet<String>) -> Option<Arc<dyn Read<N>>>;

    fn branch<'a>(
        &'a self,
        lineage: &'a [&'a str],
        open: &'a BTreeSet<String>,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Option<Arc<dyn Read<N>>>>>;
}

impl<T: TreeSource> Source<T::Node> for T {
    fn declare(&self, open: &BTreeSet<String>, loads: &mut Loads<'_>) {
        loads.load(&Shown(self.clone()), open);
    }

    fn loaded(&self, open: &BTreeSet<String>) -> Option<Arc<dyn Read<T::Node>>> {
        Load::new(Shown(self.clone()), |loaded: &Arc<Loaded<T::Node>>| {
            Some(Arc::clone(loaded) as Arc<dyn Read<T::Node>>)
        })
        .get(open)
    }

    fn branch<'a>(
        &'a self,
        lineage: &'a [&'a str],
        open: &'a BTreeSet<String>,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Option<Arc<dyn Read<T::Node>>>>> {
        Box::pin(async move {
            let mut loaded = Loaded {
                roots: self.roots(cx).await?,
                children: HashMap::new(),
            };
            let mut nodes = &loaded.roots;
            for (n, key) in lineage.iter().enumerate() {
                let Some(node) = nodes.iter().find(|node| T::key(node) == *key && T::has_children(node)) else {
                    return Ok(None);
                };
                let children = self.children(node, cx).await?;
                if n + 1 == lineage.len() {
                    // Those open below it, but itself, which is loaded.
                    let level = children.clone();
                    loaded.children.insert((*key).to_owned(), children);
                    below(self, level, lineage.len() + 1, open, &mut loaded.children, cx).await?;
                    break;
                }
                nodes = loaded
                    .children
                    .entry((*key).to_owned())
                    .insert_entry(children)
                    .into_mut();
            }
            Ok(Some(Arc::new(loaded) as Arc<dyn Read<T::Node>>))
        })
    }
}

/// Loads what a tree shows of a source, by the branches open.
#[derive(Clone)]
struct Shown<T>(T);

impl<T: TreeSource> Loader<BTreeSet<String>> for Shown<T> {
    type Key = (T, BTreeSet<String>);
    type Value = Arc<Loaded<T::Node>>;

    fn key(&self, open: &BTreeSet<String>) -> Self::Key {
        (self.0.clone(), open.clone())
    }

    async fn load(&self, (source, open): &Self::Key, cx: &PageContext<'_>) -> Result<Self::Value> {
        let roots = source.roots(cx).await?;
        let mut children = HashMap::new();
        below(source, roots.clone(), 1, open, &mut children, cx).await?;
        Ok(Arc::new(Loaded { roots, children }))
    }
}

/// Loads into `children` those of the open branches among `nodes`, at `level`, and below them, a level at a time, until
/// they are more than a tree shows.
async fn below<T: TreeSource>(
    source: &T,
    mut nodes: Vec<T::Node>,
    mut level: usize,
    open: &BTreeSet<String>,
    children: &mut HashMap<String, Vec<T::Node>>,
    cx: &PageContext<'_>,
) -> Result<()> {
    let mut count = nodes.len();
    while level < MOST_LEVEL && count < MOST_NODES {
        let mut branches = HashMap::new();
        for node in nodes.into_iter().filter(|node| T::has_children(node)) {
            let key = T::key(&node);
            if open.contains(&key) && !children.contains_key(&key) {
                branches.entry(key).or_insert(node);
            }
        }
        if branches.is_empty() {
            break;
        }
        let loaded: Vec<(String, Vec<T::Node>)> = stream::iter(branches)
            .map(|(key, node)| async move { Ok::<_, Error>((key, source.children(&node, cx).await?)) })
            .buffer_unordered(AT_ONCE)
            .try_collect()
            .await?;
        nodes = loaded.iter().flat_map(|(_, nodes)| nodes).cloned().collect();
        count += nodes.len();
        children.extend(loaded);
        level += 1;
    }
    Ok(())
}

/// Declares what `provider` loads for a tree whose branches `open` are open.
pub(crate) fn declare<S, P: TreeProvider<S>>(
    provider: &P,
    state: &S,
    open: Option<&BTreeSet<String>>,
    loads: &mut Loads<'_>,
) {
    if let Some((loading, open)) = provider.loading(state).zip(open) {
        loading.0.declare(open, loads);
    }
}

/// Where a tree reads its nodes from as it shows them: its provider, or what was loaded for it.
pub(crate) struct Nodes<'a, S, P: TreeProvider<S>> {
    pub(crate) provider: &'a P,
    state: &'a S,
    loaded: Option<Arc<dyn Read<P::Node>>>,
}

impl<'a, S, P: TreeProvider<S>> Nodes<'a, S, P> {
    /// Those of a tree whose branches `open` are open.
    pub(crate) fn shown(provider: &'a P, state: &'a S, open: &BTreeSet<String>) -> Result<Self> {
        let loaded = match provider.loading(state) {
            Some(loading) => Some(loading.0.loaded(open).ok_or_else(not_loaded)?),
            None => None,
        };
        Ok(Self {
            provider,
            state,
            loaded,
        })
    }

    /// Those of the branch whose lineage, root first, is `lineage`, and of the open ones below it; `None` when the
    /// source has no such branch.
    pub(crate) async fn branch(
        provider: &'a P,
        state: &'a S,
        lineage: &[&str],
        open: &BTreeSet<String>,
        cx: &PageContext<'_>,
    ) -> Result<Option<Self>> {
        let loaded = match provider.loading(state) {
            Some(loading) => match loading.0.branch(lineage, open, cx).await? {
                Some(loaded) => Some(loaded),
                None => return Ok(None),
            },
            None => None,
        };
        Ok(Some(Self {
            provider,
            state,
            loaded,
        }))
    }

    pub(crate) fn roots(&self) -> Result<Vec<P::Node>> {
        match &self.loaded {
            Some(loaded) => Ok(loaded.roots()),
            None => self.provider.roots(self.state),
        }
    }

    pub(crate) fn children(&self, node: &P::Node) -> Result<Vec<P::Node>> {
        match &self.loaded {
            Some(loaded) => Ok(loaded.children(&self.provider.key(node))),
            None => self.provider.children(self.state, node),
        }
    }
}

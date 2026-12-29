//! The tree grid of Advanced Widgets (#416), rendered on the server (#229): a tree whose rows have columns, in the
//! markup Advanced Widgets' `tree.css` draws.
//!
//! A [`TreeProvider`] gives the roots of the tree and the children of a node, read as the grid renders: the rows of
//! a branch's children follow its own row once it is open, and only then are they read. A [`TreeGridState`], which
//! the grid reaches through a lens, keeps the branches open, the row selected and the widths of the columns.
//!
//! # Columns
//!
//! The grid's columns are written in its HTML as an [`AntiliaTable`](crate::table::AntiliaTable)'s are, each an
//! element with a `bails:id` of its own whose content is the template of its cells: `{{name}}` is the node's field
//! `name`, escaped, `{{{html}}}` the field as it is, `{{@key}}` the node's key and `{{@level}}` its level, 1 for a
//! root. The first column, or the one [`tree_column`](TreeGrid::tree_column) names, holds the tree: the toggle of a
//! branch, the node's icon and its content.
//!
//! ```html
//! <div bails:id="taxa">
//!   <td bails:id="name">{{name}}</td>
//!   <td bails:id="rank">{{rank}}</td>
//! </div>
//! ```
//!
//! A [`sortable`](Column::sortable) column's header sorts the nodes of each level by its key, up and then down, in the
//! order [`sorted`](TreeGrid::sorted) compares them by; a grid with such a column and no order does not render (#1190).
//!
//! # Rendered on the server or from JSON
//!
//! By default a branch's toggle renders the grid again. A grid made [`json`](TreeGrid::json) is rendered on the server
//! as the page is, then its module opens a branch in the browser, as a [`Tree`](crate::Tree)'s does: it reads the
//! branch's children the first time from the grid's resource [`CHILDREN_RESOURCE`], builds their rows from the columns'
//! templates, filling their fields as text alone, and tells the server what opened or closed with [`EXPANDED_FIELD`],
//! which renders nothing again.
//!
//! # Events
//!
//! A branch's toggle sends the grid's event [`TOGGLE_EVENT`] and a row the event [`SELECT_EVENT`], each with the
//! node's key in [`KEY_FIELD`]; without JavaScript, both are links. An element of a column's template with
//! `data-antilia-tree-action` sends the [`action`](TreeGrid::action) it names. The grid finds the node among the rows
//! it shows, never from the key alone, and refuses a node it does not show, a leaf's toggle, and the selection of a
//! branch unless [`select_branches`](TreeGrid::select_branches) lets it. Its module moves the focus among the rows by
//! the keys of a WAI-ARIA tree grid, and its columns are resized as a table's are.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::sync::Arc;

use bails::ajax::AjaxAttributes;
use bails::asset::Asset;
use bails::data::{Sort, SortOrder};
use bails::load::Loads;
use bails::markup::Node;
use bails::resource::Answer;
use bails::{
    BoxFuture, Child, Component, ComponentPath, EachChild, Error, ErrorKind, Event, EventContext, Head, HtmlWriter,
    Lens, Markup, NamedRef, PageContext, Params, RenderContext, ResourceContext, Result, TrustedHtml, WithChildren,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Icon;
use crate::table::column::write_resizer;
use crate::table::template::fill;
use crate::table::{
    BodyHeight, Column, MIN_WIDTH, MOST_WIDTH, RESERVED_ACTION_PREFIX, RESIZE_COLUMNS_ACTION, Resizing,
};
use crate::tree::{
    ACTION_EVENT, ACTION_FIELD, CHILDREN_RESOURCE, EXPANDED_FIELD, MOST_ACTION, NODES_ATTRIBUTE, NODES_SEGMENT,
    NodeIcon, NodeIcons, NotFoundHandler, Texts, branch_children, decode, hexadecimal, link_event, node_markup,
    nodes_prefix, not_found, owner, write_icon_parts, write_part,
};
use crate::tree_source::{self, Loading, Nodes};
use crate::{assets, modules};

/// The event a branch's toggle sends, with [`KEY_FIELD`].
pub const TOGGLE_EVENT: &str = "toggle";

/// The event a row sends when the user selects it, with [`KEY_FIELD`].
pub const SELECT_EVENT: &str = "select";

/// The event a sortable column's header sends, with the key it sorts by in [`KEY_FIELD`].
pub const SORT_EVENT: &str = "sort";

/// The field of a node's key, or of the key a header sorts by.
pub const KEY_FIELD: &str = "key";

/// The most bytes a node's key has.
pub const MOST_KEY: usize = 200;

/// The most branches a grid keeps open.
pub const MOST_OPEN: usize = 1000;

/// The most rows a grid shows.
pub const MOST_ROWS: usize = 5000;

/// The deepest level a grid shows.
pub const MOST_LEVEL: usize = 64;

/// The attribute of a grid's element, which its module finds it by.
const GRID_ATTRIBUTE: &str = "data-antilia-tree-grid";

/// The attribute of a grid's height, `240px`, `100%` or `80vh`, which its module sets.
const HEIGHT_ATTRIBUTE: &str = "data-antilia-height";

/// The head of a grid of a height, which its vertical scroll bar runs below.
const HEAD_SELECTOR: &str = ":scope > table > thead";

/// The attribute of a table whose columns the columns' module resizes.
const COLUMNS_ATTRIBUTE: &str = "data-antilia-columns";

/// The class of the cells of the column holding the tree.
const TREE_CELL: &str = "antilia-tree-grid-tree-cell";

/// The grid's style sheet, `tree_grid.css`, this crate's own: the indent of each level without JavaScript and its
/// links, drawn as Advanced Widgets' tree draws its rows.
pub(crate) static TREE_GRID_CSS: Asset = Asset::new(
    "widgets/tree-grid.css",
    "text/css; charset=utf-8",
    include_bytes!("tree_grid.css"),
);

/// What a [`TreeGrid`] or a [`Tree`](crate::Tree) shows, read for the page's state `S` as it renders and as it handles
/// an event: nodes at hand. Those of a database are a [`TreeSource`](crate::TreeSource)'s, which a
/// [`LoadedTree`](crate::LoadedTree) loads (#1887).
///
/// A node named in the user's language asks the request for its text, `current::request()` of
/// [`bails::current`].
pub trait TreeProvider<S>: Send + Sync {
    /// A node, whose fields its columns' templates write.
    type Node: Serialize;

    /// The roots of the tree.
    fn roots(&self, state: &S) -> Result<Vec<Self::Node>>;

    /// The children of a branch, read once it is open.
    fn children(&self, state: &S, node: &Self::Node) -> Result<Vec<Self::Node>>;

    /// Whether a node is a branch, which has children, or a leaf.
    fn has_children(&self, state: &S, node: &Self::Node) -> bool;

    /// The key of a node, unique in the tree, of at most [`MOST_KEY`] bytes.
    fn key(&self, node: &Self::Node) -> String;

    /// Whether its nodes are [loaded](Self::loading) for the request; for [`LoadedTree`](crate::LoadedTree) alone.
    #[doc(hidden)]
    const LOADS: bool = false;

    /// What loads its nodes for the request, in place of [`roots`](Self::roots) and [`children`](Self::children).
    #[doc(hidden)]
    fn loading(&self, state: &S) -> Option<Loading<Self::Node>> {
        let _ = state;
        None
    }
}

/// What a [`TreeGrid`] keeps in the page's state: the branches open, the row selected, the widths of the columns the
/// user resized, by their ids, and the sort.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeGridState {
    #[serde(default)]
    expanded: BTreeSet<String>,
    #[serde(default)]
    selected: Option<String>,
    #[serde(default)]
    widths: BTreeMap<String, u32>,
    #[serde(default)]
    sort: Option<Sort>,
}

impl TreeGridState {
    /// A state whose branches `keys` are open.
    pub fn expanded<K: Into<String>>(keys: impl IntoIterator<Item = K>) -> Self {
        Self {
            expanded: keys.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Whether the branch `key` is open.
    pub fn is_expanded(&self, key: &str) -> bool {
        self.expanded.contains(key)
    }

    /// Opens the branch `key`.
    pub fn expand(&mut self, key: impl Into<String>) {
        self.expanded.insert(key.into());
    }

    /// Closes the branch `key`.
    pub fn collapse(&mut self, key: &str) {
        self.expanded.remove(key);
    }

    /// The key of the row selected.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// Selects the row `key`, or none.
    pub fn select(&mut self, key: Option<String>) {
        self.selected = key;
    }

    /// The widths the user gave the columns, in pixels, by their ids.
    pub fn widths(&self) -> &BTreeMap<String, u32> {
        &self.widths
    }

    /// The order of the nodes of each level; `None` for the provider's own.
    pub fn sort(&self) -> Option<&Sort> {
        self.sort.as_ref()
    }

    /// Sorts the nodes of each level by `sort`, or leaves them in the provider's own order.
    pub fn set_sort(&mut self, sort: Option<Sort>) {
        self.sort = sort;
    }

    /// Sorts the nodes as a click on the header of the column sorted by `key` does: up, or the other way when they are
    /// sorted by `key` already.
    pub fn sort_by(&mut self, key: &str) {
        self.sort = Some(Sort::toggled(self.sort.as_ref(), key));
    }
}

/// The icons of a tree's rows: the toggle of a branch, which turns as it opens, a branch closed and open, and a leaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeIcons {
    /// The toggle of a branch.
    pub toggle: Icon,
    /// A branch closed.
    pub folder: Icon,
    /// A branch open.
    pub folder_open: Icon,
    /// A leaf.
    pub leaf: Icon,
}

macro_rules! tree_svg {
    ($width:literal, $($path:literal),+) => {
        Icon::svg(concat!(
            r#"<svg viewBox="0 0 24 24" width="1em" height="1em" aria-hidden="true" focusable="false" fill="none" "#,
            r#"stroke="currentColor" stroke-width=""#, $width, r#"" stroke-linecap="round" stroke-linejoin="round">"#,
            $($path,)+
            "</svg>"
        ))
    };
}

impl TreeIcons {
    /// The icons Advanced Widgets' trees have of their own.
    pub const BUILT_IN: Self = Self {
        toggle: tree_svg!("2.5", r#"<path d="M9 6l6 6-6 6"/>"#),
        folder: tree_svg!(
            "2",
            r#"<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z"/>"#
        ),
        folder_open: tree_svg!(
            "2",
            r#"<path d="M3 17.5v-11A1.5 1.5 0 0 1 4.5 5H9l2 2.5h7A1.5 1.5 0 0 1 19.5 9v1.5"/>"#,
            r#"<path d="M3 17.5l2.6-6.1A1.5 1.5 0 0 1 7 10.5h13.2a1 1 0 0 1 .9 1.4l-2.6 6.2a1.5 1.5 0 0 1-1.4.9H4.5A1.5 1.5 0 0 1 3 17.5z"/>"#
        ),
        leaf: tree_svg!(
            "2",
            r#"<path d="M6 3h8l4 4v13a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z"/>"#,
            r#"<path d="M14 3v4h4M8.5 12h7M8.5 16h7"/>"#
        ),
    };
}

impl Default for TreeIcons {
    fn default() -> Self {
        Self::BUILT_IN
    }
}

type NodeHandler<S, N> = Arc<dyn Fn(&mut S, &N, &mut EventContext<'_>) + Send + Sync>;

type Actions<S, N> = Vec<(Cow<'static, str>, NodeHandler<S, N>)>;

/// Compares two nodes by a key.
type Compare<N> = Box<dyn Fn(&N, &N, &str) -> Ordering + Send + Sync>;

/// Renders the row of `key` of the [`TreeGrid`] `grid`, named by its [`Handle`](bails::Handle) (#1377) or its path,
/// again, alone, as its provider gives it now: after its fields changed. When its children changed, add the grid
/// itself.
pub fn update_node(cx: &mut EventContext<'_>, grid: &(impl NamedRef + ?Sized), key: &str) {
    crate::tree::update_row(cx, grid, key);
}

/// Whether the event sent to `target` needs the nodes of the [`TreeGrid`] at `path` before its handler runs, for the
/// [`load_for_event`](bails::DataPage::load_for_event) of a page whose data holds them (#1678): not for a sort or the
/// columns' widths, which such a page answers with no nodes.
pub fn needs_nodes(path: &str, target: &ComponentPath, cx: &PageContext<'_>) -> bool {
    let Some(event) = cx.event().filter(|_| target.as_str() == path) else {
        return true;
    };
    let name = event.name();
    let sorts = name
        .strip_prefix(SORT_EVENT)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'));
    !(sorts || (name == ACTION_EVENT && event.form().get(ACTION_FIELD) == Some(RESIZE_COLUMNS_ACTION)))
}

/// The tree grid: see the [module](self).
pub struct TreeGrid<S, P: TreeProvider<S>, L, C = ()> {
    state: L,
    provider: P,
    columns: C,
    tree_column: Option<Cow<'static, str>>,
    label: Option<Cow<'static, str>>,
    select_branches: bool,
    open_on_select: bool,
    json: bool,
    height: Option<BodyHeight>,
    resizing: Option<Resizing>,
    icons: Box<dyn Fn(&S) -> TreeIcons + Send + Sync>,
    node_icon: Option<Box<NodeIcon<S, P::Node>>>,
    on_select: Option<NodeHandler<S, P::Node>>,
    actions: Actions<S, P::Node>,
    compare: Option<Compare<P::Node>>,
    not_found: Option<Box<NotFoundHandler<S>>>,
}

impl<S, P: TreeProvider<S>, L: Lens<S, Target = TreeGridState>> TreeGrid<S, P, L> {
    /// A grid of the nodes `provider` gives, which keeps what it shows in the [`TreeGridState`] `state` reaches.
    pub fn new(state: L, provider: P) -> Self {
        Self {
            state,
            provider,
            columns: (),
            tree_column: None,
            label: None,
            select_branches: false,
            open_on_select: false,
            json: false,
            height: None,
            resizing: Some(Resizing::Fit),
            icons: Box::new(|_| TreeIcons::BUILT_IN),
            node_icon: None,
            on_select: None,
            actions: Vec::new(),
            compare: None,
            not_found: None,
        }
    }
}

impl<S, P: TreeProvider<S>, L: Lens<S, Target = TreeGridState>, C: EachChild<Column<P::Node>>> TreeGrid<S, P, L, C> {
    /// The same grid with the columns of its HTML, the struct the `#[template]` macro writes for its element, whose
    /// fields are [`Column`]s of its nodes.
    pub fn columns<D>(self, columns: D) -> TreeGrid<S, P, L, D> {
        TreeGrid {
            state: self.state,
            provider: self.provider,
            columns,
            tree_column: self.tree_column,
            label: self.label,
            select_branches: self.select_branches,
            open_on_select: self.open_on_select,
            json: self.json,
            height: self.height,
            resizing: self.resizing,
            icons: self.icons,
            node_icon: self.node_icon,
            on_select: self.on_select,
            actions: self.actions,
            compare: self.compare,
            not_found: self.not_found,
        }
    }

    /// The column at `id` in the grid's HTML.
    fn column(&self, id: &str) -> Option<&Column<P::Node>> {
        let mut found = None;
        self.columns.each_child(&mut |own, column| {
            if own == id {
                found = Some(column);
            }
        });
        found
    }

    /// The same grid, whose tree is in its column `id` rather than its first.
    pub fn tree_column(mut self, id: impl Into<Cow<'static, str>>) -> Self {
        self.tree_column = Some(id.into());
        self
    }

    /// The same grid, labelled by its text `key` for assistive technologies.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The same grid, whose branches are selected too, not its leaves alone.
    pub fn select_branches(mut self) -> Self {
        self.select_branches = true;
        self
    }

    /// The same grid, which opens a branch as the user selects it.
    pub fn open_on_select(mut self) -> Self {
        self.open_on_select = true;
        self
    }

    /// The same grid, whose branches open in the browser, their children loaded as JSON the first time (#1024).
    pub fn json(mut self) -> Self {
        self.json = true;
        self
    }

    /// The same grid, `pixels` high, whose rows scroll under its head, in Advanced Widgets' scroll bars.
    pub fn height(self, pixels: u32) -> Self {
        self.height_of(BodyHeight::Pixels(
            u16::try_from(pixels.min(MOST_WIDTH)).unwrap_or(u16::MAX),
        ))
    }

    /// The same grid, `height` high, in pixels or hundredths of its parent's or the window's height, whose rows
    /// scroll under its head, in Advanced Widgets' scroll bars.
    pub fn height_of(mut self, height: BodyHeight) -> Self {
        self.height = Some(height);
        self
    }

    /// The same grid, whose columns the user resizes as `resizing` says, [`Resizing::Fit`] by default, or not for
    /// `None` (#787).
    pub fn resizable(mut self, resizing: Option<Resizing>) -> Self {
        self.resizing = resizing;
        self
    }

    /// The same grid with the icons `icons` gives for the state.
    pub fn icons(mut self, icons: impl Fn(&S) -> TreeIcons + Send + Sync + 'static) -> Self {
        self.icons = Box::new(icons);
        self
    }

    /// The same grid, whose nodes have the icon `icon` gives for the state, the node, whether it is a leaf and whether
    /// it is a branch open, or, for `None`, the grid's own ([`icons`](Self::icons)). A branch the browser opens keeps
    /// of an SVG the shapes and what draws them alone.
    pub fn node_icon(
        mut self,
        icon: impl Fn(&S, &P::Node, bool, bool) -> Option<Icon> + Send + Sync + 'static,
    ) -> Self {
        self.node_icon = Some(Box::new(icon));
        self
    }

    fn icons_of<'a>(&'a self, state: &'a S) -> NodeIcons<'a, S, P::Node> {
        NodeIcons {
            own: (self.icons)(state),
            node: self.node_icon.as_deref(),
            state,
            json: self.json,
        }
    }

    /// The same grid, which runs `handler` with the node the user selected, once the state keeps it.
    pub fn on_select(
        mut self,
        handler: impl Fn(&mut S, &P::Node, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_select = Some(Arc::new(handler));
        self
    }

    /// The same grid, which runs `handler` with the node whose element `data-antilia-tree-action="<name>"` the user
    /// clicked, in place of the action `name` it had.
    ///
    /// # Panics
    ///
    /// If `name` is empty, longer than [`MOST_ACTION`] bytes, or starts with [`RESERVED_ACTION_PREFIX`].
    pub fn action(
        mut self,
        name: impl Into<Cow<'static, str>>,
        handler: impl Fn(&mut S, &P::Node, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        let name = name.into();
        assert!(
            !name.is_empty() && name.len() <= MOST_ACTION && !name.starts_with(RESERVED_ACTION_PREFIX),
            "`{name}` cannot be the name of a tree grid's action: it is empty, too long, or the grid's own"
        );
        self.actions.retain(|(own, _)| *own != name);
        self.actions.push((name, Arc::new(handler)));
        self
    }

    /// The same grid, which runs `handler` with the action, [`SELECT_EVENT`] or [`TOGGLE_EVENT`] for the grid's own,
    /// and the key when the user acts on a node the grid no longer shows, then renders again.
    pub fn on_not_found(
        mut self,
        handler: impl Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.not_found = Some(Box::new(handler));
        self
    }

    /// The same grid, whose sortable columns sort the nodes of each level as `compare` orders two of them by a column's
    /// key ([`Column::sortable`]), from the smallest up; equal ones stay in the provider's order.
    pub fn sorted(mut self, compare: impl Fn(&P::Node, &P::Node, &str) -> Ordering + Send + Sync + 'static) -> Self {
        self.compare = Some(Box::new(compare));
        self
    }

    /// Whether one of the grid's columns sorts its nodes by `key`.
    fn sorts_by(&self, key: &str) -> bool {
        let mut sorts = false;
        self.columns
            .each_child(&mut |_, column| sorts |= column.sort() == Some(key));
        sorts
    }

    /// The sort the state keeps, when one of the grid's columns sorts by its key.
    fn sort_of<'g>(&self, grid: &'g TreeGridState) -> Option<&'g Sort> {
        grid.sort.as_ref().filter(|sort| self.sorts_by(&sort.key))
    }

    /// Puts the nodes of one parent in the grid's order.
    fn order(&self, grid: &TreeGridState, nodes: &mut [P::Node]) {
        if let (Some(compare), Some(sort)) = (&self.compare, self.sort_of(grid)) {
            nodes.sort_by(|a, b| {
                let order = compare(a, b, &sort.key);
                match sort.order {
                    SortOrder::Ascending => order,
                    SortOrder::Descending => order.reverse(),
                }
            });
        }
    }

    fn grid<'s>(&self, state: &'s S) -> Result<&'s TreeGridState> {
        self.state
            .get(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree grid is not there"))
    }

    /// The rows the grid shows: each root and, after each branch open, its children's.
    fn rows(&self, state: &S, grid: &TreeGridState) -> Result<Vec<Row<P::Node>>> {
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let nodes = Nodes::shown(&self.provider, state, &grid.expanded)?;
        self.walk(&nodes, state, grid, nodes.roots()?, 1, &mut seen, &mut rows)?;
        Ok(rows)
    }

    /// Declares what its provider loads for it.
    fn declare(&self, state: &S, loads: &mut Loads<'_>) {
        let open = self.state.get(state).map(|grid| &grid.expanded);
        tree_source::declare(&self.provider, state, open, loads);
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        read: &Nodes<'_, S, P>,
        state: &S,
        grid: &TreeGridState,
        mut nodes: Vec<P::Node>,
        level: usize,
        seen: &mut HashSet<String>,
        rows: &mut Vec<Row<P::Node>>,
    ) -> Result<()> {
        self.order(grid, &mut nodes);
        for node in nodes {
            if rows.len() >= MOST_ROWS {
                break;
            }
            let key = self.provider.key(&node);
            if key.len() > MOST_KEY || !seen.insert(key.clone()) {
                continue;
            }
            let branch = self.provider.has_children(state, &node);
            let expanded = branch && level < MOST_LEVEL && grid.expanded.contains(&key);
            let children = if expanded { read.children(&node)? } else { Vec::new() };
            rows.push(Row {
                node,
                key,
                level,
                branch,
                expanded,
            });
            if expanded {
                self.walk(read, state, grid, children, level + 1, seen, rows)?;
            }
        }
        Ok(())
    }

    fn is_selectable(&self, row: &Row<P::Node>) -> bool {
        self.select_branches || !row.branch
    }

    /// The columns of the grid's HTML, in its order: their ids, templates and classes.
    fn cells<'m>(&'m self, markup: &'m Markup, cx: &RenderContext<'_>) -> Result<Vec<Cell<'m, P::Node>>> {
        let mut cells = Vec::new();
        for node in markup.body() {
            let child = match node {
                Node::Child(child) => *child,
                Node::Text(text) if text.trim().is_empty() => continue,
                _ => {
                    return Err(Error::new(
                        ErrorKind::Internal,
                        format!(
                            "the HTML of the tree grid at {} holds something else than its columns, elements with a \
                             `bails:id`",
                            markup.location()
                        ),
                    ));
                }
            };
            let column = self.column(child.id()).ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the tree grid has no column `{}`, which its HTML has at {}",
                        child.id(),
                        child.location()
                    ),
                )
            })?;
            if let (Some(key), None) = (column.sort(), &self.compare) {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the tree grid's column `{}`, at {}, sorts by `{key}`, but the grid has no order: give it one \
                         with `TreeGrid::sorted`",
                        child.id(),
                        child.location()
                    ),
                ));
            }
            cells.push(Cell {
                id: child.id(),
                column,
                template: crate::table::template(child, cx)?,
                css_class: child.element().and_then(|element| element.attribute("class")),
                tree: false,
            });
        }
        let tree = match &self.tree_column {
            Some(id) => cells.iter().position(|cell| cell.id == id).ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!(
                        "the HTML of the tree grid at {} has no column `{id}` for its tree",
                        markup.location()
                    ),
                )
            })?,
            None if cells.is_empty() => {
                return Err(Error::new(
                    ErrorKind::Internal,
                    format!("the HTML of the tree grid at {} has no columns", markup.location()),
                ));
            }
            None => 0,
        };
        cells[tree].tree = true;
        Ok(cells)
    }

    fn write_head(
        &self,
        id: &str,
        cells: &[Cell<'_, P::Node>],
        grid: &TreeGridState,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let resize = match self.resizing {
            Some(_) => Some(cx.text("antilia-table-resize-column")?),
            None => None,
        };
        let headers = cells
            .iter()
            .map(|cell| cx.text(cell.column.header_key(cell.id)))
            .collect::<Result<Vec<_>>>()?;
        let enabled = cx.is_enabled();
        let links: Vec<_> = cells
            .iter()
            .map(|cell| {
                let key = cell.column.sort().filter(|_| enabled)?;
                Some(cx.link_url(&link_event(SORT_EVENT, key)))
            })
            .collect();
        let sort = self.sort_of(grid);
        let out = cx.out();
        if self.resizing.is_some() && cells.iter().any(|cell| grid.widths.contains_key(cell.id)) {
            out.markup("<colgroup class=\"ant-data-table-colgroup\">");
            for cell in cells {
                out.markup("<col");
                if let Some(width) = grid.widths.get(cell.id) {
                    out.attribute("data-dt-width", &format!("{width}px"));
                }
                out.markup(">");
            }
            out.markup("</colgroup>");
        }
        out.markup("<thead><tr class=\"ant-data-table-headers\">");
        let last = cells.len() - 1;
        for (index, ((cell, header), link)) in cells.iter().zip(headers).zip(links).enumerate() {
            out.markup("<th scope=\"col\"");
            write_class(out, cell);
            out.attribute("data-dt-column-id", cell.id);
            match cell.column.sort() {
                Some(key) => {
                    let order = sort.filter(|sort| sort.key == key).map(|sort| sort.order);
                    write_sort_link(
                        out,
                        &format!("{id}-sort-{}", cell.id),
                        key,
                        order,
                        link.as_deref(),
                        &header,
                    );
                }
                None => {
                    out.markup(">");
                    out.text(&header);
                }
            }
            if let Some(label) = &resize
                && (self.resizing == Some(Resizing::Stretch) || index < last)
                && cell.column.is_resizable()
            {
                write_resizer(out, label);
            }
            out.markup("</th>");
        }
        out.markup("</tr></thead>");
        Ok(())
    }

    /// Writes a row, whose links send their events to the grid at `path`: into `markup` when it renders alone.
    #[allow(clippy::too_many_arguments)]
    fn write_row(
        &self,
        row: &Row<P::Node>,
        cells: &[Cell<'_, P::Node>],
        grid: &TreeGridState,
        icons: &NodeIcons<'_, S, P::Node>,
        texts: &Texts,
        focused: bool,
        path: &ComponentPath,
        markup: Option<&Markup>,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let data = serde_json::to_value(&row.node)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("a node of the tree grid: {error}")))?;
        let meta = json!({ "key": row.key, "level": row.level });
        let enabled = cx.is_enabled();
        let selectable = self.is_selectable(row);
        let selected = selectable && grid.selected.as_deref() == Some(row.key.as_str());
        let toggle = (enabled && row.branch).then(|| cx.link_url_at(path, &link_event(TOGGLE_EVENT, &row.key)));
        let select = (enabled && selectable).then(|| cx.link_url_at(path, &link_event(SELECT_EVENT, &row.key)));
        let mut class = String::from("antilia-tree-item antilia-tree-grid-row");
        if !row.branch {
            class.push_str(" antilia-tree-item--leaf");
        }
        if selected {
            class.push_str(" antilia-tree-item--selected");
        }
        let level = row.level.to_string();
        let mut attributes = vec![
            ("class", class.as_str()),
            ("role", "row"),
            ("data-key", row.key.as_str()),
            ("aria-level", level.as_str()),
        ];
        if row.branch {
            attributes.push(("aria-expanded", if row.expanded { "true" } else { "false" }));
        }
        if selectable {
            attributes.push(("aria-selected", if selected { "true" } else { "false" }));
        }
        attributes.push(("tabindex", if focused { "0" } else { "-1" }));
        if let Some(markup) = markup {
            for (name, value) in attributes {
                cx.set_attribute(name, value);
            }
            cx.open_tag(markup);
        } else {
            let out = cx.out();
            out.markup("<tr");
            for (name, value) in attributes {
                out.attribute(name, value);
            }
            out.attribute("id", &(nodes_prefix(path.as_str()) + &hexadecimal(&row.key)));
            out.markup(">");
        }
        let out = cx.out();
        for cell in cells {
            out.markup("<td role=\"gridcell\"");
            write_class(out, cell);
            out.markup(">");
            let content = TrustedHtml::trust(fill(&cell.template, &data, &meta));
            if cell.tree {
                write_tree_cell(out, row, icons, texts, toggle.as_deref(), select.as_deref(), &content);
            } else {
                out.trusted(&content);
            }
            out.markup("</td>");
        }
        match markup {
            Some(markup) => cx.close_tag(markup),
            None => out.markup("</tr>"),
        }
        Ok(())
    }

    /// The template of a row, its cells unfilled, which a JSON grid's module builds the rows from.
    fn write_row_part(&self, cells: &[Cell<'_, P::Node>], out: &mut HtmlWriter) {
        write_part(out, "row", |out| {
            out.markup("<tr>");
            for cell in cells {
                out.markup("<td role=\"gridcell\"");
                write_class(out, cell);
                out.markup(">");
                let content = TrustedHtml::trust(cell.template.clone());
                if cell.tree {
                    out.markup(
                        "<div class=\"antilia-tree-row\"><span class=\"antilia-tree-toggle\" aria-hidden=\"true\"></span>\
                         <span class=\"antilia-tree-icon\" aria-hidden=\"true\"></span><span class=\"antilia-tree-content\">",
                    );
                    out.trusted(&content);
                    out.markup("</span></div>");
                } else {
                    out.trusted(&content);
                }
                out.markup("</td>");
            }
            out.markup("</tr>");
        });
    }

    /// The row of `key`, when the grid shows it.
    fn shown(&self, key: &str, state: &S) -> Result<Option<Row<P::Node>>> {
        let grid = self.grid(state)?;
        Ok(self.rows(state, grid)?.into_iter().find(|row| row.key == key))
    }

    /// Runs a node's action, or keeps the columns' widths, which the same event sends.
    fn act(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let action = cx.param::<String>(ACTION_FIELD)?.unwrap_or_default();
        if action == RESIZE_COLUMNS_ACTION {
            return self.resize(state, cx);
        }
        let (_, handler) = self
            .actions
            .iter()
            .find(|(own, _)| *own == action)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tree grid has no such action"))?;
        let key = cx
            .param::<String>(KEY_FIELD)?
            .filter(|key| !key.is_empty() && key.len() <= MOST_KEY)
            .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tree grid has no such key"))?;
        match self.shown(&key, state)? {
            Some(row) => handler(state, &row.node, cx),
            None => not_found(self.not_found.as_deref(), &action, &key, state, cx),
        }
        Ok(())
    }

    fn handle(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let (name, key) = requested(event, cx)?;
        if name == ACTION_EVENT {
            return self.act(state, cx);
        }
        if name == SORT_EVENT {
            return self.sort(&key, state, cx);
        }
        if key.is_empty() || key.len() > MOST_KEY {
            return Err(Error::new(ErrorKind::BadRequest, "the tree grid has no such key"));
        }
        let expanded = match cx.param::<String>(EXPANDED_FIELD)?.as_deref() {
            None => None,
            Some("true") => Some(true),
            Some("false") => Some(false),
            Some(_) => {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "a toggle of the tree grid is open or not",
                ));
            }
        };
        let Some(row) = self.shown(&key, state)? else {
            not_found(self.not_found.as_deref(), name, &key, state, cx);
            return Ok(());
        };
        let grid = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree grid is not there"))?;
        if name == TOGGLE_EVENT || (self.open_on_select && row.branch) {
            if !row.branch {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "a leaf of the tree grid has no toggle",
                ));
            }
            let open = name != TOGGLE_EVENT || expanded.unwrap_or(!row.expanded);
            if !open {
                grid.expanded.remove(&key);
            } else if !grid.expanded.contains(&key) {
                if grid.expanded.len() >= MOST_OPEN {
                    return Err(Error::new(
                        ErrorKind::BadRequest,
                        "the tree grid has too many branches open",
                    ));
                }
                grid.expanded.insert(key.clone());
            }
        }
        if name == SELECT_EVENT {
            if !self.is_selectable(&row) {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "the tree grid does not select its branches",
                ));
            }
            grid.selected = Some(key);
        }
        cx.keep_page();
        if !self.json {
            cx.add_self();
        }
        if name == SELECT_EVENT
            && let Some(handler) = &self.on_select
        {
            handler(state, &row.node, cx);
        }
        Ok(())
    }

    /// Sorts the nodes by `key`, a sortable column's, and refuses any other.
    fn sort(&self, key: &str, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if !self.sorts_by(key) {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the tree grid has no column that sorts by this key",
            ));
        }
        self.state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree grid is not there"))?
            .sort_by(key);
        cx.keep_page();
        cx.add_self();
        Ok(())
    }

    fn resize(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let refused = || Error::new(ErrorKind::BadRequest, "the tree grid has no such widths of columns");
        if self.resizing.is_none() {
            return Err(refused());
        }
        let value = cx.param::<String>("value")?.unwrap_or_default();
        let mut widths = BTreeMap::new();
        for pair in value.split(',').filter(|pair| !pair.is_empty()) {
            let (id, pixels) = pair.split_once(':').ok_or_else(refused)?;
            if self.column(id).is_none() {
                return Err(refused());
            }
            let pixels = pixels
                .parse::<u32>()
                .ok()
                .filter(|pixels| (1..=MOST_WIDTH).contains(pixels))
                .ok_or_else(refused)?;
            widths.insert(id.to_owned(), pixels);
        }
        let grid = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree grid is not there"))?;
        grid.widths.extend(widths);
        cx.keep_page();
        Ok(())
    }
}

/// The rows of a grid, each at its key.
struct Rows<'a, S, P: TreeProvider<S>, L, C> {
    grid: &'a TreeGrid<S, P, L, C>,
    /// The grid's own markup, whose children are its columns.
    markup: &'a Markup,
}

impl<S, P, L, C> Component<S> for Rows<'_, S, P, L, C>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeGridState>,
    C: EachChild<Column<P::Node>> + Send + Sync,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        !P::LOADS
    }

    fn is_loadless(&self) -> bool {
        !P::LOADS
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Err(Error::new(
            ErrorKind::Internal,
            "the rows of a tree grid render with it",
        ))
    }

    fn child<'b>(&'b self, _markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let row = RowOf {
            grid: self.grid,
            markup: self.markup,
            key: decode(id)?,
        };
        Some(Child::owned(Box::new(row), node_markup("row")))
    }
}

/// A row of a grid, at `<grid>:nodes:<key>`, rendered alone.
struct RowOf<'a, S, P: TreeProvider<S>, L, C> {
    grid: &'a TreeGrid<S, P, L, C>,
    markup: &'a Markup,
    key: String,
}

impl<S, P, L, C> Component<S> for RowOf<'_, S, P, L, C>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeGridState>,
    C: EachChild<Column<P::Node>> + Send + Sync,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        !P::LOADS
    }

    fn is_loadless(&self) -> bool {
        !P::LOADS
    }

    fn loaders(&self, state: &S, loads: &mut Loads<'_>) {
        self.grid.declare(state, loads);
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some(row) = self.grid.shown(&self.key, state)? else {
            // Without its level the module takes it out; focusable until then, so the focus moves on from it.
            cx.set_attribute("data-key", &self.key);
            cx.set_attribute("tabindex", "-1");
            cx.open_tag(markup);
            cx.close_tag(markup);
            return Ok(());
        };
        let cells = self.grid.cells(self.markup, cx)?;
        let grid = self.grid.grid(state)?;
        let icons = self.grid.icons_of(state);
        let texts = Texts::of(cx)?;
        let path = owner(cx.path());
        self.grid
            .write_row(&row, &cells, grid, &icons, &texts, false, &path, Some(markup), cx)
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

/// A row the grid shows.
struct Row<N> {
    node: N,
    key: String,
    level: usize,
    branch: bool,
    expanded: bool,
}

/// A column of the grid's HTML.
struct Cell<'m, N> {
    id: &'m str,
    column: &'m Column<N>,
    template: String,
    css_class: Option<&'static str>,
    tree: bool,
}

fn write_class<N>(out: &mut HtmlWriter, cell: &Cell<'_, N>) {
    let class = match (cell.tree, cell.css_class) {
        (true, Some(class)) => Cow::Owned(format!("{TREE_CELL} {class}")),
        (true, None) => Cow::Borrowed(TREE_CELL),
        (false, Some(class)) => Cow::Borrowed(class),
        (false, None) => return,
    };
    out.attribute("class", &class);
}

/// Writes the rest of a sortable column's `<th>` tag and its link, of the id `id` the focus comes back to.
fn write_sort_link(
    out: &mut HtmlWriter,
    id: &str,
    key: &str,
    order: Option<SortOrder>,
    url: Option<&str>,
    header: &str,
) {
    out.attribute(
        "aria-sort",
        match order {
            Some(SortOrder::Ascending) => "ascending",
            Some(SortOrder::Descending) => "descending",
            None => "none",
        },
    );
    out.markup("><a class=\"antilia-tree-grid-sort\"");
    out.attribute("id", id);
    if let Some(url) = url {
        out.attribute("href", url);
    }
    out.attribute("data-antilia-sort", key);
    out.markup("><span>");
    out.text(header);
    out.markup(
        "</span><span class=\"antilia-tree-grid-sort-arrows\" aria-hidden=\"true\"><span>&#9650;</span>\
         <span>&#9660;</span></span></a>",
    );
}

/// Writes the cell holding the tree: the toggle of a branch, a link without JavaScript, the node's icon and its
/// content, a link that selects it.
fn write_tree_cell<S, N>(
    out: &mut HtmlWriter,
    row: &Row<N>,
    icons: &NodeIcons<'_, S, N>,
    texts: &Texts,
    toggle: Option<&str>,
    select: Option<&str>,
    content: &TrustedHtml,
) {
    out.markup("<div class=\"antilia-tree-row\">");
    match toggle {
        Some(url) => {
            out.markup("<a class=\"antilia-tree-toggle\"");
            out.attribute("href", url);
            out.attribute("aria-label", if row.expanded { &texts.collapse } else { &texts.expand });
            out.markup(">");
            icons.own.toggle.write(out);
            out.markup("</a>");
        }
        None if row.branch => {
            out.markup("<span class=\"antilia-tree-toggle\" aria-hidden=\"true\">");
            icons.own.toggle.write(out);
            out.markup("</span>");
        }
        None => out.markup("<span class=\"antilia-tree-toggle\" aria-hidden=\"true\"></span>"),
    }
    icons.write(out, &row.node, row.branch, row.expanded);
    match select {
        Some(url) => {
            out.markup("<a class=\"antilia-tree-content\"");
            out.attribute("href", url);
            out.markup(">");
            out.trusted(content);
            out.markup("</a>");
        }
        None => {
            out.markup("<span class=\"antilia-tree-content\">");
            out.trusted(content);
            out.markup("</span>");
        }
    }
    out.markup("</div>");
}

/// The event `event` is, toggle, select, sort or an action, and the key it names; an error of kind
/// [`BadRequest`](ErrorKind::BadRequest) for an event the grid does not take.
fn requested(event: &Event, cx: &EventContext<'_>) -> Result<(&'static str, String)> {
    let refused = || {
        Error::new(
            ErrorKind::BadRequest,
            format!("the tree grid takes no `{}` events", event.name()),
        )
    };
    let name = event.name();
    for known in [TOGGLE_EVENT, SELECT_EVENT, SORT_EVENT] {
        if name == known {
            let key = cx
                .param::<String>(KEY_FIELD)?
                .ok_or_else(|| Error::new(ErrorKind::BadRequest, format!("a {known} has no `{KEY_FIELD}`")))?;
            return Ok((known, key));
        }
        if let Some(hex) = name.strip_prefix(known).and_then(|rest| rest.strip_prefix('-')) {
            return Ok((known, decode(hex).ok_or_else(refused)?));
        }
    }
    if name == ACTION_EVENT {
        return Ok((ACTION_EVENT, String::new()));
    }
    Err(refused())
}

impl<S, P, L, C> Component<S> for TreeGrid<S, P, L, C>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeGridState>,
    C: EachChild<Column<P::Node>> + Send + Sync,
{
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        !P::LOADS
    }

    fn is_loadless(&self) -> bool {
        !P::LOADS
    }

    fn loaders(&self, state: &S, loads: &mut Loads<'_>) {
        self.declare(state, loads);
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let id = cx
            .markup_id(markup)
            .filter(|_| markup.element().is_some())
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::Internal,
                    format!("a TreeGrid needs an element of its own, at {}", markup.location()),
                )
            })?;
        let grid = self.grid(state)?;
        let cells = self.cells(markup, cx)?;
        let rows = self.rows(state, grid)?;
        let icons = self.icons_of(state);
        let texts = Texts::of(cx)?;
        let label = self.label.as_deref().map(|key| cx.text(key)).transpose()?;
        let empty = rows.is_empty().then(|| cx.text("antilia-tree-empty")).transpose()?;
        cx.append_attribute("class", "antilia-tree-grid", " ");
        cx.set_attribute(GRID_ATTRIBUTE, "");
        if let Some(height) = self.height {
            cx.append_attribute("class", "antilia-tree--scrolling", " ");
            cx.set_attribute(HEIGHT_ATTRIBUTE, &height.value());
            cx.set_attribute(crate::scrollbar::SCROLLBAR_ATTRIBUTE, "");
            cx.set_attribute(crate::scrollbar::HEADER_ATTRIBUTE, HEAD_SELECTOR);
        }
        if self.json {
            cx.set_attribute("data-antilia-tree-expand", &texts.expand);
            cx.set_attribute("data-antilia-tree-collapse", &texts.collapse);
            if self.open_on_select {
                cx.set_attribute("data-antilia-tree-open-on-select", "");
            }
            if self.select_branches {
                cx.set_attribute("data-antilia-tree-select-branches", "");
            }
            if let Some(selected) = &grid.selected {
                cx.set_attribute("data-antilia-tree-selected", selected);
            }
        }
        if cx.is_enabled() {
            let mut events = vec![TOGGLE_EVENT, SELECT_EVENT];
            if self.resizing.is_some() || !self.actions.is_empty() {
                events.push(ACTION_EVENT);
            }
            if cells.iter().any(|cell| cell.column.sort().is_some()) {
                events.push(SORT_EVENT);
            }
            for event in events {
                let url = cx.event_url(event);
                cx.set_attribute(format!("{}{event}", bails::ajax::EVENT_ATTRIBUTE_PREFIX), &url);
            }
            if self.json {
                let url = crate::input::without_state(&cx.resource_url(CHILDREN_RESOURCE));
                cx.set_attribute("data-antilia-tree-children", &url);
                let prefix = nodes_prefix(cx.path().as_str());
                cx.set_attribute(NODES_ATTRIBUTE, &prefix);
                cx.set_ajax_attributes(TOGGLE_EVENT, AjaxAttributes::new().no_veil());
            }
        }
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<table");
        let mut class = String::from("antilia-tree-grid-grid");
        if self.resizing.is_some() {
            class.push_str(" antilia-resizable-columns");
        }
        out.attribute("class", &class);
        out.markup(" role=\"treegrid\"");
        if let Some(label) = &label {
            out.attribute("aria-label", label);
        }
        if let Some(resizing) = self.resizing {
            out.attribute(COLUMNS_ATTRIBUTE, "");
            out.attribute("data-dt-resize", resizing.name());
            out.attribute("data-dt-min-width", &MIN_WIDTH.to_string());
        }
        out.markup(">");
        self.write_head(&id, &cells, grid, cx)?;
        cx.out().markup("<tbody>");
        let focused = rows
            .iter()
            .position(|row| self.is_selectable(row) && grid.selected.as_deref() == Some(row.key.as_str()))
            .unwrap_or(0);
        let path = cx.path().clone();
        for (index, row) in rows.iter().enumerate() {
            self.write_row(row, &cells, grid, &icons, &texts, index == focused, &path, None, cx)?;
        }
        if let Some(empty) = empty {
            let out = cx.out();
            out.markup("<tr class=\"antilia-tree-grid-empty\"><td");
            out.attribute("colspan", &cells.len().to_string());
            out.markup(">");
            out.text(&empty);
            out.markup("</td></tr>");
        }
        let out = cx.out();
        out.markup("</tbody></table>");
        if self.json {
            self.write_row_part(&cells, out);
            write_icon_parts(out, &icons.own);
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    /// The rows, at `nodes:<key>`.
    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == NODES_SEGMENT).then(|| Child::owned(Box::new(Rows { grid: self, markup }), node_markup("row")))
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(std::future::ready(self.handle(event, state, cx)))
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        params: &'a Params,
        state: &'a mut S,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            if !self.json || name != CHILDREN_RESOURCE {
                return Err(Error::new(
                    ErrorKind::NotFound,
                    format!("the tree grid has no resource `{name}`"),
                ));
            }
            let state = &*state;
            let grid = self.grid(state)?;
            let order = |nodes: &mut [P::Node]| self.order(grid, nodes);
            branch_children(
                &self.provider,
                &grid.expanded,
                params,
                &self.icons_of(state),
                &order,
                cx,
            )
            .await
        })
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::TREE_GRID_JS.url());
        if self.height.is_some() {
            crate::scrollbar::styles(head);
        }
        let mut styles = vec![&assets::THEMES_CSS, &assets::TREE_CSS, &TREE_GRID_CSS];
        if self.resizing.is_some() {
            head.script(modules::COLUMNS_JS.url());
            styles.push(&assets::RESIZABLE_COLUMNS_CSS);
        }
        for style in styles {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, P: TreeProvider<S>, L, C> WithChildren for TreeGrid<S, P, L, C> {
    type Children = C;
}

impl<S, P: TreeProvider<S>, L, C> fmt::Debug for TreeGrid<S, P, L, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TreeGrid")
            .field("tree_column", &self.tree_column)
            .field("select_branches", &self.select_branches)
            .field("json", &self.json)
            .field("height", &self.height)
            .field("resizing", &self.resizing)
            .finish_non_exhaustive()
    }
}

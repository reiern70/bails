//! The tree of Advanced Widgets (#114), in the markup its `tree.css` draws: a WAI-ARIA tree whose nodes a
//! [`TreeProvider`] gives, rendered on the server, or loaded as JSON in the browser the first time a branch opens.
//!
//! The tree's HTML is the template of a node: `{{name}}` is the node's field `name`, escaped, `{{{html}}}` the field
//! as it is, `{{@key}}` the node's key and `{{@level}}` its level, 1 for a root.
//!
//! ```html
//! <div bails:id="taxa">{{name}} <small>{{rank}}</small></div>
//! ```
//!
//! A [`TreeState`], which the tree reaches through a lens, keeps the branches open and the node selected.
//!
//! # Rendered on the server or from JSON
//!
//! By default a branch's toggle sends the tree's event [`TOGGLE_EVENT`] and the tree is rendered again with the
//! branch open or closed. A tree made [`json`](Tree::json) is rendered on the server as the page is, then its module
//! opens a branch in the browser: it reads the branch's children the first time from the tree's resource
//! [`CHILDREN_RESOURCE`], `?r=<path>.children&key=<root>&key=…&key=<branch>`, each key of the branch's lineage, and
//! builds their items from the template, filling its fields as text alone. It tells the server what the user opened
//! or closed by the same toggle, with [`EXPANDED_FIELD`], which renders nothing again.
//!
//! # Several nodes selected
//!
//! In a tree made [`multiple`](Tree::multiple) a click selects one node, a click with Ctrl, or Command, selects one
//! more or leaves it out, and one with Shift selects those from the last clicked to it; on the node focused, Space
//! does as Ctrl's click, and Shift with Space, or with the arrows up and down, as Shift's. Without JavaScript each link
//! selects one more or leaves it out. [`TreeState::selection`] has them all.
//!
//! # Events
//!
//! A node sends [`SELECT_EVENT`] when the user selects it, and [`ACTION_EVENT`] with [`ACTION_FIELD`] when they click
//! an element of its template with `data-antilia-tree-action`; each with the node's key in [`KEY_FIELD`]. Without
//! JavaScript the toggle and the selection are links. The tree finds the node among those it shows, never from the
//! key alone, and refuses a node it does not show, a leaf's toggle, an action it was not given, and the selection of a
//! branch unless [`select_branches`](Tree::select_branches) lets it. Its module moves the focus among the nodes by the
//! keys of a WAI-ARIA tree: Up, Down, Right, Left, Home, End, Enter and Space.
//!
//! In a tree with [`on_move`](Tree::on_move) the user drags a node onto a branch (#1859): the tree sends
//! [`DROP_EVENT`] with the key of the one in [`ID_FIELD`](crate::drag::ID_FIELD) and of the other in [`ONTO_FIELD`].

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::future::ready;
use std::sync::Arc;

use bails::ajax::{AjaxAttributes, EVENT_ATTRIBUTE_PREFIX};
use bails::handle::Address;
use bails::load::Loads;
use bails::resource::Answer;
use bails::{
    BoxFuture, Child, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Head, HtmlWriter, Lens, Markup,
    NamedRef, Params, RenderContext, ResourceContext, Result, TrustedHtml,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::drag::{DRAG_ATTRIBUTE, DROP_ATTRIBUTE, DROP_EVENT, ID_FIELD, ON};
use crate::table::BodyHeight;
use crate::table::template::fill;
use crate::tree_grid::{TreeIcons, TreeProvider};
use crate::tree_source::{self, Nodes as Read};
use crate::{Icon, assets, modules};

/// The event a branch's toggle sends, with [`KEY_FIELD`] and, from a tree made [`json`](Tree::json),
/// [`EXPANDED_FIELD`].
pub const TOGGLE_EVENT: &str = "toggle";

/// The event a node sends when the user selects it, with [`KEY_FIELD`].
pub const SELECT_EVENT: &str = "select";

/// The event of a node's action, with [`KEY_FIELD`] and [`ACTION_FIELD`].
pub const ACTION_EVENT: &str = "action";

/// The field of a node's key.
pub const KEY_FIELD: &str = "key";

/// The field of a toggle that says whether the branch is open now, `true` or `false`.
pub const EXPANDED_FIELD: &str = "expanded";

/// The field of the name of an action.
pub const ACTION_FIELD: &str = "action";

/// The field of a selection in a tree made [`multiple`](Tree::multiple): [`TOGGLE_MODE`] or [`RANGE_MODE`]; without it
/// the node is the only one selected.
pub const MODE_FIELD: &str = "mode";

/// The [`MODE_FIELD`] of a node selected beside the others, or left out.
pub const TOGGLE_MODE: &str = "toggle";

/// The [`MODE_FIELD`] of the nodes selected from the last clicked to this one.
pub const RANGE_MODE: &str = "range";

/// The field of a node dropped that says the key of the branch it was dropped on.
pub const ONTO_FIELD: &str = "onto";

/// The resource of a branch's children, as JSON.
pub const CHILDREN_RESOURCE: &str = "children";

/// The most bytes a node's key has.
pub const MOST_KEY: usize = 200;

/// The most bytes an action's name has.
pub const MOST_ACTION: usize = 64;

/// The most branches a tree keeps open.
pub const MOST_OPEN: usize = 1000;

/// The most nodes a tree shows, or a branch's children read as JSON.
pub const MOST_NODES: usize = 5000;

/// The deepest level a tree shows.
pub const MOST_LEVEL: usize = 64;

/// The highest a tree is, in pixels.
pub const MOST_HEIGHT: u32 = 10_000;

/// The attribute of a tree's element, which its module finds it by.
const TREE_ATTRIBUTE: &str = "data-antilia-tree";

/// The attribute of the URL of a JSON tree's children.
const CHILDREN_ATTRIBUTE: &str = "data-antilia-tree-children";

/// The attribute of a tree whose nodes are selected several at once.
const MULTIPLE_ATTRIBUTE: &str = "data-antilia-tree-multiple";

/// The attribute of the keys of the nodes selected in a JSON tree of several, a JSON array, which its module keeps.
const SELECTION_ATTRIBUTE: &str = "data-antilia-tree-selection";

/// The attribute of the key of the node a range starts from in a JSON tree of several.
const ANCHOR_ATTRIBUTE: &str = "data-antilia-tree-anchor";

/// The attribute of a tree's height, `240px`, `100%` or `80vh`, which its module sets.
const HEIGHT_ATTRIBUTE: &str = "data-antilia-height";

/// The attribute of a tree that opens a branch as it selects it.
const OPEN_ON_SELECT_ATTRIBUTE: &str = "data-antilia-tree-open-on-select";

/// The attribute of a tree whose nodes the user drags onto its branches, for `drag.js`: they go nowhere else.
const DRAG_AREA_ATTRIBUTE: &str = "data-antilia-drag-area";

/// The attribute of a branch nodes are dropped on: its key.
const ONTO_ATTRIBUTE: &str = "data-antilia-onto";

/// The attribute of a JSON tree or tree grid that the ids of its nodes' elements start with.
pub(crate) const NODES_ATTRIBUTE: &str = "data-antilia-tree-nodes";

/// The attribute of the markup of a branch's own icon, closed, on a JSON tree or tree grid.
const ICON_ATTRIBUTE: &str = "data-antilia-tree-icon";

/// The attribute of the markup of its own icon open.
const ICON_OPEN_ATTRIBUTE: &str = "data-antilia-tree-icon-open";

/// The segment of the paths of the nodes of a tree or a tree grid, `<tree>:nodes:<key>`, the key in the hexadecimal
/// digits of its bytes.
pub const NODES_SEGMENT: &str = "nodes";

/// The function of the trees' module that settles a node [`update_node`] rendered again.
const TREE_UPDATED_CALL: &str = "antilia-tree-node-updated";

/// The function of the tree grids' module that does.
const GRID_UPDATED_CALL: &str = "antilia-tree-grid-node-updated";

/// The class of the template of a node, of the icons and of the texts a JSON tree's module builds items from.
const TEMPLATE_CLASS: &str = "antilia-tree-template";

/// The tree's style sheet, `tree.css`, this crate's own: the indent of each level without JavaScript and its links.
pub(crate) static TREE_OWN_CSS: bails::asset::Asset = bails::asset::Asset::new(
    "widgets/tree.css",
    "text/css; charset=utf-8",
    include_bytes!("tree.css"),
);

/// What a [`Tree`] keeps in the page's state: the branches open and the nodes selected.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeState {
    #[serde(default)]
    expanded: BTreeSet<String>,
    #[serde(default)]
    selected: Option<String>,
    /// The other nodes selected, in a tree of several.
    #[serde(default)]
    also: BTreeSet<String>,
    /// The node a range starts from, the last clicked without Shift.
    #[serde(default)]
    anchor: Option<String>,
}

impl TreeState {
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

    /// The key of the node selected; in a tree made [`multiple`](Tree::multiple), of one of them, the last clicked if
    /// it is selected.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The keys of all the nodes selected, in the order of the keys. One stays when its branch closes, and when its
    /// node is gone: what an application does with them checks each.
    pub fn selection(&self) -> impl Iterator<Item = &str> {
        let one = self.selected.as_deref();
        let before = self.also.iter().map(String::as_str).filter(move |key| Some(*key) < one);
        let after = self.also.iter().map(String::as_str).filter(move |key| Some(*key) > one);
        before.chain(one).chain(after)
    }

    /// Whether the node `key` is selected.
    pub fn is_selected(&self, key: &str) -> bool {
        self.selected.as_deref() == Some(key) || self.also.contains(key)
    }

    /// Selects the node `key` alone, or none.
    pub fn select(&mut self, key: Option<String>) {
        self.also.clear();
        self.anchor.clone_from(&key);
        self.selected = key;
    }

    /// Selects the nodes `keys` alone, as a tree made [`multiple`](Tree::multiple) shows them.
    pub fn select_all<K: Into<String>>(&mut self, keys: impl IntoIterator<Item = K>) {
        self.also = keys.into_iter().map(Into::into).collect();
        self.selected = self.also.pop_first();
        self.anchor.clone_from(&self.selected);
    }

    /// Selects the node `key` beside the others, or leaves it out.
    fn toggle(&mut self, key: String) {
        self.anchor = Some(key.clone());
        if self.selected.as_ref() == Some(&key) {
            self.selected = self.also.pop_first();
        } else if !self.also.remove(&key) {
            self.also.extend(self.selected.replace(key));
        }
    }

    /// Selects the nodes `keys` alone, `key` the last of them clicked; the next range starts where this one does.
    fn select_range(&mut self, keys: impl IntoIterator<Item = String>, key: String) {
        self.also = keys.into_iter().collect();
        self.also.remove(&key);
        self.selected = Some(key);
    }
}

/// How a selection changes those there are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    One,
    Toggle,
    Range,
}

type NodeHandler<S, N> = Arc<dyn Fn(&mut S, &N, &mut EventContext<'_>) + Send + Sync>;

/// What runs with the node moved and the branch it was dropped on.
type MoveHandler<S, N> = dyn Fn(&mut S, &N, &N, &mut EventContext<'_>) + Send + Sync;

/// What runs when an event names a node the tree no longer shows, with the event or the action and the key.
pub(crate) type NotFoundHandler<S> = dyn Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync;

type Actions<S, N> = Vec<(Cow<'static, str>, NodeHandler<S, N>)>;

#[bails::template("tree_node.html")]
struct NodeView;

/// The element `id` of `tree_node.html`, which a node renders in alone.
pub(crate) fn node_markup(id: &str) -> &'static Markup {
    <NodeView<(), ()> as bails::Template>::markup()
        .find(id)
        .unwrap_or_else(|| panic!("tree_node.html has no `{id}`"))
}

/// What the ids of the elements of the nodes of the tree at `path` start with.
pub(crate) fn nodes_prefix(path: &str) -> String {
    let separator = ComponentPath::SEPARATOR;
    format!(
        "{}{path}{separator}{NODES_SEGMENT}{separator}",
        ComponentPath::MARKUP_ID_PREFIX
    )
}

/// Renders the node of `key` of the [`Tree`] `tree`, named by its [`Handle`](bails::Handle) (#1377) or its path, again,
/// alone, as its provider gives it now: after its fields changed. When its children changed, add the tree itself.
pub fn update_node(cx: &mut EventContext<'_>, tree: &(impl NamedRef + ?Sized), key: &str) {
    update(cx, tree.to_address(), key, TREE_UPDATED_CALL);
}

/// [`update_node`] of a [`TreeGrid`](crate::TreeGrid).
pub(crate) fn update_row(cx: &mut EventContext<'_>, grid: &(impl NamedRef + ?Sized), key: &str) {
    update(cx, grid.to_address(), key, GRID_UPDATED_CALL);
}

fn update(cx: &mut EventContext<'_>, tree: Address, key: &str, call: &str) {
    if key.is_empty() || key.len() > MOST_KEY {
        return;
    }
    let node = format!("{NODES_SEGMENT}{}{}", ComponentPath::SEPARATOR, hexadecimal(key));
    cx.add_named_inside(tree.clone(), &node);
    cx.call_on_named_inside(tree, &node, call, |id| vec![json!({ "id": id })]);
}

/// The tree: see the [module](self).
pub struct Tree<S, P: TreeProvider<S>, L> {
    state: L,
    provider: P,
    label: Option<Cow<'static, str>>,
    select_branches: bool,
    multiple: bool,
    open_on_select: bool,
    json: bool,
    height: Option<BodyHeight>,
    icons: Box<dyn Fn(&S) -> TreeIcons + Send + Sync>,
    node_icon: Option<Box<NodeIcon<S, P::Node>>>,
    on_select: Option<NodeHandler<S, P::Node>>,
    on_move: Option<Box<MoveHandler<S, P::Node>>>,
    actions: Actions<S, P::Node>,
    not_found: Option<Box<NotFoundHandler<S>>>,
}

impl<S, P: TreeProvider<S>, L: Lens<S, Target = TreeState>> Tree<S, P, L> {
    /// A tree of the nodes `provider` gives, which keeps what it shows in the [`TreeState`] `state` reaches.
    pub fn new(state: L, provider: P) -> Self {
        Self {
            state,
            provider,
            label: None,
            select_branches: false,
            multiple: false,
            open_on_select: false,
            json: false,
            height: None,
            icons: Box::new(|_| TreeIcons::BUILT_IN),
            node_icon: None,
            on_select: None,
            on_move: None,
            actions: Vec::new(),
            not_found: None,
        }
    }

    /// The same tree, whose branches open in the browser, their children loaded as JSON the first time.
    pub fn json(mut self) -> Self {
        self.json = true;
        self
    }

    /// The same tree, labelled by its text `key` for assistive technologies.
    pub fn label(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.label = Some(key.into());
        self
    }

    /// The same tree, whose branches are selected too, not its leaves alone.
    pub fn select_branches(mut self) -> Self {
        self.select_branches = true;
        self
    }

    /// The same tree, whose nodes are selected several at once, with Ctrl and Shift: see the [module](self).
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// The same tree, which opens a branch as the user selects it.
    pub fn open_on_select(mut self) -> Self {
        self.open_on_select = true;
        self
    }

    /// The same tree, `pixels` high, whose nodes scroll in Advanced Widgets' scroll bars.
    pub fn height(self, pixels: u32) -> Self {
        self.height_of(BodyHeight::Pixels(
            u16::try_from(pixels.min(MOST_HEIGHT)).unwrap_or(u16::MAX),
        ))
    }

    /// The same tree, `height` high, in pixels or hundredths of its parent's or the window's height, whose nodes
    /// scroll in Advanced Widgets' scroll bars.
    pub fn height_of(mut self, height: BodyHeight) -> Self {
        self.height = Some(height);
        self
    }

    /// The same tree with the icons `icons` gives for the state.
    pub fn icons(mut self, icons: impl Fn(&S) -> TreeIcons + Send + Sync + 'static) -> Self {
        self.icons = Box::new(icons);
        self
    }

    /// The same tree, whose nodes have the icon `icon` gives for the state, the node, whether it is a leaf and whether
    /// it is a branch open, or, for `None`, the tree's own ([`icons`](Self::icons)). A branch the browser opens keeps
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

    /// The same tree, which runs `handler` with the node the user selected, once the state keeps it; in a tree made
    /// [`multiple`](Self::multiple), with the node clicked, which may have been left out.
    pub fn on_select(
        mut self,
        handler: impl Fn(&mut S, &P::Node, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_select = Some(Arc::new(handler));
        self
    }

    /// The same tree, whose nodes the user drags onto a branch (#1859): it runs `handler` with the node moved and the
    /// branch it was dropped on, itself or one of its leaves, and renders again.
    ///
    /// Both are nodes the tree shows, and the branch is neither the node nor inside it, nor the one the node is in
    /// already; whether the user may move the one into the other is the handler's to check. What the provider says has
    /// children is a branch, so an empty folder that takes files says it has. To move nodes to the top, give the tree
    /// one root.
    ///
    /// It needs JavaScript and a mouse, as [`drag`](crate::drag) says: give another way too, such as an
    /// [`action`](Self::action) of the node.
    pub fn on_move(
        mut self,
        handler: impl Fn(&mut S, &P::Node, &P::Node, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.on_move = Some(Box::new(handler));
        self
    }

    /// The same tree, which runs `handler` with the node whose element `data-antilia-tree-action="<name>"` the user
    /// clicked.
    pub fn action(
        mut self,
        name: impl Into<Cow<'static, str>>,
        handler: impl Fn(&mut S, &P::Node, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.actions.push((name.into(), Arc::new(handler)));
        self
    }

    /// The same tree, which runs `handler` with the action, [`SELECT_EVENT`], [`TOGGLE_EVENT`] or [`DROP_EVENT`] for
    /// the tree's own, and the key when the user acts on a node the tree no longer shows, then renders again.
    pub fn on_not_found(
        mut self,
        handler: impl Fn(&mut S, &str, &str, &mut EventContext<'_>) + Send + Sync + 'static,
    ) -> Self {
        self.not_found = Some(Box::new(handler));
        self
    }

    fn tree<'s>(&self, state: &'s S) -> Result<&'s TreeState> {
        self.state
            .get(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree is not there"))
    }

    /// The nodes the tree shows, in order: each root and, after each branch open, its children's.
    fn shown_nodes(&self, state: &S, tree: &TreeState) -> Result<Vec<Shown<P::Node>>> {
        let mut shown = Vec::new();
        let mut seen = HashSet::new();
        let nodes = Read::shown(&self.provider, state, &tree.expanded)?;
        self.walk(&nodes, state, tree, nodes.roots()?, 1, &mut seen, &mut shown)?;
        Ok(shown)
    }

    /// Declares what its provider loads for it.
    fn declare(&self, state: &S, loads: &mut Loads<'_>) {
        let open = self.state.get(state).map(|tree| &tree.expanded);
        tree_source::declare(&self.provider, state, open, loads);
    }

    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        read: &Read<'_, S, P>,
        state: &S,
        tree: &TreeState,
        nodes: Vec<P::Node>,
        level: usize,
        seen: &mut HashSet<String>,
        shown: &mut Vec<Shown<P::Node>>,
    ) -> Result<()> {
        for node in nodes {
            if shown.len() >= MOST_NODES {
                break;
            }
            let key = self.provider.key(&node);
            if key.is_empty() || key.len() > MOST_KEY || !seen.insert(key.clone()) {
                continue;
            }
            let branch = self.provider.has_children(state, &node);
            let expanded = branch && level < MOST_LEVEL && tree.expanded.contains(&key);
            let children = if expanded { read.children(&node)? } else { Vec::new() };
            shown.push(Shown {
                node,
                key,
                level,
                branch,
                expanded,
            });
            if expanded {
                self.walk(read, state, tree, children, level + 1, seen, shown)?;
            }
        }
        Ok(())
    }

    fn is_selectable(&self, branch: bool) -> bool {
        self.select_branches || !branch
    }

    /// The node of `key`, when the tree shows it.
    fn find(&self, key: &str, state: &S) -> Result<Option<Shown<P::Node>>> {
        let tree = self.tree(state)?;
        Ok(self
            .shown_nodes(state, tree)?
            .into_iter()
            .find(|shown| shown.key == key))
    }

    #[allow(clippy::too_many_arguments)]
    fn write_item(
        &self,
        shown: &Shown<P::Node>,
        template: &str,
        tree: &TreeState,
        icons: &NodeIcons<'_, S, P::Node>,
        texts: &Texts,
        focused: bool,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let selectable = self.is_selectable(shown.branch);
        let selected = selectable && tree.is_selected(&shown.key);
        let path = cx.path().clone();
        let movable = self.on_move.is_some() && cx.is_enabled();
        let out = cx.out();
        let mut class = String::from("antilia-tree-item");
        if !shown.branch {
            class.push_str(" antilia-tree-item--leaf");
        }
        if selected {
            class.push_str(" antilia-tree-item--selected");
        }
        out.markup("<li");
        out.attribute("class", &class);
        out.markup(" role=\"treeitem\"");
        out.attribute("data-key", &shown.key);
        out.attribute("aria-level", &shown.level.to_string());
        if shown.branch {
            out.attribute("aria-expanded", if shown.expanded { "true" } else { "false" });
        }
        if selectable {
            out.attribute("aria-selected", if selected { "true" } else { "false" });
        }
        out.attribute("tabindex", if focused { "0" } else { "-1" });
        if movable {
            out.attribute(DRAG_ATTRIBUTE, &shown.key);
            out.markup(" draggable=\"true\"");
            if shown.branch {
                out.attribute(DROP_ATTRIBUTE, ON);
                out.attribute(ONTO_ATTRIBUTE, &shown.key);
            }
        }
        out.markup("><div class=\"antilia-tree-row\"");
        out.attribute("id", &(nodes_prefix(path.as_str()) + &hexadecimal(&shown.key)));
        out.markup(">");
        self.write_row(shown, template, icons, texts, &path, cx)?;
        cx.out().markup("</div>");
        Ok(())
    }

    /// Writes what the row of a node holds, whose links send their events to the tree at `path`.
    fn write_row(
        &self,
        shown: &Shown<P::Node>,
        template: &str,
        icons: &NodeIcons<'_, S, P::Node>,
        texts: &Texts,
        path: &ComponentPath,
        cx: &mut RenderContext<'_>,
    ) -> Result<()> {
        let data = serde_json::to_value(&shown.node)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("a node of the tree: {error}")))?;
        let meta = json!({ "key": shown.key, "level": shown.level });
        let enabled = cx.is_enabled();
        let link = |event: &str| cx.link_url_at(path, &link_event(event, &shown.key));
        let toggle = (enabled && shown.branch).then(|| link(TOGGLE_EVENT));
        let select = (enabled && self.is_selectable(shown.branch)).then(|| link(SELECT_EVENT));
        let content = TrustedHtml::trust(fill(template, &data, &meta));
        let out = cx.out();
        match toggle {
            Some(url) => {
                out.markup("<a class=\"antilia-tree-toggle\"");
                out.attribute("href", &url);
                out.attribute(
                    "aria-label",
                    if shown.expanded { &texts.collapse } else { &texts.expand },
                );
                out.markup(">");
                icons.own.toggle.write(out);
                out.markup("</a>");
            }
            None if shown.branch => {
                out.markup("<span class=\"antilia-tree-toggle\" aria-hidden=\"true\">");
                icons.own.toggle.write(out);
                out.markup("</span>");
            }
            None => out.markup("<span class=\"antilia-tree-toggle\" aria-hidden=\"true\"></span>"),
        }
        icons.write(out, &shown.node, shown.branch, shown.expanded);
        match select {
            Some(url) => {
                out.markup("<a class=\"antilia-tree-content\"");
                out.attribute("href", &url);
                out.markup(">");
                out.trusted(&content);
                out.markup("</a>");
            }
            None => {
                out.markup("<span class=\"antilia-tree-content\">");
                out.trusted(&content);
                out.markup("</span>");
            }
        }
        Ok(())
    }

    /// How the selection `event` changes those there are.
    fn mode(&self, event: &Event, cx: &EventContext<'_>) -> Result<Mode> {
        match cx.param::<String>(MODE_FIELD)?.as_deref() {
            // A link without JavaScript, whose name has the key, can say no more.
            None if self.multiple && event.name() != SELECT_EVENT => Ok(Mode::Toggle),
            None => Ok(Mode::One),
            Some(TOGGLE_MODE) if self.multiple => Ok(Mode::Toggle),
            Some(RANGE_MODE) if self.multiple => Ok(Mode::Range),
            Some(_) => Err(Error::new(ErrorKind::BadRequest, "the tree does not select so")),
        }
    }

    /// The keys of the nodes shown and selectable from the last one clicked to `key`; of `key` alone when the tree
    /// does not show that one.
    fn range(&self, key: &str, state: &S) -> Result<Vec<String>> {
        let tree = self.tree(state)?;
        let shown = self.shown_nodes(state, tree)?;
        let at = |key: &str| shown.iter().position(|each| each.key == key);
        let to = at(key);
        let from = tree.anchor.as_deref().and_then(at).or(to);
        let (Some(from), Some(to)) = (from, to) else {
            return Ok(Vec::new());
        };
        Ok(shown[from.min(to)..=from.max(to)]
            .iter()
            .filter(|each| self.is_selectable(each.branch))
            .map(|each| each.key.clone())
            .collect())
    }

    /// Runs the handler of [`on_move`](Self::on_move) with the node dropped and the branch it was dropped on.
    fn handle_move(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let refused = |why: &'static str| Error::new(ErrorKind::BadRequest, why);
        let handler = self
            .on_move
            .as_ref()
            .ok_or_else(|| refused("the nodes of the tree do not move"))?;
        let key = |field: &str| {
            cx.param::<String>(field)?
                .filter(|key| !key.is_empty() && key.len() <= MOST_KEY)
                .ok_or_else(|| refused("the tree has no such key"))
        };
        let (moved, onto) = (key(ID_FIELD)?, key(ONTO_FIELD)?);
        let shown = self.shown_nodes(state, self.tree(state)?)?;
        let at = |key: &str| shown.iter().position(|each| each.key == key);
        let (from, to) = match (at(&moved), at(&onto)) {
            (Some(from), Some(to)) => (from, to),
            (from, _) => {
                let gone = if from.is_none() { &moved } else { &onto };
                not_found(self.not_found.as_deref(), DROP_EVENT, gone, state, cx);
                return Ok(());
            }
        };
        if !shown[to].branch {
            return Err(refused("a leaf of the tree takes no nodes"));
        }
        let level = shown[from].level;
        let inside = shown[from + 1..].iter().take_while(|each| each.level > level).count();
        if (from..=from + inside).contains(&to) {
            return Err(refused("a node of the tree does not move into itself"));
        }
        cx.keep_page();
        let parent = shown[..from].iter().rposition(|each| each.level < level);
        if parent != Some(to) {
            cx.add_self();
            handler(state, &shown[from].node, &shown[to].node, cx);
        }
        Ok(())
    }

    fn handle(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        if event.name() == DROP_EVENT {
            return self.handle_move(state, cx);
        }
        let (name, key) = requested(event, cx)?;
        if key.is_empty() || key.len() > MOST_KEY {
            return Err(Error::new(ErrorKind::BadRequest, "the tree has no such key"));
        }
        let action = match name {
            ACTION_EVENT => cx.param::<String>(ACTION_FIELD)?.unwrap_or_default(),
            _ => name.to_owned(),
        };
        let run = if name == ACTION_EVENT {
            let handler = self
                .actions
                .iter()
                .find(|(own, _)| action.len() <= MOST_ACTION && own == &action)
                .map(|(_, handler)| Arc::clone(handler))
                .ok_or_else(|| Error::new(ErrorKind::BadRequest, "the tree has no such action"))?;
            Some(handler)
        } else {
            None
        };
        let expanded = match cx.param::<String>(EXPANDED_FIELD)?.as_deref() {
            None => None,
            Some("true") => Some(true),
            Some("false") => Some(false),
            Some(_) => return Err(Error::new(ErrorKind::BadRequest, "a toggle of the tree is open or not")),
        };
        let Some(shown) = self.find(&key, state)? else {
            not_found(self.not_found.as_deref(), &action, &key, state, cx);
            return Ok(());
        };
        if let Some(handler) = run {
            handler(state, &shown.node, cx);
            return Ok(());
        }
        let mode = if name == SELECT_EVENT {
            if !self.is_selectable(shown.branch) {
                return Err(Error::new(
                    ErrorKind::BadRequest,
                    "the tree does not select its branches",
                ));
            }
            self.mode(event, cx)?
        } else {
            Mode::One
        };
        let range = if mode == Mode::Range {
            self.range(&key, state)?
        } else {
            Vec::new()
        };
        let open_on_select = self.open_on_select && name == SELECT_EVENT && mode == Mode::One && shown.branch;
        let tree = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the state of the tree is not there"))?;
        if name == TOGGLE_EVENT || open_on_select {
            if !shown.branch {
                return Err(Error::new(ErrorKind::BadRequest, "a leaf of the tree has no toggle"));
            }
            let open = if name == TOGGLE_EVENT {
                expanded.unwrap_or(!shown.expanded)
            } else {
                true
            };
            if !open {
                tree.expanded.remove(&key);
            } else if !tree.expanded.contains(&key) {
                if tree.expanded.len() >= MOST_OPEN {
                    return Err(Error::new(ErrorKind::BadRequest, "the tree has too many branches open"));
                }
                tree.expanded.insert(key.clone());
            }
        }
        if name == SELECT_EVENT {
            match mode {
                Mode::One => tree.select(Some(key)),
                Mode::Toggle if tree.also.len() >= MOST_NODES && !tree.is_selected(&key) => {
                    return Err(Error::new(
                        ErrorKind::BadRequest,
                        "the tree has too many nodes selected",
                    ));
                }
                Mode::Toggle => tree.toggle(key),
                Mode::Range => tree.select_range(range, key),
            }
        }
        cx.keep_page();
        if !self.json {
            cx.add_self();
        }
        if name == SELECT_EVENT
            && let Some(handler) = &self.on_select
        {
            handler(state, &shown.node, cx);
        }
        Ok(())
    }
}

/// Runs `handler` for `action` on the node `key`, which the tree no longer shows, and renders the tree again.
pub(crate) fn not_found<S>(
    handler: Option<&NotFoundHandler<S>>,
    action: &str,
    key: &str,
    state: &mut S,
    cx: &mut EventContext<'_>,
) {
    cx.add_self();
    if let Some(handler) = handler {
        handler(state, action, key, cx);
    }
}

/// The nodes of a tree, each at its key.
struct Nodes<'a, S, P: TreeProvider<S>, L> {
    tree: &'a Tree<S, P, L>,
    /// The tree's own markup, whose content is the nodes' template.
    markup: &'a Markup,
}

impl<S, P, L> Component<S> for Nodes<'_, S, P, L>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeState>,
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
        Err(Error::new(ErrorKind::Internal, "the nodes of a tree render with it"))
    }

    fn child<'b>(&'b self, _markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let node = NodeOf {
            tree: self.tree,
            markup: self.markup,
            key: decode(id)?,
        };
        Some(Child::owned(Box::new(node), node_markup("node")))
    }
}

/// The row of a node of a tree, at `<tree>:nodes:<key>`, rendered alone.
struct NodeOf<'a, S, P: TreeProvider<S>, L> {
    tree: &'a Tree<S, P, L>,
    markup: &'a Markup,
    key: String,
}

impl<S, P, L> Component<S> for NodeOf<'_, S, P, L>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeState>,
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
        self.tree.declare(state, loads);
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.set_attribute("class", "antilia-tree-row");
        let Some(shown) = self.tree.find(&self.key, state)? else {
            cx.set_attribute("hidden", "");
            cx.open_tag(markup);
            cx.close_tag(markup);
            return Ok(());
        };
        let template = crate::table::template(self.markup, cx)?;
        let texts = Texts::of(cx)?;
        let path = owner(cx.path());
        cx.open_tag(markup);
        self.tree
            .write_row(&shown, &template, &self.tree.icons_of(state), &texts, &path, cx)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }
}

/// The path of the tree of the node at `path`.
pub(crate) fn owner(path: &ComponentPath) -> ComponentPath {
    path.parent().and_then(|nodes| nodes.parent()).unwrap_or_default()
}

/// The lineage, root first, of the branch whose children `params` ask for, in [`KEY_FIELD`].
fn lineage(params: &Params) -> Result<Vec<&str>> {
    let lineage: Vec<&str> = params.get_all(KEY_FIELD).take(MOST_LEVEL).collect();
    if lineage.is_empty() || lineage.len() >= MOST_LEVEL || lineage.iter().any(|key| key.len() > MOST_KEY) {
        return Err(no_branch());
    }
    Ok(lineage)
}

fn no_branch() -> Error {
    Error::new(ErrorKind::BadRequest, "the tree has no such branch")
}

/// The children of the branch `params` name, as JSON: each node's key, whether it is a leaf, its fields, its own icons
/// and, for a branch `open`, its own children, those of each parent as `order` puts them.
pub(crate) async fn branch_children<S, P: TreeProvider<S>>(
    provider: &P,
    open: &BTreeSet<String>,
    params: &Params,
    icons: &NodeIcons<'_, S, P::Node>,
    order: &(dyn Fn(&mut [P::Node]) + Sync),
    cx: &ResourceContext<'_>,
) -> Result<Answer>
where
    S: Sync,
{
    let state = icons.state;
    let lineage = lineage(params)?;
    let read = Read::branch(provider, state, &lineage, open, &cx.page_context())
        .await?
        .ok_or_else(no_branch)?;
    let mut nodes = read.roots()?;
    for key in &lineage {
        let node = nodes
            .into_iter()
            .find(|node| provider.key(node) == *key)
            .filter(|node| provider.has_children(state, node))
            .ok_or_else(no_branch)?;
        nodes = read.children(&node)?;
    }
    let (mut count, mut seen) = (0, HashSet::new());
    let nodes = nodes_json(
        &read,
        open,
        icons,
        order,
        nodes,
        lineage.len() + 1,
        &mut count,
        &mut seen,
    )?;
    Answer::json(&json!({ "nodes": nodes }))
}

#[allow(clippy::too_many_arguments)]
fn nodes_json<S, P: TreeProvider<S>>(
    read: &Read<'_, S, P>,
    open: &BTreeSet<String>,
    icons: &NodeIcons<'_, S, P::Node>,
    order: &dyn Fn(&mut [P::Node]),
    mut nodes: Vec<P::Node>,
    level: usize,
    count: &mut usize,
    seen: &mut HashSet<String>,
) -> Result<Vec<Value>> {
    let (state, provider) = (icons.state, read.provider);
    order(&mut nodes);
    let mut out = Vec::new();
    for node in nodes {
        if *count >= MOST_NODES {
            break;
        }
        let key = provider.key(&node);
        if key.is_empty() || key.len() > MOST_KEY || !seen.insert(key.clone()) {
            continue;
        }
        *count += 1;
        let leaf = !provider.has_children(state, &node);
        let data = serde_json::to_value(&node)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("a node of the tree: {error}")))?;
        let mut entry = json!({ "key": key, "leaf": leaf, "data": data });
        if let Some(icon) = icons.of(&node, !leaf, false) {
            entry["icon"] = icon.markup().into();
        }
        if !leaf && let Some(icon) = icons.of(&node, true, true) {
            entry["iconOpen"] = icon.markup().into();
        }
        if !leaf && level < MOST_LEVEL && open.contains(&key) {
            let children = read.children(&node)?;
            entry["children"] = Value::Array(nodes_json(read, open, icons, order, children, level + 1, count, seen)?);
        }
        out.push(entry);
    }
    Ok(out)
}

/// Writes the template `part` a module builds the nodes of a tree or a tree grid made from JSON from.
pub(crate) fn write_part(out: &mut HtmlWriter, part: &str, write: impl FnOnce(&mut HtmlWriter)) {
    out.markup("<template");
    out.attribute("class", TEMPLATE_CLASS);
    out.attribute("data-antilia-tree-part", part);
    out.markup(">");
    write(out);
    out.markup("</template>");
}

/// Writes the templates of the icons of a tree or a tree grid made from JSON.
pub(crate) fn write_icon_parts(out: &mut HtmlWriter, icons: &TreeIcons) {
    for (part, icon) in [
        ("toggle", &icons.toggle),
        ("folder", &icons.folder),
        ("folder-open", &icons.folder_open),
        ("leaf", &icons.leaf),
    ] {
        write_part(out, part, |out| icon.write(out));
    }
}

/// The icon of a node's own, for the state, the node, whether it is a leaf and whether it is a branch open.
pub(crate) type NodeIcon<S, N> = dyn Fn(&S, &N, bool, bool) -> Option<Icon> + Send + Sync;

/// The icons of the nodes of a tree or a tree grid as it renders.
pub(crate) struct NodeIcons<'a, S, N> {
    pub(crate) own: TreeIcons,
    pub(crate) node: Option<&'a NodeIcon<S, N>>,
    pub(crate) state: &'a S,
    pub(crate) json: bool,
}

impl<S, N> NodeIcons<'_, S, N> {
    fn of(&self, node: &N, branch: bool, expanded: bool) -> Option<Icon> {
        self.node.and_then(|icon| icon(self.state, node, !branch, expanded))
    }

    /// Writes the icon of `node`; a branch the browser opens has its own in both states as attributes too.
    pub(crate) fn write(&self, out: &mut HtmlWriter, node: &N, branch: bool, expanded: bool) {
        out.markup("<span class=\"antilia-tree-icon\" aria-hidden=\"true\"");
        if self.json && branch {
            for (attribute, expanded) in [(ICON_ATTRIBUTE, false), (ICON_OPEN_ATTRIBUTE, true)] {
                if let Some(icon) = self.of(node, branch, expanded) {
                    out.attribute(attribute, &icon.markup());
                }
            }
        }
        out.markup(">");
        let icon = self.of(node, branch, expanded).unwrap_or(match (branch, expanded) {
            (false, _) => self.own.leaf,
            (true, false) => self.own.folder,
            (true, true) => self.own.folder_open,
        });
        icon.write(out);
        out.markup("</span>");
    }
}

/// A node the tree shows.
struct Shown<N> {
    node: N,
    key: String,
    level: usize,
    branch: bool,
    expanded: bool,
}

/// The texts of a branch's toggle.
pub(crate) struct Texts {
    pub(crate) expand: String,
    pub(crate) collapse: String,
}

impl Texts {
    pub(crate) fn of(cx: &RenderContext<'_>) -> Result<Self> {
        Ok(Self {
            expand: cx.text("antilia-tree-expand")?,
            collapse: cx.text("antilia-tree-collapse")?,
        })
    }
}

/// The name of the event a link of the tree sends without JavaScript: `<event>-<key>`, the key in the hexadecimal
/// digits of its bytes, as an event's name holds letters, digits and `-` alone.
pub(crate) fn link_event(event: &str, key: &str) -> String {
    format!("{event}-{}", hexadecimal(key))
}

/// The hexadecimal digits of the bytes of `key`, which [`decode`] reads back.
pub(crate) fn hexadecimal(key: &str) -> String {
    key.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// The event `event` is, toggle, select or action, and the key it names; an error of kind
/// [`BadRequest`](ErrorKind::BadRequest) for an event the tree does not take.
fn requested(event: &Event, cx: &EventContext<'_>) -> Result<(&'static str, String)> {
    let refused = || {
        Error::new(
            ErrorKind::BadRequest,
            format!("the tree takes no `{}` events", event.name()),
        )
    };
    let name = event.name();
    for known in [TOGGLE_EVENT, SELECT_EVENT, ACTION_EVENT] {
        if name == known {
            let key = cx
                .param::<String>(KEY_FIELD)?
                .ok_or_else(|| Error::new(ErrorKind::BadRequest, format!("a {known} has no `{KEY_FIELD}`")))?;
            return Ok((known, key));
        }
        if known != ACTION_EVENT
            && let Some(hex) = name.strip_prefix(known).and_then(|rest| rest.strip_prefix('-'))
        {
            return Ok((known, decode(hex).ok_or_else(refused)?));
        }
    }
    Err(refused())
}

pub(crate) fn decode(hex: &str) -> Option<String> {
    if hex.is_empty() || !hex.len().is_multiple_of(2) || hex.len() > 2 * MOST_KEY {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    String::from_utf8(bytes).ok()
}

impl<S, P, L> Component<S> for Tree<S, P, L>
where
    S: Send + Sync,
    P: TreeProvider<S>,
    L: Lens<S, Target = TreeState>,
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
        if cx.markup_id(markup).is_none() || markup.element().is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!("a Tree needs an element of its own, at {}", markup.location()),
            ));
        }
        let tree = self.tree(state)?;
        let template = crate::table::template(markup, cx)?;
        let shown = self.shown_nodes(state, tree)?;
        let icons = self.icons_of(state);
        let texts = Texts::of(cx)?;
        let label = self.label.as_deref().map(|key| cx.text(key)).transpose()?;
        let empty = cx.text("antilia-tree-empty")?;
        let loading = cx.text("antilia-tree-loading")?;
        cx.append_attribute("class", "antilia-tree", " ");
        cx.set_attribute(TREE_ATTRIBUTE, "");
        if let Some(height) = self.height {
            cx.append_attribute("class", "antilia-tree--scrolling", " ");
            cx.set_attribute(HEIGHT_ATTRIBUTE, &height.value());
            cx.set_attribute(crate::scrollbar::SCROLLBAR_ATTRIBUTE, "");
        }
        if self.open_on_select {
            cx.set_attribute(OPEN_ON_SELECT_ATTRIBUTE, "");
        }
        if self.select_branches {
            cx.set_attribute("data-antilia-tree-select-branches", "");
        }
        if self.multiple {
            cx.set_attribute(MULTIPLE_ATTRIBUTE, "");
            if self.json {
                let keys = Value::from_iter(tree.selection());
                cx.set_attribute(SELECTION_ATTRIBUTE, &keys.to_string());
                if let Some(anchor) = &tree.anchor {
                    cx.set_attribute(ANCHOR_ATTRIBUTE, anchor);
                }
            }
        }
        if self.json {
            cx.set_attribute("data-antilia-tree-expand", &texts.expand);
            cx.set_attribute("data-antilia-tree-collapse", &texts.collapse);
        }
        if cx.is_enabled() {
            for event in [TOGGLE_EVENT, SELECT_EVENT, ACTION_EVENT] {
                let url = cx.event_url(event);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{event}"), &url);
            }
            if self.on_move.is_some() {
                let url = cx.event_url(DROP_EVENT);
                cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{DROP_EVENT}"), &url);
                cx.set_attribute(DRAG_AREA_ATTRIBUTE, "");
            }
            if self.json {
                let url = crate::input::without_state(&cx.resource_url(CHILDREN_RESOURCE));
                cx.set_attribute(CHILDREN_ATTRIBUTE, &url);
                let prefix = nodes_prefix(cx.path().as_str());
                cx.set_attribute(NODES_ATTRIBUTE, &prefix);
                cx.set_ajax_attributes(TOGGLE_EVENT, AjaxAttributes::new().no_veil());
            }
        }
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<ul class=\"antilia-tree-group\" role=\"tree\"");
        if self.multiple {
            out.markup(" aria-multiselectable=\"true\"");
        }
        if let Some(label) = &label {
            out.attribute("aria-label", label);
        }
        out.markup(">");
        let focused = shown
            .iter()
            .position(|each| self.is_selectable(each.branch) && tree.selected.as_deref() == Some(each.key.as_str()))
            .unwrap_or(0);
        for (index, each) in shown.iter().enumerate() {
            self.write_item(each, &template, tree, &icons, &texts, index == focused, cx)?;
            let next = shown.get(index + 1).map_or(1, |next| next.level);
            let out = cx.out();
            if next > each.level {
                out.markup("<ul class=\"antilia-tree-group\" role=\"group\">");
            } else {
                out.markup("</li>");
                for _ in next..each.level {
                    out.markup("</ul></li>");
                }
            }
        }
        let out = cx.out();
        out.markup("</ul><p class=\"antilia-tree-status\"");
        out.attribute("data-antilia-tree-empty", &empty);
        out.attribute("data-antilia-tree-loading", &loading);
        if !shown.is_empty() {
            out.markup(" hidden");
        }
        out.markup(">");
        out.text(&empty);
        out.markup("</p>");
        if self.json {
            write_part(out, "node", |out| out.trusted(&TrustedHtml::trust(template)));
            write_icon_parts(out, &icons.own);
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    /// The nodes, at `nodes:<key>`.
    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == NODES_SEGMENT).then(|| Child::owned(Box::new(Nodes { tree: self, markup }), node_markup("node")))
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(ready(self.handle(event, state, cx)))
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
                    format!("the tree has no resource `{name}`"),
                ));
            }
            let state = &*state;
            let open = &self.tree(state)?.expanded;
            branch_children(&self.provider, open, params, &self.icons_of(state), &|_| {}, cx).await
        })
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.script(modules::TREE_JS.url());
        if self.on_move.is_some() {
            crate::drag::head(head);
        }
        if self.height.is_some() {
            crate::scrollbar::styles(head);
        }
        for style in [&assets::THEMES_CSS, &assets::TREE_CSS, &TREE_OWN_CSS] {
            head.style(style.url());
        }
        Ok(())
    }
}

impl<S, P: TreeProvider<S>, L> fmt::Debug for Tree<S, P, L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tree")
            .field("json", &self.json)
            .field("select_branches", &self.select_branches)
            .field("multiple", &self.multiple)
            .field("open_on_select", &self.open_on_select)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_keeps_the_nodes_selected_and_one_of_them() {
        let all = |tree: &TreeState| tree.selection().map(str::to_owned).collect::<Vec<_>>();
        let mut tree = TreeState::default();
        for key in ["b", "c", "a"] {
            tree.toggle(key.to_owned());
        }
        assert_eq!((all(&tree).concat().as_str(), tree.selected()), ("abc", Some("a")));
        tree.toggle("a".to_owned());
        assert_eq!((all(&tree).concat().as_str(), tree.selected()), ("bc", Some("b")));
        tree.toggle("c".to_owned());
        tree.toggle("b".to_owned());
        assert_eq!((all(&tree).len(), tree.selected()), (0, None));
        tree.select_all(["y", "x"]);
        assert!(tree.is_selected("x") && tree.is_selected("y"));
        tree.select(Some("z".to_owned()));
        assert_eq!(all(&tree), ["z"]);
    }

    #[test]
    fn a_links_event_names_its_key_in_hexadecimal_and_back() {
        assert_eq!(link_event(SELECT_EVENT, "a/b"), "select-612f62");
        assert_eq!(decode("612f62").as_deref(), Some("a/b"));
        assert_eq!(decode("6"), None);
        assert_eq!(decode("zz"), None);
        assert_eq!(decode(""), None);
        assert_eq!(decode(&"61".repeat(MOST_KEY + 1)), None);
    }
}

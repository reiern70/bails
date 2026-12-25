//! What the current page is made of, which its HTML does not tell (#1599): its state, and its components with their
//! types.

use std::any::{TypeId, type_name};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use bails::ajax::{AjaxResponse, DebugComponent};
use bails::inspect::{Inspected, same_type, without_parameters};
use bails::{DataPage, NamedRef};

use crate::{PATH_ATTRIBUTE, Tester, markup};

/// The state and the components of the current page.
pub(crate) struct Tree {
    page: TypeId,
    page_name: &'static str,
    state: Result<Vec<u8>, String>,
    components: Vec<DebugComponent>,
}

/// The components the pages of each type were seen to have or can have (#1737).
#[derive(Default)]
pub(crate) struct Known(HashMap<TypeId, HashMap<String, Option<BTreeSet<&'static str>>>>);

impl Known {
    /// Adds what `inspected` tells to what earlier answers told of its page: a component that is another one in
    /// another state can have the children of either.
    fn learn(&mut self, inspected: &Inspected) {
        let page = self.0.entry(inspected.page).or_default();
        for (path, ids) in &inspected.child_ids {
            let ids = ids.as_ref().map(|ids| ids.iter().copied().collect::<BTreeSet<_>>());
            match page.get_mut(path) {
                Some(known) => match (known.as_mut(), ids) {
                    (Some(known), Some(ids)) => known.extend(ids),
                    _ => *known = None,
                },
                None => {
                    page.insert(path.clone(), ids);
                }
            }
        }
    }

    /// Why no component of the page of type `page` can be at `path`; `None` when one can, or it is not known.
    fn refusal(&self, page: TypeId, path: &str) -> Option<String> {
        let page = self.0.get(&page)?;
        let (mut around, mut rest) = ("", path);
        loop {
            // A component the page never rendered may hold any.
            let ids = page.get(around)?;
            let (id, below) = rest.split_once(':').unwrap_or((rest, ""));
            let end = path.len() - rest.len() + id.len();
            if !page.contains_key(&path[..end]) {
                let ids = ids.as_ref()?;
                if ids.contains(id) {
                    return None;
                }
                let parent = match around {
                    "" => "the page".to_owned(),
                    around => format!("`{around}`"),
                };
                return Some(match ids.is_empty() {
                    true => format!("{parent} has no components inside it"),
                    false => format!(
                        "{parent} has no `{id}`, only {}",
                        ids.iter().map(|id| format!("`{id}`")).collect::<Vec<_>>().join(", ")
                    ),
                });
            }
            if below.is_empty() {
                return None;
            }
            (around, rest) = (&path[..end], below);
        }
    }
}

impl From<Inspected> for Tree {
    fn from(inspected: Inspected) -> Self {
        Self {
            page: inspected.page,
            page_name: inspected.page_name,
            state: inspected.state,
            components: inspected.components,
        }
    }
}

impl Tree {
    /// Takes the components at `removed` out, then puts those an Ajax answer rendered in place of what the page had
    /// there. What the page has no element for, `unmatched`, is left out; `before` tells which of the page's components
    /// a new one goes before. The state is the answer's when the page moves on to its version, `moves_on`.
    fn update(&mut self, inspected: Inspected, moves_on: bool, changes: &Changes) {
        if inspected.page != self.page {
            return;
        }
        if moves_on {
            self.state = inspected.state;
        }
        for path in &changes.removed {
            self.components.retain(|component| !is_within(&component.path, path));
        }
        let mut rendered = inspected.components.into_iter().peekable();
        while let Some(first) = rendered.next() {
            let path = first.path.clone();
            let mut group = vec![first];
            while let Some(inside) = rendered.next_if(|next| is_within(&next.path, &path)) {
                group.push(inside);
            }
            if !changes.unmatched.contains(&path) {
                let at = self.place(&path, changes);
                self.components.retain(|component| !is_within(&component.path, &path));
                self.components.splice(at..at, group);
            }
        }
    }

    /// Where the component at `path` goes: where it was, or before the one its answer names, or else at the end of the
    /// one around it.
    fn place(&self, path: &str, changes: &Changes) -> usize {
        let position = |path: &str| self.components.iter().position(|component| component.path == path);
        let before = || {
            let (_, before) = changes.before.iter().find(|(placed, _)| placed == path)?;
            position(before)
        };
        position(path).or_else(before).unwrap_or_else(|| {
            let mut around = path;
            loop {
                around = around.rsplit_once(':').map_or("", |(around, _)| around);
                let last = self
                    .components
                    .iter()
                    .rposition(|component| is_within(&component.path, around));
                match last {
                    Some(last) => return last + 1,
                    None if around.is_empty() => return self.components.len(),
                    None => {}
                }
            }
        })
    }

    /// The components, one on each line: its path, its type and whether it is hidden or disabled.
    fn text(&self) -> String {
        let shown = |component: &DebugComponent| match component.path.as_str() {
            "" => "(root)".to_owned(),
            path => path.to_owned(),
        };
        let width = self
            .components
            .iter()
            .map(|component| shown(component).chars().count())
            .max()
            .unwrap_or_default();
        let mut text = String::new();
        for component in &self.components {
            let state = match (component.visible, component.enabled) {
                (true, true) => "",
                (false, true) => " (hidden)",
                (true, false) => " (disabled)",
                (false, false) => " (hidden, disabled)",
            };
            let (path, name) = (shown(component), without_parameters(&component.type_name));
            writeln!(text, "{path:width$}  {name}{state}").expect("a string takes text");
        }
        text
    }
}

/// What an Ajax answer does to the page's components besides rendering some, by their paths.
#[derive(Default)]
pub(crate) struct Changes {
    removed: Vec<String>,
    unmatched: Vec<String>,
    /// A component and the one it goes before.
    before: Vec<(String, String)>,
}

/// Whether the component at `path` is the one at `around`, or inside it.
fn is_within(path: &str, around: &str) -> bool {
    around.is_empty()
        || path
            .strip_prefix(around)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

/// The path of the first component of `html`, an update's.
fn path_of(html: &str) -> Option<String> {
    let (_, rest) = html.split_once(&format!("{PATH_ATTRIBUTE}=\""))?;
    rest.split_once('"').map(|(path, _)| markup::unescape(path))
}

impl Tester {
    /// A copy of the state of the current page, which must be a `P`, to compare with (#1599): what the page keeps for
    /// its next event, a counter the markup does not show too. As every version of a state, it is written and read
    /// again, so a field that `serde` skips has its default.
    ///
    /// ```
    /// use bails::{Component, Label, Link, Mode, Page, PageContext, Result, template};
    /// use bails_test::Tester;
    ///
    /// // <span bails:id="count"></span> <a href="#" bails:id="increment">More</a>
    /// #[template("tests/templates/counter.html")]
    /// struct CounterView;
    ///
    /// struct CounterPage;
    ///
    /// impl Page for CounterPage {
    ///     type Params = ();
    ///     type State = (u32, bool);
    ///
    ///     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<(u32, bool)> {
    ///         Ok((0, false))
    ///     }
    ///
    ///     fn build(_state: &(u32, bool)) -> Box<dyn Component<(u32, bool)>> {
    ///         Box::new(CounterView {
    ///             count: Label::new(|state: &(u32, bool)| state.0),
    ///             increment: Link::new(|state: &mut (u32, bool), _| *state = (state.0 + 1, true)),
    ///         })
    ///     }
    /// }
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// let app = bails::App::builder().mount::<CounterPage>("/").mode(Mode::Development).build();
    /// let mut tester = Tester::new(app);
    /// tester.start::<CounterPage>(()).await;
    /// assert_eq!(tester.state::<CounterPage>(), (0, false));
    /// tester.click("increment").await.assert_component::<Link<()>>("increment");
    /// assert_eq!(tester.state::<CounterPage>(), (1, true));
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// When the current page is not a `P`, or its state cannot be read as it was written.
    #[track_caller]
    pub fn state<P: DataPage>(&self) -> P::State {
        let tree = self.tree();
        let name = type_name::<P>();
        if tree.page != TypeId::of::<P>() {
            self.fail(format_args!("expected the page {name}, but it is {}", tree.page_name));
        }
        let read = tree
            .state
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|state| postcard::from_bytes(state).map_err(|error| error.to_string()));
        match read {
            Ok(state) => state,
            Err(error) => self.fail(format_args!("the state of the page {name} cannot be copied: {error}")),
        }
    }

    /// Asserts that the component at `path` is a `T`, whatever the type parameters of either, as
    /// [`Visited::is`](bails::visit::Visited::is) says (#1599): `assert_component::<Label<()>>("count")` for a
    /// [`Label`](bails::Label) of any model. A hidden component is asked too, but not what is inside it, which the page
    /// did not render.
    ///
    /// # Panics
    ///
    /// When the page has no such component, or it is of another type.
    #[track_caller]
    pub fn assert_component<T: ?Sized>(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        let tree = self.tree();
        let Some(component) = tree.components.iter().find(|component| component.path == *path) else {
            self.fail(format_args!(
                "the page has no component at `{path}`{}",
                self.components_told()
            ));
        };
        if !same_type(&component.type_name, type_name::<T>()) {
            self.fail(format_args!(
                "expected `{path}` to be a {}, but it is a {}",
                without_parameters(type_name::<T>()),
                without_parameters(&component.type_name)
            ));
        }
        self
    }

    /// The components of the current page, one on each line, each after the one it is in: its path, its type without
    /// parameters, and whether it is hidden or disabled (#1599), to find the path a test names. The first is the page's
    /// root. What is inside a hidden component is not rendered, so it is not told. A test that names a path the page
    /// does not have shows them too.
    ///
    /// ```text
    /// (root)      shop::CartView
    /// order       bails::form::Form
    /// order:name  bails::form::fields::TextField (disabled)
    /// ```
    ///
    /// # Panics
    ///
    /// When there is no current page, or its answer is of no page of the application.
    #[track_caller]
    pub fn component_tree(&self) -> String {
        self.tree().text()
    }

    #[track_caller]
    fn tree(&self) -> &Tree {
        match &self.current().tree {
            Some(tree) => tree,
            None => self.fail(format_args!("the current answer is not one of the application's pages")),
        }
    }

    /// The page's components, for the message of a test that names one the page does not have; empty when the answer is
    /// of no page.
    pub(crate) fn components_told(&self) -> String {
        match self.current.as_ref().and_then(|page| page.tree.as_ref()) {
            Some(tree) => format!("; its components are:\n{}", tree.text()),
            None => String::new(),
        }
    }

    /// What the application rendered for the last request, a page or part of one.
    pub(crate) fn inspected(&mut self) -> Option<Inspected> {
        let inspected = self.inspector.take()?;
        self.known.learn(&inspected);
        Some(inspected)
    }

    /// Fails when no component of the current page can be at `path` (#1737).
    #[track_caller]
    pub(crate) fn assert_possible(&self, path: &str) {
        if let Some(why) = self.known.refusal(self.tree().page, path) {
            self.fail(format_args!(
                "expected `{path}` to be hidden, but the page cannot have it: {why}{}",
                self.components_told()
            ));
        }
    }

    /// The paths of the components `ajax` changes, before it is applied to the page.
    pub(crate) fn changes(&self, ajax: &AjaxResponse) -> Changes {
        let path = |id: &str| self.element_by_id(id)?.attribute(PATH_ATTRIBUTE).map(str::to_owned);
        Changes {
            removed: ajax.removals.iter().filter_map(|id| path(id)).collect(),
            unmatched: Vec::new(),
            before: ajax
                .updates
                .iter()
                .filter_map(|update| {
                    let before = path(update.place.as_ref()?.before.as_deref()?)?;
                    Some((path_of(&update.html)?, before))
                })
                .collect(),
        }
    }

    /// Follows the Ajax answer `ajax`, applied to the page, in the page's state and components.
    pub(crate) fn update_tree(&mut self, ajax: &AjaxResponse, mut changes: Changes) {
        let Some(inspected) = self.inspected() else {
            return;
        };
        changes.unmatched = ajax
            .updates
            .iter()
            .filter(|update| self.unmatched.contains(&update.id))
            .filter_map(|update| path_of(&update.html))
            .collect();
        if let Some(tree) = self.current.as_mut().and_then(|page| page.tree.as_mut()) {
            tree.update(inspected, ajax.state.is_some(), &changes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inspected(paths: &[&str]) -> Inspected {
        let component = |path: &&str| DebugComponent {
            path: (*path).to_owned(),
            type_name: "shop::Row<u8>".to_owned(),
            location: String::new(),
            visible: true,
            enabled: true,
            time: 0,
            own: 0,
        };
        Inspected {
            page: TypeId::of::<()>(),
            page_name: "()",
            state: Ok(Vec::new()),
            components: paths.iter().map(component).collect(),
            child_ids: Vec::new(),
        }
    }

    fn updated(paths: &[&str], changes: &Changes) -> Vec<String> {
        let mut tree = Tree::from(inspected(&["", "a", "a:1", "a:1:x", "a:2", "ab", "c"]));
        tree.update(inspected(paths), true, changes);
        tree.components.into_iter().map(|component| component.path).collect()
    }

    #[test]
    fn an_update_takes_the_place_of_what_was_there() {
        let paths = updated(&["a", "a:2", "c", "c:y"], &Changes::default());
        assert_eq!(paths, ["", "a", "a:2", "ab", "c", "c:y"]);
    }

    #[test]
    fn a_new_component_goes_where_its_answer_says_or_last() {
        assert_eq!(
            updated(&["a:3"], &Changes::default()),
            ["", "a", "a:1", "a:1:x", "a:2", "a:3", "ab", "c"]
        );
        let changes = Changes {
            before: vec![("a:3".to_owned(), "a:1".to_owned())],
            ..Changes::default()
        };
        assert_eq!(
            updated(&["a:3"], &changes),
            ["", "a", "a:3", "a:1", "a:1:x", "a:2", "ab", "c"]
        );
    }

    #[test]
    fn what_leaves_the_page_or_never_reaches_it_is_not_told() {
        let changes = Changes {
            removed: vec!["a:1".to_owned()],
            unmatched: vec!["a:3".to_owned()],
            ..Changes::default()
        };
        assert_eq!(updated(&["a:3"], &changes), ["", "a", "a:2", "ab", "c"]);
    }
}

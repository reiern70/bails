//! A visitor of the components below one (#1378), as Wicket's `visitChildren` and `IVisitor`: it sees each of them, by
//! type or by [`Handle`], each before those inside it, and may leave out what one holds, or stop.
//!
//! # In a handler
//!
//! [`EventContext::visit_children`](crate::EventContext::visit_children) visits what is below the component a handle,
//! or a path, names, to update or focus some of it:
//!
//! ```
//! use bails::form::TextField;
//! use bails::{Component, ComponentExt, Form, Handle, Label, Link, Page, PageContext, Result, lens, template};
//! use serde::{Deserialize, Serialize};
//!
//! // <form bails:id="order">
//! //   <input bails:id="name"> <input bails:id="city"> <span bails:id="note"></span>
//! // </form>
//! // <a href="#" bails:id="clear">Clear</a>
//! #[template("tests/templates/visited_order.html")]
//! struct OrderView;
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Order {
//!     name: String,
//!     city: String,
//! }
//!
//! struct OrderPage;
//!
//! impl Page for OrderPage {
//!     type Params = ();
//!     type State = Order;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Order> {
//!         Ok(Order::default())
//!     }
//!
//!     fn build(_order: &Order) -> Box<dyn Component<Order>> {
//!         let form = Handle::new();
//!         Box::new(OrderView {
//!             order: Form::new(order_view::Order {
//!                 name: TextField::new(lens!(Order => name)),
//!                 city: TextField::new(lens!(Order => city)),
//!                 note: Label::new(|order: &Order| order.city.clone()),
//!             })
//!             .handle(form),
//!             clear: Link::new(move |order: &mut Order, cx| {
//!                 *order = Order::default();
//!                 // Every field of the form, whatever it holds, and nothing else of it.
//!                 cx.visit_children(&form, |found, visit| {
//!                     if found.is_field() {
//!                         visit.add();
//!                     }
//!                 });
//!             }),
//!         })
//!     }
//! }
//! ```
//!
//! The tree a handler belongs to is the one of the state before it, so the visit waits: it runs once the handler and
//! those that hear its announcements are done, as the Ajax answer is made, on the tree the state they left builds.
//!
//! # With a component at hand
//!
//! [`visit_children`] visits at once what is below a component one holds: a component that wraps another, as it
//! renders, or a test of a page.
//!
//! ```
//! use bails::{Component, ComponentPath, Label, Markup, RepeatingView, visit_children};
//!
//! let view = RepeatingView::new()
//!     .child("first", Label::new(|_: &()| "one"))
//!     .child("second", Label::new(|_: &()| "two"));
//! let mut labels = Vec::new();
//! visit_children(&view, Markup::empty(), &(), &ComponentPath::root(), |found, _visit| {
//!     if found.is::<Label<()>>() {
//!         labels.push(found.path().to_string());
//!     }
//! })?;
//! assert_eq!(labels, ["first", "second"]);
//! # Ok::<(), bails::Error>(())
//! ```
//!
//! # What a visitor sees and does
//!
//! It [sees](Visited) every component, hidden and disabled ones too, as Wicket's: a component's path, what it
//! [is](Visited::is), the handles it [carries](Visited::carries), what it is to a form, and whether the page shows it
//! and it takes events now. A list is asked for its rows, as when it renders. What components
//! [load](crate::load) is loaded after a handler's visit, so a rule that reads it finds its default.
//!
//! It changes no component: the tree is built from the state for one request, and what a component does is said where
//! it is built. What Wicket's visitor sets on each component is, in Bails, in the state, when it differs from one
//! request to the next; in the function that builds the fields, when every field has it, as a behavior; or in a
//! [`ComponentListener`](crate::lifecycle::ComponentListener), when every page has it, as an attribute.

use std::any::type_name;
use std::cell::OnceCell;

use crate::ajax::Call;
use crate::app::updates::Wanted;
use crate::component::{shown, unescape};
use crate::configure;
use crate::form::FormPart;
use crate::{Component, ComponentPath, Error, ErrorKind, Handle, Markup, Result};

/// Calls `visitor` with each component below `component`, which it leaves out: each before those inside it, in the
/// order of the markup.
///
/// `markup`, `state` and `path` are `component`'s own: those its render gets, and [`RenderContext::path`]; for a page's
/// root, [`Markup::empty`], the page's state and [`ComponentPath::root`]. `visitor` keeps what it finds in variables of
/// its own. See [the module](self).
///
/// An error of kind [`Internal`](ErrorKind::Internal) when the id of a component makes no path, as a list's key that is
/// no path segment, and any error a component gives as it is asked for its children.
///
/// [`RenderContext::path`]: crate::RenderContext::path
pub fn visit_children<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    mut visitor: impl FnMut(&Visited<'_>, &mut Visit),
) -> Result<()> {
    let start = Place::new(component, markup, state, path.clone(), None);
    walk(&start, &mut Visit::default(), &mut visitor)
}

/// How a visit goes on after a component: into it, unless the visitor says otherwise.
#[derive(Debug, Default)]
pub struct Visit {
    skips: bool,
    stopped: bool,
}

impl Visit {
    /// Leaves out the components inside this one: Wicket's `dontGoDeeper()`.
    pub fn skip_children(&mut self) {
        self.skips = true;
    }

    /// Visits no other component: Wicket's `stop()`.
    pub fn stop(&mut self) {
        self.stopped = true;
    }
}

/// What the visitor of a [handler](crate::EventContext::visit_children) does with the component it is called with, in
/// the Ajax answer, and how the visit goes on.
pub struct AnswerVisit<'a> {
    found: &'a Visited<'a>,
    wanted: &'a mut Wanted,
    visit: &'a mut Visit,
}

impl AnswerVisit<'_> {
    /// Renders the component in the answer too, as [`EventContext::add`](crate::EventContext::add) does: one the page
    /// does not show is left out, and one that writes no id on its element is an error in development.
    pub fn add(&mut self) {
        self.wanted.add(self.found.path().clone(), false);
    }

    /// Moves the focus to the component once the answer is applied, in place of where the handler or the visitor moved
    /// it before, as [`EventContext::focus`](crate::EventContext::focus) does.
    pub fn focus(&mut self) {
        self.wanted.focus(self.found.path().clone(), false);
    }

    /// Calls the function registered with the JavaScript client under `name` with `args` once the answer is applied,
    /// after the handler's calls, as [`EventContext::call`](crate::EventContext::call) does:
    /// `visit.call("highlight", vec![found.markup_id().into()])`.
    pub fn call(&mut self, name: impl Into<String>, args: Vec<serde_json::Value>) {
        self.wanted.call(Call {
            name: name.into(),
            args,
        });
    }

    /// Leaves out the components inside this one: Wicket's `dontGoDeeper()`.
    pub fn skip_children(&mut self) {
        self.visit.skip_children();
    }

    /// Visits no other component: Wicket's `stop()`.
    pub fn stop(&mut self) {
        self.visit.stop();
    }
}

/// A component as a visitor sees it (#1378): what it is and where, not the component itself, which its builder made.
#[derive(Clone, Copy)]
pub struct Visited<'v>(&'v dyn Seen);

impl<'v> Visited<'v> {
    /// Its path in the page.
    pub fn path(&self) -> &'v ComponentPath {
        self.0.path()
    }

    /// The `id` of its element: the template's when it wrote one, else the one Bails gives it, which the element
    /// carries only when it needs one (#140), as [`ComponentExt::with_markup_id`](crate::ComponentExt::with_markup_id)
    /// says.
    pub fn markup_id(&self) -> String {
        self.0.markup_id()
    }

    /// Whether it is a `T`, whatever the type parameters of either, as a Java class is compared: those of a component
    /// often cannot be written, as a closure's type. So `found.is::<Label<()>>()` says whether it is a
    /// [`Label`](crate::Label), of any model, and `found.is::<AddressPanel>()` whether it is the panel
    /// `#[template]` wrote the struct `AddressPanel` for, whatever its fields hold.
    ///
    /// A component with behaviors, or wrapped in another way, is of the type it wraps, so it is never a
    /// [`Decorated`](crate::Decorated): [`type_name`](Self::type_name) is compared. Fields of every type are told by
    /// [`is_field`](Self::is_field).
    pub fn is<T: ?Sized>(&self) -> bool {
        same_type(self.type_name(), type_name::<T>())
    }

    /// The name of its type, as [`Component::type_name`] gives it.
    pub fn type_name(&self) -> &'static str {
        self.0.type_name()
    }

    /// Whether it carries `handle` (#1373), given with [`ComponentExt::handle`](crate::ComponentExt::handle).
    pub fn carries(&self, handle: &Handle) -> bool {
        self.0.carries(*handle)
    }

    /// Whether it is a field of a form, of any type: Wicket's `FormComponent`.
    pub fn is_field(&self) -> bool {
        self.0.part() == Some(Part::Field)
    }

    /// Whether it is a form.
    pub fn is_form(&self) -> bool {
        self.0.part() == Some(Part::Form)
    }

    /// Whether it is a button that submits a form.
    pub fn is_submitter(&self) -> bool {
        self.0.part() == Some(Part::Submitter)
    }

    /// Whether the page shows it: it, the components around it and the enclosures it sits in (#158) are visible, as
    /// Wicket's `isVisibleInHierarchy()`. The components around it are asked from the one the visit started below, and
    /// in a handler from the page's root.
    pub fn is_visible(&self) -> bool {
        self.0.is_visible()
    }

    /// Whether it takes events: it is [visible](Self::is_visible), and it and the components around it are enabled, as
    /// Wicket's `isEnabledInHierarchy()`. `false` for one the page does not show, which is not asked.
    pub fn is_enabled(&self) -> bool {
        self.0.is_enabled()
    }

    /// Whether it is a field that must be filled now, by its own `required()` or by a
    /// [rule](crate::ComponentExt::required_when) of the state. `false` for one the page does not show, which is not
    /// asked.
    pub fn is_required(&self) -> bool {
        self.0.is_required()
    }
}

impl std::fmt::Debug for Visited<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Visited")
            .field("path", self.path())
            .field("type_name", &self.type_name())
            .finish()
    }
}

/// The visitor a handler gives.
pub(crate) type AnswerVisitor = Box<dyn FnMut(&Visited<'_>, &mut AnswerVisit<'_>) + Send + Sync>;

/// Visits what is below the components at `from`, in the tree of `root`, with a handler's `visitor`, which adds to
/// `wanted`. An error of kind [`Internal`](ErrorKind::Internal) when there is no component at one of them.
pub(crate) fn visit_for_answer<S>(
    root: &dyn Component<S>,
    state: &S,
    from: &[ComponentPath],
    visitor: &mut AnswerVisitor,
    wanted: &mut Wanted,
) -> Result<()> {
    let root = Place::new(root, Markup::empty(), state, ComponentPath::root(), None);
    let mut visit = Visit::default();
    // One inside another, as a handle given to both, is visited with it.
    let outermost = from
        .iter()
        .filter(|path| !from.iter().any(|around| around != *path && path.is_within(around)));
    for path in outermost {
        let segments: Vec<&str> = path.segments().collect();
        reach(&root, &segments, &mut |place| {
            walk(place, &mut visit, &mut |found, visit| {
                visitor(found, &mut AnswerVisit { found, wanted, visit });
            })
        })
        .unwrap_or_else(|| {
            Err(Error::new(
                ErrorKind::Internal,
                format!("the handler visits the components below `{path}`, but the page has no component there"),
            ))
        })?;
        if visit.stopped {
            break;
        }
    }
    Ok(())
}

/// A component in the tree, as the walk comes to it.
struct Place<'v, S> {
    component: &'v dyn Component<S>,
    markup: &'v Markup,
    state: &'v S,
    path: ComponentPath,
    /// The component around it, unless the walk starts here.
    around: Option<&'v Place<'v, S>>,
    /// What [`Seen::is_visible`] and [`Seen::is_enabled`] say, once they were asked.
    visible: OnceCell<bool>,
    enabled: OnceCell<bool>,
}

impl<'v, S> Place<'v, S> {
    fn new(
        component: &'v dyn Component<S>,
        markup: &'v Markup,
        state: &'v S,
        path: ComponentPath,
        around: Option<&'v Place<'v, S>>,
    ) -> Self {
        Self {
            component,
            markup,
            state,
            path,
            around,
            visible: OnceCell::new(),
            enabled: OnceCell::new(),
        }
    }

    /// The path of the child `id`.
    fn below(&self, id: &str) -> Result<ComponentPath> {
        self.path
            .child(id)
            .map_err(|error| Error::new(ErrorKind::Internal, format!("below `{}`: {error}", self.path)))
    }
}

/// What a component is to a form.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Form,
    Field,
    Submitter,
}

/// What [`Visited`] tells of a [`Place`], whatever the page's state.
trait Seen {
    fn path(&self) -> &ComponentPath;
    fn markup_id(&self) -> String;
    fn type_name(&self) -> &'static str;
    fn carries(&self, handle: Handle) -> bool;
    fn part(&self) -> Option<Part>;
    fn is_visible(&self) -> bool;
    fn is_enabled(&self) -> bool;
    fn is_required(&self) -> bool;
}

impl<S> Seen for Place<'_, S> {
    fn path(&self) -> &ComponentPath {
        &self.path
    }

    fn markup_id(&self) -> String {
        self.markup
            .element()
            .filter(|_| self.markup.has_tag())
            .and_then(|element| element.attribute("id"))
            .map_or_else(|| self.path.markup_id(), unescape)
    }

    fn type_name(&self) -> &'static str {
        self.component.type_name()
    }

    fn carries(&self, handle: Handle) -> bool {
        self.component.carries(handle)
    }

    fn part(&self) -> Option<Part> {
        self.component.form_part().map(|part| match part {
            FormPart::Form(_) => Part::Form,
            FormPart::Field(_) => Part::Field,
            FormPart::Button(_) => Part::Submitter,
        })
    }

    fn is_visible(&self) -> bool {
        *self.visible.get_or_init(|| {
            // Outer ones first: a hidden component's children may not bear the question, as in every other walk.
            self.around.is_none_or(|around| {
                around.is_visible()
                    && shown(
                        around.component,
                        around.path.as_str(),
                        around.markup,
                        self.markup,
                        self.state,
                    )
            }) && configure::visible(self.component, self.path.as_str(), self.state)
        })
    }

    fn is_enabled(&self) -> bool {
        *self.enabled.get_or_init(|| {
            self.is_visible()
                && self.around.is_none_or(Seen::is_enabled)
                && configure::usable(self.component, self.path.as_str(), self.state)
        })
    }

    fn is_required(&self) -> bool {
        self.is_visible()
            && (self.component.is_required(self.state)
                || matches!(self.component.form_part(), Some(FormPart::Field(field)) if field.always_required()))
    }
}

/// Calls `visitor` with each component below `place`, outer ones first, until it stops the visit.
fn walk<S>(place: &Place<'_, S>, visit: &mut Visit, visitor: &mut dyn FnMut(&Visited<'_>, &mut Visit)) -> Result<()> {
    let _asked = configure::mark(place.markup, place.path.as_str());
    let walked = place
        .component
        .for_each_child(place.markup, place.state, &mut |id, child| {
            let path = place.below(id)?;
            let below = Place::new(child.component(), child.markup(), place.state, path, Some(place));
            visit.skips = false;
            visitor(&Visited(&below), visit);
            if !visit.stopped && !visit.skips {
                walk(&below, visit, visitor)?;
            }
            if visit.stopped {
                // An error ends the loop over the children, so a long list builds no more rows.
                return Err(Error::new(ErrorKind::Internal, "the visitor stopped"));
            }
            Ok(())
        });
    if visit.stopped { Ok(()) } else { walked }
}

/// Calls `f` with the component at `rest` below `place`; `None` when there is none.
fn reach<S, R>(place: &Place<'_, S>, rest: &[&str], f: &mut dyn FnMut(&Place<'_, S>) -> R) -> Option<R> {
    let Some((id, rest)) = rest.split_first() else {
        return Some(f(place));
    };
    let child = configure::asking(place.markup, place.path.as_str(), || {
        place.component.child(place.markup, place.state, id)
    })?;
    let path = place.below(id).ok()?;
    let below = Place::new(child.component(), child.markup(), place.state, path, Some(place));
    reach(&below, rest, f)
}

/// Whether `own`, the name a component gives its type, is that of the type named `asked`, without the parameters of
/// either. A component may give a name without a path, which is then the type's own.
pub fn same_type(own: &str, asked: &str) -> bool {
    let (own, asked) = (without_parameters(own), without_parameters(asked));
    own == asked || (!own.contains("::") && asked.rsplit("::").next() == Some(own))
}

/// The name of a type without its parameters: `bails::components::Label` of `bails::components::Label<…>`. What is
/// before them may have some too, as the name of a type written inside a trait's method.
pub fn without_parameters(name: &str) -> &str {
    if !name.ends_with('>') {
        return name;
    }
    let bytes = name.as_bytes();
    let mut depth = 0_usize;
    for (at, byte) in bytes.iter().enumerate().rev() {
        match byte {
            // Not the arrow of a function's type.
            b'>' if at == 0 || bytes[at - 1] != b'-' => depth += 1,
            b'<' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return &name[..at];
                }
            }
            _ => {}
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::{same_type, without_parameters};

    #[test]
    fn a_type_is_named_without_its_parameters() {
        for (name, own) in [
            ("shop::Cart", "shop::Cart"),
            ("shop::Label<shop::build::{{closure}}>", "shop::Label"),
            ("shop::Label<shop::Lens<shop::Cart, u32>>", "shop::Label"),
            ("shop::Label<fn(&shop::Cart) -> alloc::vec::Vec<u32>>", "shop::Label"),
            (
                "<shop::Page<u8> as bails::Page>::build::Row",
                "<shop::Page<u8> as bails::Page>::build::Row",
            ),
            (
                "<shop::Page<u8> as bails::Page>::build::Row<u32>",
                "<shop::Page<u8> as bails::Page>::build::Row",
            ),
        ] {
            assert_eq!(without_parameters(name), own, "{name}");
        }
    }

    #[test]
    fn types_are_the_same_whatever_their_parameters() {
        assert!(same_type("shop::Label<u8>", "shop::Label<()>"));
        assert!(!same_type("shop::Label<u8>", "shop::Link<u8>"));
        assert!(!same_type("shop::Label<u8>", "store::Label<u8>"));
        assert!(!same_type("<A as Page>::build::Row", "<B as Page>::build::Row"));
        // A component that names its type without a path.
        assert!(same_type("CodeEditor", "widgets::code_editor::CodeEditor<(), ()>"));
        assert!(!same_type("CodeEditor", "widgets::TextEditor<()>"));
    }
}

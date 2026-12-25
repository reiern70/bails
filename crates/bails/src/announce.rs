//! Announcements between the components of a page (#185), as Wicket's events, `send` and `onEvent`: a component
//! announces a payload of a type of the application's, and the components that listen for that type hear it, in the
//! same request, and update themselves, without either knowing the other.
//!
//! A panel that saves a record announces it; a summary next to it, written by someone else, hears it and asks to be
//! rendered again in the Ajax answer:
//!
//! ```
//! use bails::{Component, ComponentExt, Container, Label, Link, Page, PageContext, Result, template};
//! use serde::{Deserialize, Serialize};
//!
//! // <a href="#" bails:id="save">Save</a> <p bails:id="summary">Saved <span bails:id="count">0</span></p>
//! #[template("tests/templates/announced.html")]
//! struct ShopView;
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Shop {
//!     saved: u32,
//! }
//!
//! /// What the save announces: a type of the application's.
//! struct Saved {
//!     name: String,
//! }
//!
//! struct ShopPage;
//!
//! impl Page for ShopPage {
//!     type Params = ();
//!     type State = Shop;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
//!         Ok(Shop::default())
//!     }
//!
//!     fn build(_shop: &Shop) -> Box<dyn Component<Shop>> {
//!         Box::new(ShopView {
//!             // Knows nothing of the summary.
//!             save: Link::new(|_: &mut Shop, cx| {
//!                 cx.announce(Saved { name: "Tea".to_owned() });
//!                 cx.keep_page();
//!             }),
//!             // Knows nothing of the link.
//!             summary: Container::new(shop_view::Summary {
//!                 count: Label::new(|shop: &Shop| shop.saved),
//!             })
//!             .on_announce(|saved: &Saved, shop: &mut Shop, cx| {
//!                 shop.saved += 1;
//!                 cx.info(format!("{} saved.", saved.name));
//!                 cx.add(cx.path().clone());
//!             }),
//!         })
//!     }
//! }
//! ```
//!
//! # Announcing
//!
//! A handler announces with [`EventContext::announce`], to the whole page, or [`EventContext::announce_to`], to the
//! part of the page a [`Reach`] names. The payload is any type that is `Send + Sync + 'static`; the listeners get it
//! by reference. The component that announces is the one the handler's context acts for: the link whose handler runs,
//! the button of a form whose submit runs its handler, or the listener that announces again. A payload no one hears
//! is fine.
//!
//! The payload never comes from the browser: it is a value the server's code makes while it handles the event, and it
//! is dropped with the request. Nothing of it goes into the page's state, its URL or its answer, unless a listener
//! puts it there, and the Ajax protocol does not change.
//!
//! # Listening
//!
//! A component listens for the payloads of a type `T` with [`ComponentExt::on_announce`](crate::ComponentExt::on_announce), whose handler gets the
//! payload, the state and the context, as an Ajax behavior's handler does: any component, a template's struct too, so
//! a page listens with its root. A component written by hand listens in its
//! [`Component::on_announcement`]: it calls [`Announcement::hear`] once for each type it listens for. The application
//! listens with [`AppBuilder::on_announce`](crate::AppBuilder::on_announce), for every page, without its state.
//!
//! A listener's context acts for the listener: its [path](EventContext::path) is the listener's, its texts are found
//! as its own events' are, its [field name](EventContext::field_name) is its own, and it reads what the components
//! around it give ([`EventContext::given`], #230), asked on the way down to it as it hears. It changes the state
//! through its lenses, [adds](EventContext::add) the components to render again, itself among them, which keeps the
//! page as a handler's [`add`](EventContext::add) does, adds messages, calls the client's functions, pushes, redirects,
//! and may announce again. Whatever a listener asks for joins what the handler asked for: the Ajax answer updates the
//! components that both added. A handler that adds nothing, so that the browser loads the page's new version, gets an
//! answer that updates components alone once a listener adds one; [adding](EventContext::add) the page's root, the
//! empty path, still loads it whole.
//!
//! Listeners are synchronous, as handlers are. What a page shows of its database is [loaded](crate::DataPage::load)
//! again from the state once the event is handled, before the answer renders, so a listener that shows the data asks
//! to be rendered again and finds it fresh.
//!
//! # When and in which order
//!
//! In the same request, once the handler of the event is done, a form's processing included (#9, #163), and before
//! the state is kept and the answer written. Announcements are heard one after the other, in the order they were made:
//! those the listeners make go after the ones already made, so the handler's are all heard first. Who hears an
//! announcement is found when its turn comes, from the state as it is then; each listener is then asked in turn, with
//! the state as the listeners before it left it.
//!
//! The [`Reach`] says who hears, and in which order:
//!
//! | Reach | Who hears, in order |
//! |---|---|
//! | [`Page`](Reach::Page) | The application's listeners, then every component of the page in the order of its markup, each before the components inside it: the root first, the announcer too |
//! | [`PageInnermostFirst`](Reach::PageInnermostFirst) | Every component of the page, those inside a component before it, in the order of the markup: the root last, then the application's listeners |
//! | [`Ancestors`](Reach::Ancestors) | The components around the announcer, from its parent up to the root, then the application's listeners |
//! | [`Descendants`](Reach::Descendants) | The components inside the announcer, as [`Page`](Reach::Page) orders them |
//! | [`Within`](Reach::Within) | The component at a path and those inside it, as [`Page`](Reach::Page) orders them |
//! | [`Component`](Reach::Component) | The component at a path alone; none when there is none |
//! | [`WithinHandle`](Reach::WithinHandle) | The component that carries a [`Handle`] and those inside it, as [`Page`](Reach::Page) orders them |
//! | [`Handle`](Reach::Handle) | The component that carries a [`Handle`] alone |
//!
//! Of several components that carry the handle, as the rows of a list, those nearest to the one that announces hear
//! (#1374); when none does, the event fails, as [adding](EventContext::add) it would.
//!
//! A component that is hidden or disabled hears nothing, nor do the components inside it: the rule of their own events.
//! The rows of a [`ListView`](crate::ListView), a [`RepeatingView`](crate::RepeatingView) or a data table hear as any
//! component does, each with its row's path: the rows the state has once the handler is done, of the table's current
//! page. A form inside another one is a component like any other: its fields hear as any component, whatever its
//! processing.
//!
//! # Errors and loops
//!
//! A listener's [`hear`](Announcement::hear) handler that gives an error fails the event, as a handler's error does:
//! nothing is kept of what it or the handler changed, nothing is pushed, and the error is answered. The listeners
//! after it are not asked.
//!
//! Listeners that announce again could go round for ever, so an event takes at most [`MAX_ANNOUNCEMENTS`]
//! announcements, each at most [`MAX_ANNOUNCE_DEPTH`] deep: the handler's are 1 deep, those its listeners make 2, and
//! so on. Past either, the event fails with an error of kind [`Internal`](ErrorKind::Internal) that names the payload's
//! type and the component that announced it.
//!
//! After a form refused its input (#9), what its refusal's handlers announced is heard too, and what the listeners
//! change in the state goes with the input, as what those handlers change does.
//!
//! # Every Ajax answer
//!
//! An application that asks for it with [`AppBuilder::announce_ajax_answers`](crate::AppBuilder::announce_ajax_answers)
//! has Bails announce an [`AjaxAnswer`] to the page as each Ajax answer that updates components is made (#1404), as
//! Wicket broadcasts its `AjaxRequestTarget`: a component that shows what any event may change, a feedback panel, a
//! cart's count, a status line, adds itself to every such answer, without the handlers knowing it.
//!
//! ```
//! use bails::{AjaxAnswer, App, ComponentExt, Label};
//!
//! struct Cart {
//!     items: Vec<String>,
//! }
//!
//! let count = Label::new(|cart: &Cart| cart.items.len())
//!     .with_markup_id()
//!     .on_announce(|_: &AjaxAnswer, _cart: &mut Cart, cx| cx.add_self());
//!
//! let app = App::builder().announce_ajax_answers(true).build();
//! ```
//!
//! It comes for every event that comes by Ajax, a link's click, a behavior's, a form's submit, a timer, an event over
//! the page's socket, a push's topic, once the handler is done and its announcements were heard, after them, and only
//! when the answer updates components: not when the browser loads the page's new version, which renders every
//! component anyway, nor when it goes elsewhere. So a listener that adds itself never turns an answer that would load
//! the page into one that updates the listener alone. The listeners hear it as any announcement to the
//! [page](Reach::Page), and may change the state too.
//!
//! # Without JavaScript
//!
//! An event that comes without the JavaScript client (#131) is heard the same way; the browser then loads the page's
//! new version whole, as after any such event, so the components that listeners add are rendered with it.
//!
//! # Cost
//!
//! A request whose handlers announce nothing pays nothing, and so does one of an application that does not ask for
//! [every Ajax answer](self#every-ajax-answer). An announcement to the page walks the visible and enabled
//! components once, as a form's submit walks its fields, to find who hears it, and then goes down to each listener.
//!
//! Wicket's event sinks also include the session and the request cycle; Bails has the components, the page's root
//! and the application. Lifecycle hooks of sessions and requests are [#181](https://github.com/reiern70/bails/issues/181).

use std::any::{Any, TypeId, type_name};
use std::collections::VecDeque;

use crate::component::shown;
use crate::form::FormPart;
use crate::given::{Gifts, Given};
use crate::handle::Handle;
use crate::hooks::nearest_carriers;
use crate::text::Scope;
use crate::{Component, ComponentPath, Error, ErrorKind, EventContext, Markup, Result};

/// How deep announcements go: the handler's are 1 deep, those their listeners make 2, and so on. An announcement
/// deeper than this fails the event (see [Errors and loops](self#errors-and-loops)).
pub const MAX_ANNOUNCE_DEPTH: usize = 8;

/// How many announcements an event makes, its handler's and its listeners' together. One more fails the event (see
/// [Errors and loops](self#errors-and-loops)).
pub const MAX_ANNOUNCEMENTS: usize = 64;

/// What Bails announces to the page as an Ajax answer that updates components is made, when the application asks for
/// it with [`AppBuilder::announce_ajax_answers`](crate::AppBuilder::announce_ajax_answers) (#1404): see
/// [Every Ajax answer](self#every-ajax-answer). Wicket's `AjaxRequestTarget` as an event's payload; the listener's
/// context is the target, as for any announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AjaxAnswer {
    event: String,
    path: ComponentPath,
}

impl AjaxAnswer {
    pub(crate) fn new(event: &str, path: &ComponentPath) -> Self {
        Self {
            event: event.to_owned(),
            path: path.clone(),
        }
    }

    /// The name of the event answered: `click`, `submit`, `change`, or a script's, or `push` for the topic a push fired.
    pub fn event(&self) -> &str {
        &self.event
    }

    /// The path of the component the event was sent to.
    pub fn path(&self) -> &ComponentPath {
        &self.path
    }
}

/// Who hears an announcement, and in which order: see [the module](self#when-and-in-which-order).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reach {
    /// The application's listeners, then every component of the page, each before the components inside it, in the
    /// order of the markup, the one that announces too: Wicket's `Broadcast.BREADTH` from the application.
    Page,
    /// Every component of the page, the components inside each before it, in the order of the markup, the root last,
    /// then the application's listeners: Wicket's `Broadcast.DEPTH` from the page.
    PageInnermostFirst,
    /// The components around the one that announces, from its parent up to the page's root, then the application's
    /// listeners: Wicket's `Broadcast.BUBBLE`, without the sender itself.
    Ancestors,
    /// The components inside the one that announces, each before those inside it, in the order of the markup.
    Descendants,
    /// The component at the path and the components inside it, each before those inside it, in the order of the
    /// markup: Wicket's `Broadcast.BREADTH` from a component.
    Within(ComponentPath),
    /// The component at the path alone: Wicket's `Broadcast.EXACT`.
    Component(ComponentPath),
    /// [`Within`](Self::Within), by a handle (#1374): the component that carries it, wherever it is, and those inside
    /// it.
    WithinHandle(Handle),
    /// [`Component`](Self::Component), by a handle (#1374): the component that carries it alone, wherever it is.
    ///
    /// ```
    /// use bails::{Handle, Link, Reach};
    ///
    /// # struct Shop;
    /// struct Saved;
    ///
    /// // Given to the summary with `.handle(summary)`.
    /// let summary = Handle::new();
    /// let save = Link::new(move |_: &mut Shop, cx| cx.announce_to(Reach::Handle(summary), Saved));
    /// # fn of<C: bails::Component<Shop>>(_: C) {}
    /// # of(save);
    /// ```
    Handle(Handle),
}

/// An announcement as a component's [`on_announcement`](Component::on_announcement) gets it: the component calls
/// [`hear`](Self::hear) with a handler for each type of payload it listens for, and the handler runs when the
/// announcement's payload is of that type.
///
/// Bails also asks each component whether it hears an announcement, without delivering it, to find who hears it: the
/// handlers then do not run. So `on_announcement` calls `hear` the same way each time, and leaves the work to its handlers.
pub struct Announcement<'h, S> {
    payload: &'h (dyn Any + Send + Sync),
    /// Where the handlers run: the state and the context of the listener; `None` while Bails only asks.
    to: Option<&'h mut dyn Hear<S>>,
    heard: bool,
    result: Result<()>,
}

impl<'h, S> Announcement<'h, S> {
    fn asking(payload: &'h (dyn Any + Send + Sync)) -> Self {
        Self {
            payload,
            to: None,
            heard: false,
            result: Ok(()),
        }
    }

    /// Runs `handler` with the payload, the state and the listener's context when the payload is a `T`, unless a
    /// handler before failed. A handler's error fails the event, as a handler's of an event does: see
    /// [Errors and loops](self#errors-and-loops).
    ///
    /// ```
    /// use bails::{Announcement, Component, EventContext, Markup, RenderContext, Result};
    ///
    /// struct Saved(String);
    ///
    /// struct Last;
    ///
    /// impl Component<Vec<String>> for Last {
    ///     fn render(&self, markup: &Markup, names: &Vec<String>, cx: &mut RenderContext<'_>) -> Result<()> {
    ///         cx.open_tag(markup);
    ///         cx.out().text(names.last().map_or("", String::as_str));
    ///         cx.close_tag(markup);
    ///         Ok(())
    ///     }
    ///
    ///     fn on_announcement(&self, announcement: &mut Announcement<'_, Vec<String>>) {
    ///         announcement.hear(|saved: &Saved, names: &mut Vec<String>, cx: &mut EventContext<'_>| {
    ///             names.push(saved.0.clone());
    ///             cx.add(cx.path().clone());
    ///             Ok(())
    ///         });
    ///     }
    /// }
    /// ```
    pub fn hear<T: 'static>(&mut self, handler: impl FnOnce(&T, &mut S, &mut EventContext<'_>) -> Result<()>) {
        let payload: &'h (dyn Any + Send + Sync) = self.payload;
        let Some(payload) = payload.downcast_ref::<T>() else {
            return;
        };
        self.heard = true;
        if self.result.is_err() {
            return;
        }
        if let Some(to) = self.to.as_deref_mut() {
            let mut handler = Some(handler);
            self.result = to.hear(&mut |state, cx| match handler.take() {
                Some(handler) => handler(payload, state, cx),
                None => Ok(()),
            });
        }
    }

    /// Lets `f` pass the announcement on to a component of another state, `R`, which `map` finds in this one: for a
    /// component that holds another one of a part of its state, as [`InState`](crate::InState) holds one of the
    /// page's state within its [`Loaded`](crate::Loaded) data. While `map` finds nothing, the inner component's
    /// handlers do not run.
    pub fn within<R>(&mut self, map: impl FnMut(&mut S) -> Option<&mut R>, f: impl FnOnce(&mut Announcement<'_, R>)) {
        if self.result.is_err() {
            return;
        }
        let mut mapped;
        let to: Option<&mut dyn Hear<R>> = match self.to.as_deref_mut() {
            Some(outer) => {
                mapped = Mapped { outer, map };
                Some(&mut mapped)
            }
            None => None,
        };
        let mut inner = Announcement {
            payload: self.payload,
            to,
            heard: false,
            result: Ok(()),
        };
        f(&mut inner);
        self.heard |= inner.heard;
        self.result = inner.result;
    }

    /// Lets `f` hear the announcement as this one, its handlers running only in a state for which `when` is true.
    pub(crate) fn hear_when(&mut self, when: impl Fn(&S) -> bool, f: impl FnOnce(&mut Announcement<'_, S>)) {
        self.within(|state| when(state).then_some(state), f);
    }
}

/// Where an announcement's handlers run.
trait Hear<S> {
    fn hear(&mut self, handler: &mut dyn FnMut(&mut S, &mut EventContext<'_>) -> Result<()>) -> Result<()>;
}

/// A listener's state and context.
struct Delivering<'a, 'r, S> {
    state: &'a mut S,
    cx: &'a mut EventContext<'r>,
}

impl<S> Hear<S> for Delivering<'_, '_, S> {
    fn hear(&mut self, handler: &mut dyn FnMut(&mut S, &mut EventContext<'_>) -> Result<()>) -> Result<()> {
        handler(self.state, self.cx)
    }
}

/// The part of the state `map` finds, for a component of it.
struct Mapped<'a, S, F> {
    outer: &'a mut dyn Hear<S>,
    map: F,
}

impl<S, R, F> Hear<R> for Mapped<'_, S, F>
where
    F: FnMut(&mut S) -> Option<&mut R>,
{
    fn hear(&mut self, handler: &mut dyn FnMut(&mut R, &mut EventContext<'_>) -> Result<()>) -> Result<()> {
        let map = &mut self.map;
        self.outer.hear(&mut |state, cx| match map(state) {
            Some(inner) => handler(inner, cx),
            None => Ok(()),
        })
    }
}

/// What [`AppBuilder::on_announce`](crate::AppBuilder::on_announce) adds: a listener of the application's, of the
/// payloads of one type.
pub(crate) struct AppListener {
    kind: TypeId,
    hear: Box<AppHandler>,
}

/// What an application's listener runs with an announcement's payload, whatever its type.
type AppHandler = dyn Fn(&(dyn Any + Send + Sync), &mut EventContext<'_>) + Send + Sync;

impl AppListener {
    pub(crate) fn new<T, F>(handler: F) -> Self
    where
        T: Send + Sync + 'static,
        F: Fn(&T, &mut EventContext<'_>) + Send + Sync + 'static,
    {
        Self {
            kind: TypeId::of::<T>(),
            hear: Box::new(move |payload, cx| {
                if let Some(payload) = payload.downcast_ref::<T>() {
                    handler(payload, cx);
                }
            }),
        }
    }
}

/// An announcement waiting for its turn.
struct Queued {
    payload: Box<dyn Any + Send + Sync>,
    kind: TypeId,
    reach: Reach,
    /// The component that announced it.
    by: ComponentPath,
    depth: usize,
}

/// The announcements of an event, which its context keeps.
#[derive(Default)]
pub(crate) struct Announcements {
    queue: VecDeque<Queued>,
    /// How deep the announcement being heard is: 0 while the event's handler runs.
    depth: usize,
    /// How many were made.
    count: usize,
    /// Why the last one made was refused: too deep, or too many.
    refused: Option<Error>,
}

impl Announcements {
    /// Queues `payload`, which the component at `by` announces to `reach`, unless it goes too deep or makes too many.
    pub(crate) fn push<T: Send + Sync + 'static>(&mut self, reach: Reach, payload: T, by: &ComponentPath) {
        if self.refused.is_some() {
            return;
        }
        self.count += 1;
        let depth = self.depth + 1;
        let type_name = type_name::<T>();
        let refusal = if depth > MAX_ANNOUNCE_DEPTH {
            Some(format!(
                "the component at `{by}` announced a `{type_name}` {depth} deep, past the {MAX_ANNOUNCE_DEPTH} \
                 announcements may go: its listeners announce in a loop"
            ))
        } else if self.count > MAX_ANNOUNCEMENTS {
            Some(format!(
                "the component at `{by}` announced a `{type_name}`, past the {MAX_ANNOUNCEMENTS} announcements an \
                 event may make: its listeners announce in a loop"
            ))
        } else {
            None
        };
        if let Some(refusal) = refusal {
            self.refused = Some(Error::new(ErrorKind::Internal, refusal));
            return;
        }
        self.queue.push_back(Queued {
            payload: Box::new(payload),
            kind: TypeId::of::<T>(),
            reach,
            by: by.clone(),
            depth,
        });
    }

    /// The next announcement to hear, or why the last one made was refused.
    fn next(&mut self) -> Result<Option<Queued>> {
        if let Some(error) = self.refused.take() {
            return Err(error);
        }
        let next = self.queue.pop_front();
        if let Some(queued) = &next {
            self.depth = queued.depth;
        }
        Ok(next)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty() && self.refused.is_none()
    }
}

/// Who hears an announcement.
enum Hearer {
    App,
    Component(ComponentPath),
}

/// Has the listeners of the page whose tree is `root`, and the application's, `app`, hear what the event's handler
/// announced, and what they announce in turn; see [When and in which order](self#when-and-in-which-order).
pub(crate) fn deliver<S>(
    root: &dyn Component<S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
    app: &[AppListener],
) -> Result<()> {
    if cx.announcements().is_empty() {
        return Ok(());
    }
    let announcer = cx.act_for(ComponentPath::root(), Scope::default(), None, Gifts::new());
    let result = deliver_all(root, state, cx, app);
    cx.act_again(announcer);
    cx.announcements().depth = 0;
    result
}

fn deliver_all<S>(
    root: &dyn Component<S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
    app: &[AppListener],
) -> Result<()> {
    while let Some(queued) = cx.announcements().next()? {
        let payload: &(dyn Any + Send + Sync) = queued.payload.as_ref();
        for hearer in hearers(root, state, &queued, app)? {
            match hearer {
                Hearer::App => {
                    // The application's listeners act for the page's root.
                    let before = cx.act_for(ComponentPath::root(), Scope::default(), None, Gifts::new());
                    for listener in app.iter().filter(|listener| listener.kind == queued.kind) {
                        (listener.hear)(payload, cx);
                    }
                    cx.act_again(before);
                }
                Hearer::Component(path) => deliver_to(root, state, cx, &path, payload)?,
            }
            // The listener may have changed what the configure steps hang on (#765).
            crate::configure::forget();
        }
    }
    Ok(())
}

/// Who hears `queued`, in order, from the state as it is now.
fn hearers<S>(root: &dyn Component<S>, state: &S, queued: &Queued, app: &[AppListener]) -> Result<Vec<Hearer>> {
    let payload: &(dyn Any + Send + Sync) = queued.payload.as_ref();
    let app_hears = app.iter().any(|listener| listener.kind == queued.kind);
    let mut found = Vec::new();
    match &queued.reach {
        Reach::Page => {
            if app_hears {
                found.push(Hearer::App);
            }
            walk(
                root,
                Markup::empty(),
                state,
                &ComponentPath::root(),
                payload,
                Order::OuterFirst,
                true,
                &mut found,
            )?;
        }
        Reach::PageInnermostFirst => {
            walk(
                root,
                Markup::empty(),
                state,
                &ComponentPath::root(),
                payload,
                Order::InnerFirst,
                true,
                &mut found,
            )?;
            if app_hears {
                found.push(Hearer::App);
            }
        }
        Reach::Ancestors => {
            found.extend(queued.by.ancestors().skip(1).map(Hearer::Component));
            if app_hears {
                found.push(Hearer::App);
            }
        }
        Reach::Descendants => within(root, state, &queued.by, payload, false, &mut found)?,
        Reach::Within(path) => within(root, state, path, payload, true, &mut found)?,
        Reach::Component(path) => found.push(Hearer::Component(path.clone())),
        Reach::WithinHandle(handle) => {
            let nearest = handle.nearest(&nearest_carriers(root, state, *handle, &queued.by)?, &queued.by)?;
            // One inside another hears with it, once.
            for path in nearest
                .iter()
                .filter(|path| !nearest.iter().any(|around| around != *path && path.is_within(around)))
            {
                within(root, state, path, payload, true, &mut found)?;
            }
        }
        Reach::Handle(handle) => {
            let nearest = handle.nearest(&nearest_carriers(root, state, *handle, &queued.by)?, &queued.by)?;
            found.extend(nearest.into_iter().map(Hearer::Component));
        }
    }
    Ok(found)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    OuterFirst,
    InnerFirst,
}

/// Finds who hears `payload` among the components inside the one at `path`, and that one too when `itself`.
fn within<S>(
    root: &dyn Component<S>,
    state: &S,
    path: &ComponentPath,
    payload: &(dyn Any + Send + Sync),
    itself: bool,
    found: &mut Vec<Hearer>,
) -> Result<()> {
    let segments: Vec<&str> = path.segments().collect();
    find(
        root,
        Markup::empty(),
        state,
        path,
        &segments,
        &mut |component, markup| {
            walk(
                component,
                markup,
                state,
                path,
                payload,
                Order::OuterFirst,
                itself,
                found,
            )
        },
    )
    .unwrap_or(Ok(()))
}

/// Calls `f` with the component at `rest` below `component`, and its markup, when it is there, visible and enabled,
/// and so are those around it.
fn find<S, R>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    rest: &[&str],
    f: &mut dyn FnMut(&dyn Component<S>, &Markup) -> R,
) -> Option<R> {
    let here = path.prefix(path.depth() - rest.len());
    if !crate::configure::usable(component, here, state) {
        return None;
    }
    match rest.split_first() {
        None => Some(f(component, markup)),
        Some((id, rest)) => {
            let child = crate::configure::asking(markup, here, || component.child(markup, state, id))
                .filter(|child| shown(component, here, markup, child.markup(), state))?;
            find(child.component(), child.markup(), state, path, rest, f)
        }
    }
}

/// Finds who hears `payload` in `component`, at `path`, and the components inside it, in `order`; `component` itself
/// only when `itself`. Nobody hears in a component that is hidden or disabled.
#[allow(clippy::too_many_arguments)]
fn walk<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    path: &ComponentPath,
    payload: &(dyn Any + Send + Sync),
    order: Order,
    itself: bool,
    found: &mut Vec<Hearer>,
) -> Result<()> {
    if !crate::configure::usable(component, path.as_str(), state) {
        return Ok(());
    }
    let hears = itself && {
        let mut asked = Announcement::asking(payload);
        component.on_announcement(&mut asked);
        asked.heard
    };
    if hears && order == Order::OuterFirst {
        found.push(Hearer::Component(path.clone()));
    }
    crate::configure::asking(markup, path.as_str(), || {
        component.for_each_child(markup, state, &mut |id, child| {
            if !shown(component, path.as_str(), markup, child.markup(), state) {
                return Ok(());
            }
            let path = path
                .child(id)
                .map_err(|error| Error::new(ErrorKind::Internal, format!("below `{path}`: {error}")))?;
            walk(
                child.component(),
                child.markup(),
                state,
                &path,
                payload,
                order,
                true,
                found,
            )
        })
    })?;
    if hears && order == Order::InnerFirst {
        found.push(Hearer::Component(path.clone()));
    }
    Ok(())
}

/// Has the component at `path` hear `payload`, when it is there, visible and enabled, and so are those around it, with
/// its context acting for it.
fn deliver_to<S>(
    root: &dyn Component<S>,
    state: &mut S,
    cx: &mut EventContext<'_>,
    path: &ComponentPath,
    payload: &(dyn Any + Send + Sync),
) -> Result<()> {
    let segments: Vec<&str> = path.segments().collect();
    let mut way = Way {
        scope: Scope::default(),
        form: None,
        depth: 0,
        given: Gifts::new(),
    };
    reach(
        root,
        Markup::empty(),
        state,
        path,
        &segments,
        &mut way,
        &mut |component, state, way| {
            let before = cx.act_for(path.clone(), way.scope, way.form, way.given);
            let mut to = Delivering { state, cx: &mut *cx };
            let mut announcement = Announcement {
                payload,
                to: Some(&mut to),
                heard: false,
                result: Ok(()),
            };
            component.on_announcement(&mut announcement);
            let result = announcement.result;
            cx.act_again(before);
            result
        },
    )
}

/// What the way down to a listener finds: the templates it sits in, the depth of the outermost form around it, which
/// names its fields, and what the components around it give, its own included (#230), as an event's dispatch finds
/// them.
struct Way {
    scope: Scope,
    form: Option<usize>,
    depth: usize,
    given: Gifts,
}

/// What runs with the listener the way down reaches.
type Reached<'f, S> = dyn FnMut(&dyn Component<S>, &mut S, Way) -> Result<()> + 'f;

fn reach<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &mut S,
    path: &ComponentPath,
    rest: &[&str],
    way: &mut Way,
    f: &mut Reached<'_, S>,
) -> Result<()> {
    let here = path.prefix(path.depth() - rest.len());
    if !crate::configure::usable(component, here, state) {
        return Ok(());
    }
    component.provide(state, &mut Given::new(&mut way.given, way.depth));
    match rest.split_first() {
        None => f(
            component,
            state,
            Way {
                scope: std::mem::take(&mut way.scope),
                form: way.form,
                depth: way.depth,
                given: std::mem::take(&mut way.given),
            },
        ),
        Some((id, rest)) => {
            let Some(child) = crate::configure::asking(markup, here, || component.child(markup, state, id))
                .filter(|child| shown(component, here, markup, child.markup(), state))
            else {
                return Ok(());
            };
            if way.form.is_none() && matches!(component.form_part(), Some(FormPart::Form(_))) {
                way.form = Some(way.depth);
            }
            way.scope.down(markup, child.markup());
            way.depth += 1;
            reach(child.component(), child.markup(), state, path, rest, way, f)
        }
    }
}

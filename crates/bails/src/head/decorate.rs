//! The application's head items, added to every page or to some (#182), and the decorators that see and change all the
//! items of a page, or of an Ajax answer, before they are written.

use std::any::{TypeId, type_name};
use std::collections::HashSet;
use std::fmt;
use std::sync::Mutex;

#[cfg(test)]
use super::CrossOrigin;
use super::needs::{Asked, Forms};
use super::place::{fill, place_shown};
use super::{Head, HeadItem, HeadKind, HeadMarkup};
use crate::app::base::BasePath;
use crate::app::routes::{Route, is_bails_path, parse_prefix};
use crate::asset::{AssetNeeds, Bundles};
use crate::{DataPage, Error, ErrorKind, HtmlWriter, Mode, PageContext, Result};

/// A head item the application adds to every page, or to some, and to their Ajax answers
/// ([`AppBuilder::head`](crate::AppBuilder::head)): a style sheet, a script, an icon or a `<meta>` that no page then
/// writes itself.
///
/// It comes before the items the components ask for, or after them with
/// [`after_components`](Self::after_components). With [`on_page`](Self::on_page) or [`under`](Self::under), it goes
/// only to the pages of those types or mounted under those paths: the page the request was routed to, never the
/// request's URL as a string. Pages without either get it all.
///
/// ```
/// use bails::head::{GlobalHeadItem, HeadItem, LinkRel};
///
/// let app = bails::App::builder()
///     .head(HeadItem::meta("theme-color", "#1f2a5c"))
///     .head(HeadItem::link(LinkRel::Icon, "/favicon.svg"))
///     .head(GlobalHeadItem::new(HeadItem::style("/assets/admin-5d41402a.css")).under("/admin"))
///     .build();
/// ```
#[derive(Clone, Debug)]
pub struct GlobalHeadItem {
    item: HeadItem,
    after: bool,
    pages: Vec<(TypeId, &'static str)>,
    under: Vec<String>,
}

impl GlobalHeadItem {
    /// `item`, on every page, before the components' items.
    pub fn new(item: HeadItem) -> Self {
        Self {
            item,
            after: false,
            pages: Vec::new(),
            under: Vec::new(),
        }
    }

    /// After the items the components ask for, not before them.
    pub fn after_components(mut self) -> Self {
        self.after = true;
        self
    }

    /// Goes to the pages of type `P` too, and only to the pages this item names so: the type the request was routed
    /// to.
    pub fn on_page<P: DataPage>(mut self) -> Self {
        self.pages.push((TypeId::of::<P>(), type_name::<P>()));
        self
    }

    /// Goes to the pages mounted under `path` too, and only to the pages this item names so: `/admin` names the pages
    /// mounted at `/admin`, `/admin/users` or `/admin/{id}`, not those at `/administration`, nor one mounted at
    /// `/{section}/users`, which a request for `/admin/users` may reach. `path` is matched against the paths the
    /// pages are mounted at, a whole segment at a time; it has no `{…}` segment.
    ///
    /// The application refuses to start when `path` is malformed.
    pub fn under(mut self, path: impl Into<String>) -> Self {
        self.under.push(path.into());
        self
    }

    /// The item.
    pub fn item(&self) -> &HeadItem {
        &self.item
    }

    /// Checks the item and the paths, for the application's builder; gives what is wrong.
    fn check(&self) -> Result<Vec<Vec<String>>, String> {
        self.item.check()?;
        self.under
            .iter()
            .map(|path| parse_prefix(path).map_err(|problem| format!("`{path}`: {problem}")))
            .collect()
    }
}

impl From<HeadItem> for GlobalHeadItem {
    fn from(item: HeadItem) -> Self {
        Self::new(item)
    }
}

/// Sees, and changes, the head items of every page and of every Ajax answer, before they are written (#182): the
/// application's ([`GlobalHeadItem`]), the components' and the templates' `<bails:head>` markup, in the order the page
/// writes them. It may reorder them, drop, replace or add items, give scripts `defer` or `async`, or move them to the
/// end of the `<body>` or to a place the page's template names ([`HeadItem::set_place`]). Set with [`AppBuilder::head_decorator`](crate::AppBuilder::head_decorator); several run in the
/// order they were added.
///
/// Every Ajax answer goes through the decorators too, with its components' items, so the page and its updates agree.
///
/// The items are what [`HeadItem`] makes: URLs and typed values, never inline code; whatever the decorator does, every
/// item it leaves is checked again before it is written, and gets the page's nonce (#183) from the page, never from the
/// decorator, which does not see it. Nor does it see the templates' markup: it moves around it.
///
/// ```
/// use bails::head::{HeadContext, HeadItems};
///
/// /// Moves the classic scripts to the end of the `<body>`, deferred.
/// fn scripts_last(_cx: &HeadContext<'_>, head: &mut HeadItems) {
///     for item in head.iter_mut().filter(|item| item.is_script() && item.is_classic()) {
///         item.set_defer(true);
///         item.set_body_end(true);
///     }
/// }
///
/// let app = bails::App::builder().head_decorator(scripts_last).build();
/// ```
pub trait HeadDecorator: Send + Sync + 'static {
    /// Changes `head`, the items of the page or of the Ajax answer `cx` tells about.
    ///
    /// It runs for every page rendered and every Ajax answer, so it is quick: it reads the items and the context, and
    /// loads nothing.
    fn decorate(&self, cx: &HeadContext<'_>, head: &mut HeadItems);
}

impl<F> HeadDecorator for F
where
    F: Fn(&HeadContext<'_>, &mut HeadItems) + Send + Sync + 'static,
{
    fn decorate(&self, cx: &HeadContext<'_>, head: &mut HeadItems) {
        self(cx, head);
    }
}

/// What a [`HeadDecorator`] sees of the page whose items it changes: the page it renders, or that an Ajax answer
/// updates.
pub struct HeadContext<'r> {
    route: &'r Route,
    ajax: bool,
    mode: Mode,
}

impl<'r> HeadContext<'r> {
    /// The type of the page: `shop::OrdersPage`.
    pub fn page(&self) -> &'static str {
        self.route.name()
    }

    /// Whether the page is of type `P`.
    pub fn is_page<P: DataPage>(&self) -> bool {
        self.route.type_id() == TypeId::of::<P>()
    }

    /// The path the page is mounted at, as written: `/orders/{id}`.
    pub fn route(&self) -> &'r str {
        self.route.pattern()
    }

    /// Whether the page is mounted under `path`, a whole segment at a time, as
    /// [`GlobalHeadItem::under`] matches it; `false` when `path` is malformed.
    pub fn is_under(&self, path: &str) -> bool {
        parse_prefix(path).is_ok_and(|prefix| self.route.is_under(&prefix))
    }

    /// Whether the items go into an Ajax answer, not into a whole page.
    pub fn is_ajax(&self) -> bool {
        self.ajax
    }

    /// The application's mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }
}

/// The head items of a page, or of an Ajax answer, in the order they are written, that a [`HeadDecorator`] changes:
/// the application's before the components', the components' in the order first asked, among the markup of the
/// templates' `<bails:head>`s (#36), which the decorator does not see and which stays where it is, and the
/// application's after them.
///
/// Two items with one [key](HeadItem::key) are written once: the first, unless they differ in their kind, their
/// integrity, their `crossorigin`, module against classic, or their data. Then the page fails in development, and in production
/// the application's item, or else the first, is written, with a warning logged once for the key; so no item without
/// integrity takes the place of one with it.
#[derive(Default)]
pub struct HeadItems {
    pub(super) entries: Vec<Entry>,
    /// The id of the next entry.
    pub(super) next: usize,
    /// The entry each item was asked for as before the decorators changed it (#1578).
    pub(super) known: Vec<(HeadItem, usize)>,
}

#[allow(clippy::large_enum_variant, reason = "nearly every entry is an item")]
pub(super) enum Entry {
    Item(Asked),
    Markup(HeadMarkup),
}

/// Who asked for an item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Application,
    Components,
    Decorators,
}

impl HeadItems {
    /// The items, in order.
    pub fn iter(&self) -> impl Iterator<Item = &HeadItem> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Item(asked) => Some(&asked.item),
            Entry::Markup(_) => None,
        })
    }

    /// The items, in order, to change.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut HeadItem> {
        self.entries.iter_mut().filter_map(|entry| match entry {
            Entry::Item(asked) => Some(&mut asked.item),
            Entry::Markup(_) => None,
        })
    }

    /// How many items there are.
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// Whether there is no item.
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// The first item with `key`.
    pub fn get(&self, key: &str) -> Option<&HeadItem> {
        self.iter().find(|item| item.key() == key)
    }

    /// The first item with `key`, to change.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut HeadItem> {
        self.iter_mut().find(|item| item.key() == key)
    }

    /// Keeps the items for which `keep` is true; the markup stays.
    pub fn retain(&mut self, mut keep: impl FnMut(&HeadItem) -> bool) {
        self.entries.retain(|entry| match entry {
            Entry::Item(asked) => keep(&asked.item),
            Entry::Markup(_) => true,
        });
    }

    /// Takes away the items with `key`; gives the first.
    pub fn remove(&mut self, key: &str) -> Option<HeadItem> {
        let at = self.position(key)?;
        let Entry::Item(Asked { item, .. }) = self.entries.remove(at) else {
            unreachable!("the position of an item")
        };
        self.retain(|other| other.key() != key);
        Some(item)
    }

    /// Puts `item` in the place of the first item with `key`, and gives that one; `None`, and nothing changes, when no
    /// item has `key`.
    pub fn replace(&mut self, key: &str, item: HeadItem) -> Option<HeadItem> {
        let at = self.position(key)?;
        let Entry::Item(old) = &mut self.entries[at] else {
            unreachable!("the position of an item")
        };
        old.expanded = false;
        Some(std::mem::replace(&mut old.item, item))
    }

    /// Adds `item` before all the others, and before the markup.
    pub fn insert_first(&mut self, item: HeadItem) {
        let entry = self.entry(item, Origin::Decorators);
        self.entries.insert(0, entry);
    }

    /// Adds `item` after all the others, and after the markup.
    pub fn push(&mut self, item: HeadItem) {
        let entry = self.entry(item, Origin::Decorators);
        self.entries.push(entry);
    }

    /// Adds `item` just before the first item with `key`; `false`, and nothing changes, when no item has `key`.
    pub fn insert_before(&mut self, key: &str, item: HeadItem) -> bool {
        self.insert_at(key, 0, item)
    }

    /// Adds `item` just after the first item with `key`; `false`, and nothing changes, when no item has `key`.
    pub fn insert_after(&mut self, key: &str, item: HeadItem) -> bool {
        self.insert_at(key, 1, item)
    }

    fn insert_at(&mut self, key: &str, offset: usize, item: HeadItem) -> bool {
        let Some(at) = self.position(key) else {
            return false;
        };
        let entry = self.entry(item, Origin::Decorators);
        self.entries.insert(at + offset, entry);
        true
    }

    /// Sorts the items, stably, by `key`: the items move among the places the items hold, and the markup stays where
    /// it is.
    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&HeadItem) -> K) {
        let mut items: Vec<Asked> = Vec::new();
        let slots: Vec<Option<Entry>> = std::mem::take(&mut self.entries)
            .into_iter()
            .map(|entry| match entry {
                Entry::Item(asked) => {
                    items.push(asked);
                    None
                }
                markup @ Entry::Markup(_) => Some(markup),
            })
            .collect();
        items.sort_by_key(|asked| key(&asked.item));
        let mut items = items.into_iter();
        self.entries = slots
            .into_iter()
            .map(|slot| slot.unwrap_or_else(|| Entry::Item(items.next().expect("as many items as places"))))
            .collect();
    }

    /// `item`, asked for by `origin`, as an entry of its own.
    pub(super) fn entry(&mut self, item: HeadItem, origin: Origin) -> Entry {
        let id = self.next;
        self.next += 1;
        Entry::Item(Asked::new(item, origin, id))
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| matches!(entry, Entry::Item(asked) if asked.item.key() == key))
    }

    /// Keeps one item of each key, the first, or the application's when they conflict; then checks each, so that none
    /// is written that is not a web URL or a typed value; what each needs before it. See [`HeadItems`].
    fn settle(&mut self, app: &PageHead, mode: Mode, forms: &Forms) -> Result<()> {
        let (warned, bundles, base) = (&app.warned, &app.bundles, app.base.as_ref());
        self.expand(&app.needs, forms);
        self.arrange(mode, warned)?;
        if !bundles.is_empty() {
            // By index: a bundle brings what its other parts need, after the items there are.
            let mut at = 0;
            while at < self.entries.len() {
                if let Entry::Item(asked) = &mut self.entries[at] {
                    let problem = bundles.apply(&mut asked.item);
                    if let Some(problem) = problem
                        && mode == Mode::Development
                        && first_warning(warned, &asked.item.html())
                    {
                        tracing::warn!("{problem}");
                    }
                    let needed = bundles.needed(&asked.item.url);
                    if !needed.is_empty() {
                        self.bring(at, needed, &app.needs, forms);
                    }
                }
                at += 1;
            }
        }
        // Bails' own URLs, of the assets and the bundles, are below the application's base path (#199); a URL already
        // below it is not under `/_bails/`, so an item settled twice keeps it.
        for entry in &mut self.entries {
            let Entry::Item(Asked { item, .. }) = entry else {
                continue;
            };
            if let Some(base) = base
                && is_bails_path(&item.url)
                && !item.is_in_app()
            {
                item.url = base.join(&item.url);
            }
            item.settle_import_map(bundles, base);
            item.settle_path(base)
                .map_err(|problem| Error::new(ErrorKind::Internal, format!("a head item: {problem}")))?;
        }
        let mut kept: Vec<Entry> = Vec::with_capacity(self.entries.len());
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for entry in std::mem::take(&mut self.entries) {
            let Entry::Item(mut asked) = entry else {
                kept.push(entry);
                continue;
            };
            let found = kept.iter_mut().find_map(|entry| match entry {
                Entry::Item(other) if other.item.same_key(&asked.item) => Some(other),
                _ => None,
            });
            let Some(found) = found else {
                kept.push(Entry::Item(asked));
                continue;
            };
            merged.push((asked.id, found.id));
            found.needs.append(&mut asked.needs);
            if found.implied != asked.implied {
                // The item asked for as it is, not the one an asset's need made.
                if found.implied {
                    found.item = asked.item;
                    found.origin = asked.origin;
                    found.implied = false;
                }
                continue;
            }
            let (item, origin) = (asked.item, asked.origin);
            let (other, other_origin) = (&mut found.item, &mut found.origin);
            if !other.conflicts(&item) {
                continue;
            }
            let problem = format!(
                "two head items have the key `{}` but differ in their kind, integrity, crossorigin, module against \
                 classic, a named style sheet's URL, or data: {} and {}",
                item.key(),
                other.shown(),
                item.shown()
            );
            if mode == Mode::Development {
                return Err(Error::new(ErrorKind::Internal, problem));
            }
            if first_warning(warned, &item.key()) {
                tracing::warn!("{problem}: the application's item, or else the first, is written");
            }
            if origin == Origin::Application && *other_origin != Origin::Application {
                *other = item;
                *other_origin = origin;
            }
        }
        for entry in &mut kept {
            if let Entry::Item(Asked { item, .. }) = entry {
                item.check()
                    .map_err(|problem| Error::new(ErrorKind::Internal, format!("a head item: {problem}")))?;
                item.needs = Vec::new();
            }
        }
        self.entries = kept;
        self.merge(&merged);
        self.arrange(mode, warned)
    }
}

/// How many conflicting keys are remembered to be warned about once: a component's URL can come from its state, so the
/// set must not grow without end. Past it, conflicts are no longer logged.
const MAX_WARNED: usize = 256;

/// Whether a conflict of `key` is to be logged: the first time for each key, while fewer than [`MAX_WARNED`] are
/// remembered. Filling the set is logged once.
pub(super) fn first_warning(warned: &Mutex<HashSet<String>>, key: &str) -> bool {
    let mut warned = warned.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if warned.len() >= MAX_WARNED || warned.contains(key) {
        return false;
    }
    warned.insert(key.to_owned());
    if warned.len() == MAX_WARNED {
        tracing::warn!("{MAX_WARNED} keys of head items have conflicted: further conflicts are no longer logged");
    }
    true
}

impl fmt::Debug for HeadItems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// The application's head items and decorators (#182), which every page and Ajax answer goes through.
#[derive(Default)]
pub(crate) struct PageHead {
    globals: Vec<Global>,
    decorators: Vec<Box<dyn HeadDecorator>>,
    /// The keys of the conflicts warned about, so each is logged once.
    warned: Mutex<HashSet<String>>,
    /// The application's bundles (#182).
    pub(crate) bundles: Bundles,
    /// The base path the application is served under (#199), which the items' URLs under `/_bails/` are written below.
    pub(crate) base: Option<BasePath>,
    /// What the application's assets need (#1578).
    pub(crate) needs: AssetNeeds,
}

/// A [`GlobalHeadItem`], checked, with its paths read.
struct Global {
    item: HeadItem,
    after: bool,
    pages: Vec<TypeId>,
    under: Vec<Vec<String>>,
}

impl Global {
    /// Whether the item goes to the page of `route`.
    fn applies(&self, route: &Route) -> bool {
        (self.pages.is_empty() && self.under.is_empty())
            || self.pages.contains(&route.type_id())
            || self.under.iter().any(|prefix| route.is_under(prefix))
    }
}

/// What a page writes of its head items: into its `<head>`, and before `</body>`.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct WrittenHead {
    /// The import map, which goes before the page's first module (#1386).
    pub(crate) import_map: String,
    pub(crate) head: String,
    pub(crate) body: String,
    /// The items of the places the page's templates name (#1579).
    places: Vec<(&'static str, String)>,
    /// Whether the page's HTML holds marks of places.
    marked: bool,
}

impl WrittenHead {
    /// `html` with the items of the places its marks name (#1579), and where the others go when a mark says so.
    pub(crate) fn fill_places(&self, html: String) -> (String, Option<usize>) {
        match self.marked {
            true => fill(&html, &self.places),
            false => (html, None),
        }
    }
}

impl PageHead {
    /// Adds `global`.
    ///
    /// # Panics
    ///
    /// When its item would not be written, or a path is malformed: mistakes of the code, found at startup.
    pub(crate) fn add(&mut self, global: GlobalHeadItem) {
        let under = global
            .check()
            .unwrap_or_else(|problem| panic!("cannot add the head item {}: {problem}", global.item.shown()));
        self.globals.push(Global {
            item: global.item,
            after: global.after,
            pages: global.pages.iter().map(|(id, _)| *id).collect(),
            under,
        });
    }

    /// Adds `decorator`, after those added before.
    pub(crate) fn decorate(&mut self, decorator: Box<dyn HeadDecorator>) {
        self.decorators.push(decorator);
    }

    /// Checks that the application's items need none in a circle (#1578), once it has all its assets.
    ///
    /// # Panics
    ///
    /// When they do: a mistake of the code, found at startup.
    pub(crate) fn check_needs(&self) {
        let mut items = HeadItems::default();
        for global in &self.globals {
            let entry = items.entry(global.item.clone(), Origin::Application);
            items.entries.push(entry);
        }
        items.expand(&self.needs, &Forms::default());
        if let Err(error) = items.arrange(Mode::Development, &self.warned) {
            panic!("the application's head items cannot be written: {}", error.message());
        }
    }

    /// The items of the page of `route`, from what its components and templates asked for, `head`, decorated and
    /// settled.
    fn items(&self, head: Head<'_>, route: &Route, ajax: bool, mode: Mode) -> Result<HeadItems> {
        let forms = Forms {
            locale: head.locale,
            style: head.style,
        };
        let mut items = HeadItems::default();
        let globals = self.globals.iter().filter(|global| global.applies(route));
        let mut entries = Vec::with_capacity(head.items.len() + head.markup.len() + self.globals.len());
        entries.extend(
            globals
                .clone()
                .filter(|global| !global.after)
                .map(|global| items.entry(global.item.clone(), Origin::Application)),
        );
        let mut markup = head.markup.into_iter().peekable();
        for (index, item) in head.items.into_iter().enumerate() {
            while let Some(part) = markup.next_if(|part| part.after == index) {
                entries.push(Entry::Markup(part));
            }
            entries.push(items.entry(item, Origin::Components));
        }
        entries.extend(markup.map(Entry::Markup));
        entries.extend(
            globals
                .filter(|global| global.after)
                .map(|global| items.entry(global.item.clone(), Origin::Application)),
        );
        items.entries = entries;
        let cx = HeadContext { route, ajax, mode };
        for decorator in &self.decorators {
            // Each sees what the items need, those the one before it added included.
            items.expand(&self.needs, &forms);
            items.arrange(mode, &self.warned)?;
            items.remember();
            decorator.decorate(&cx, &mut items);
        }
        items.settle(self, mode, &forms)?;
        Ok(items)
    }

    /// Writes the items of the page of `route`, from `head`, what its components and templates asked for: into its
    /// `<head>`, and before its `</body>`; the scripts, style sheets and preload links with `nonce`, the answer's
    /// (#183). `html` is the page as its components wrote it, with the marks of its places.
    ///
    /// An error of kind [`Internal`](ErrorKind::Internal) when an item is not a web URL or a typed value, and in
    /// development when two items conflict, when one goes to a place the page has not (#1579), or when items need each
    /// other in a circle (#1578).
    pub(crate) fn page(
        &self,
        mut head: Head<'_>,
        html: &str,
        route: &Route,
        mode: Mode,
        nonce: Option<&str>,
    ) -> Result<WrittenHead> {
        if self.globals.is_empty() && self.decorators.is_empty() && head.items.is_empty() && head.markup.is_empty() {
            return Ok(WrittenHead {
                marked: !head.places.is_empty(),
                ..WrittenHead::default()
            });
        }
        let named = std::mem::take(&mut head.places);
        let marked = !named.is_empty();
        let mut places: Vec<(&'static str, HtmlWriter)> = named
            .into_iter()
            .flatten()
            .map(|name| (name, HtmlWriter::new()))
            .collect();
        let mut items = self.items(head, route, false, mode)?;
        items.place_needs(Some(html));
        let mut written = HtmlWriter::new();
        let mut body = HtmlWriter::new();
        let mut import_map = HtmlWriter::new();
        for entry in &items.entries {
            if let Entry::Item(Asked { item, .. }) = entry
                && item.kind != HeadKind::ImportMap
                && let Some(name) = item.place()
            {
                if let Some((_, out)) = places.iter_mut().find(|(place, _)| *place == name) {
                    item.write(out, nonce);
                    continue;
                }
                let problem = format!(
                    "the head item {} goes to the place `{}`, which the page {} has not: neither its template nor its \
                     layouts hold a {}",
                    item.shown(),
                    name,
                    route.name(),
                    place_shown(Some(name))
                );
                if mode == Mode::Development {
                    return Err(Error::new(ErrorKind::Internal, problem));
                }
                if first_warning(&self.warned, &format!("place {name}")) {
                    tracing::warn!("{problem}: it is written where it goes without a place");
                }
            }
            match entry {
                Entry::Item(Asked { item, .. }) if item.kind == HeadKind::ImportMap => {
                    item.write(&mut import_map, nonce)
                }
                Entry::Item(Asked { item, .. }) if item.is_at_body_end() => item.write(&mut body, nonce),
                Entry::Item(Asked { item, .. }) => item.write(&mut written, nonce),
                Entry::Markup(part) => written.push_raw(&part.html),
            }
        }
        Ok(WrittenHead {
            import_map: import_map.into_string(),
            head: written.into_string(),
            body: body.into_string(),
            places: places
                .into_iter()
                .map(|(name, out)| (name, out.into_string()))
                .collect(),
            marked,
        })
    }

    /// The items of an Ajax answer that updates the page of `route`, from `items`, what its components asked for.
    ///
    /// An error as for [`page`](Self::page).
    pub(crate) fn ajax(&self, items: Vec<HeadItem>, route: &Route, mode: Mode, forms: &Forms) -> Result<Vec<HeadItem>> {
        if self.globals.is_empty() && self.decorators.is_empty() {
            return self.settled(items, &[], mode, forms);
        }
        let mut asked = HashSet::new();
        changeable_keys(&items, &mut asked);
        let head = Head {
            items,
            locale: forms.locale.clone(),
            style: forms.style.clone(),
            ..Head::new()
        };
        let mut items = self.items(head, route, true, mode)?;
        for entry in &mut items.entries {
            // What every answer brings, whatever it updates, would undo what a component asked for before (#1606).
            if let Entry::Item(Asked { item, origin, .. }) = entry {
                item.kept =
                    item.is_changeable() && *origin != Origin::Components && !asked.contains(item.key().as_ref());
            }
        }
        Ok(into_items(items))
    }

    /// Checks `items`, which the application's Ajax listeners (#152) may have changed, as [`page`](Self::page) does:
    /// `before` are those they were given, settled.
    pub(crate) fn check(
        &self,
        items: Vec<HeadItem>,
        before: &[HeadItem],
        mode: Mode,
        forms: &Forms,
    ) -> Result<Vec<HeadItem>> {
        self.settled(items, before, mode, forms)
    }

    /// `items`, settled: see [`HeadItems`]. Those of `before` were already, and bring nothing more.
    fn settled(&self, items: Vec<HeadItem>, before: &[HeadItem], mode: Mode, forms: &Forms) -> Result<Vec<HeadItem>> {
        if items.is_empty() {
            return Ok(items);
        }
        let mut asked = HeadItems::default();
        for item in items {
            let expanded = before.contains(&item);
            let mut entry = asked.entry(item, Origin::Components);
            if let Entry::Item(asked) = &mut entry {
                asked.expanded = expanded;
            }
            asked.entries.push(entry);
        }
        asked.settle(self, mode, forms)?;
        Ok(into_items(asked))
    }

    /// The forms the assets that the items of `page`'s Ajax answer need are taken in (#1578).
    pub(crate) fn forms(&self, page: &PageContext<'_>) -> Forms {
        match self.needs.is_empty() {
            true => Forms::default(),
            false => Forms {
                locale: Some(page.locale().clone()),
                style: page.style(),
            },
        }
    }
}

/// Adds to `keys` those of the `items`, and of what they need, that may change what the page has (#1606).
fn changeable_keys(items: &[HeadItem], keys: &mut HashSet<String>) {
    for item in items {
        if item.is_changeable() {
            keys.insert(item.key().into_owned());
        }
        changeable_keys(&item.needs, keys);
    }
}

fn into_items(mut items: HeadItems) -> Vec<HeadItem> {
    items.place_needs(None);
    items
        .entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Item(asked) => Some(asked.item),
            Entry::Markup(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Shop;
    struct Admin;

    impl crate::Page for Shop {
        type Params = ();
        type State = ();

        async fn init(_: (), _: &crate::PageContext<'_>) -> Result<()> {
            Ok(())
        }

        fn build(_: &()) -> Box<dyn crate::Component<()>> {
            Box::new(crate::Label::new(|_: &()| ""))
        }
    }

    impl crate::Page for Admin {
        type Params = ();
        type State = ();

        async fn init(_: (), _: &crate::PageContext<'_>) -> Result<()> {
            Ok(())
        }

        fn build(_: &()) -> Box<dyn crate::Component<()>> {
            Box::new(crate::Label::new(|_: &()| ""))
        }
    }

    const SRI: &str = "sha384-oqVuAfXRKap7fdgcCY5uykM6+R9GqQ8K/uxy9rx7HNQlGYl1kPzQho1wx4JwY8wC";

    fn route() -> Route {
        Route::for_test::<Shop>("/shop/{id}")
    }

    fn written(app: &PageHead, head: Head<'_>, mode: Mode) -> Result<WrittenHead> {
        app.page(head, "", &route(), mode, Some("n"))
    }

    fn keys(items: &[HeadItem]) -> Vec<String> {
        items.iter().map(|item| item.key().into_owned()).collect()
    }

    #[test]
    fn the_templates_markup_is_written_among_the_items_once_each() {
        let mut head = Head::new();
        head.add_markup("layout.html:3:1", "<title>Orders</title>".to_owned());
        head.style("/a.css");
        head.add_markup("panel.html:1:1", "<meta name=\"x\" content=\"1\">".to_owned());
        head.add_markup("layout.html:3:1", "<title>Again</title>".to_owned());
        head.script("/a.js");
        head.add_markup("panel.html:9:1", "<!-- last -->".to_owned());

        let written = written(&PageHead::default(), head, Mode::Production).unwrap();

        assert_eq!(
            written.head,
            "<title>Orders</title><link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\" nonce=\"n\">\
             <meta name=\"x\" content=\"1\">\
             <script type=\"module\" src=\"/a.js\" data-bails-head=\"/a.js\" nonce=\"n\"></script><!-- last -->"
        );
        assert_eq!(written.body, "");
    }

    #[test]
    fn nothing_asked_for_writes_nothing() {
        assert_eq!(
            written(&PageHead::default(), Head::new(), Mode::Development).unwrap(),
            WrittenHead::default()
        );
    }

    #[test]
    fn the_markup_stays_in_place_while_a_decorator_moves_the_items_around_it() {
        let mut app = PageHead::default();
        app.add(HeadItem::meta("theme-color", "#fff").into());
        app.add(GlobalHeadItem::new(HeadItem::script("/late.js")).after_components());
        app.decorate(Box::new(|_: &HeadContext<'_>, head: &mut HeadItems| {
            head.sort_by_key(|item| std::cmp::Reverse(item.key().into_owned()));
            assert_eq!(head.len(), 3, "the markup is no item");
        }));
        let mut head = Head::new();
        head.add_markup("layout.html:3:1", "<title>Orders</title>".to_owned());
        head.style("/a.css");

        let written = written(&app, head, Mode::Production).unwrap();

        assert_eq!(
            written.head,
            "<meta name=\"theme-color\" content=\"#fff\" data-bails-head=\"name theme-color\"><title>Orders</title>\
             <script type=\"module\" src=\"/late.js\" data-bails-head=\"/late.js\" nonce=\"n\"></script>\
             <link rel=\"stylesheet\" href=\"/a.css\" data-bails-head=\"/a.css\" nonce=\"n\">"
        );
    }

    #[test]
    fn the_items_list_changes_as_asked() {
        let mut items = HeadItems::default();
        items.push(HeadItem::style("/a.css"));
        items.entries.push(Entry::Markup(HeadMarkup {
            key: "layout.html:1:1",
            html: "<title>x</title>".into(),
            after: 1,
        }));
        items.push(HeadItem::script("/a.js"));
        items.push(HeadItem::script("/a.js").defer());

        assert!(items.insert_before("/a.js", HeadItem::script("/b.js")));
        assert!(items.insert_after("/a.css", HeadItem::script("/c.js")));
        assert!(!items.insert_after("/none.js", HeadItem::script("/d.js")));
        assert_eq!(
            items.replace("/c.js", HeadItem::style("/c.css")),
            Some(HeadItem::script("/c.js"))
        );
        items.get_mut("/b.js").unwrap().set_async(true);
        assert!(items.get("/b.js").unwrap().is_async());
        assert_eq!(items.remove("/a.js"), Some(HeadItem::script("/a.js")), "and its twin");
        items.insert_first(HeadItem::meta("a", "1"));

        assert_eq!(
            keys(&into_items(items)),
            ["name a", "/a.css", "/c.css", "/b.js"],
            "the items, in order"
        );
    }

    #[test]
    fn items_go_where_they_are_asked_to() {
        let mut app = PageHead::default();
        app.add(GlobalHeadItem::new(HeadItem::style("/shop.css")).on_page::<Shop>());
        app.add(GlobalHeadItem::new(HeadItem::style("/admin.css")).on_page::<Admin>());
        app.add(GlobalHeadItem::new(HeadItem::style("/under-shop.css")).under("/shop"));
        app.add(GlobalHeadItem::new(HeadItem::style("/under-shops.css")).under("/shops"));
        app.add(GlobalHeadItem::new(HeadItem::style("/all.css")).under("/"));

        let items = app
            .ajax(Vec::new(), &route(), Mode::Production, &Forms::default())
            .unwrap();

        assert_eq!(keys(&items), ["/shop.css", "/under-shop.css", "/all.css"]);
    }

    #[test]
    fn a_conflict_fails_in_development_and_keeps_the_applications_item_in_production() {
        let mut app = PageHead::default();
        app.add(GlobalHeadItem::new(HeadItem::script("/a.js").integrity(SRI)).after_components());
        let components = || {
            vec![
                HeadItem::script("/a.js"),
                HeadItem::style("/b.css"),
                HeadItem::style("/b.css").crossorigin(CrossOrigin::Anonymous),
            ]
        };

        let error = app
            .ajax(components(), &route(), Mode::Development, &Forms::default())
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(
            error.to_string().contains("two head items have the key `/b.css`"),
            "{error}"
        );

        let items = app
            .ajax(components(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(
            items,
            [HeadItem::script("/a.js").integrity(SRI), HeadItem::style("/b.css")]
        );
        assert_eq!(app.warned.lock().unwrap().len(), 2, "a warning for each key");
        app.ajax(components(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(app.warned.lock().unwrap().len(), 2, "once");
    }

    #[test]
    fn a_part_asked_for_otherwise_than_its_bundle_is_warned_about_once_in_development() {
        use crate::asset::{Asset, Bundle};
        static LOOK: Asset = Asset::new("shop/look.css", "text/css", b"a {}");
        static MORE: Asset = Asset::new("shop/more.css", "text/css", b"b {}");
        let mut app = PageHead::default();
        app.bundles.add(
            Bundle::styles("shop/all.css", [&LOOK, &MORE]),
            &mut crate::asset::Assets::new(),
        );
        app.bundles.finish(true, std::collections::HashMap::new(), None);
        let asked = || vec![HeadItem::style(LOOK.url()).media("print"), HeadItem::style(MORE.url())];

        let items = app
            .ajax(asked(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(items[0], HeadItem::style(LOOK.url()).media("print"));
        assert!(items[1].url.starts_with("/_bails/shop/all-"), "{items:?}");
        assert!(app.warned.lock().unwrap().is_empty(), "production does not warn");

        app.ajax(asked(), &route(), Mode::Development, &Forms::default())
            .unwrap();
        app.ajax(asked(), &route(), Mode::Development, &Forms::default())
            .unwrap();
        assert_eq!(app.warned.lock().unwrap().len(), 1, "once");
    }

    #[test]
    fn bails_own_urls_are_below_the_base_path() {
        use crate::asset::{Asset, Bundle};
        static LOOK: Asset = Asset::new("shop/look.css", "text/css", b"a {}");
        static MORE: Asset = Asset::new("shop/more.css", "text/css", b"b {}");
        static CART: Asset = Asset::new("shop/cart.js", "text/javascript", b"export {}");
        let mut app = PageHead {
            base: Some(BasePath::new("/shop").unwrap()),
            ..PageHead::default()
        };
        app.bundles.add(
            Bundle::styles("shop/all.css", [&LOOK, &MORE]),
            &mut crate::asset::Assets::new(),
        );
        app.bundles.finish(true, std::collections::HashMap::new(), None);
        let asked = || {
            vec![
                HeadItem::style(LOOK.url()),
                HeadItem::script(CART.url()),
                HeadItem::style("/site.css"),
                HeadItem::script("https://cdn.example/x.js"),
                HeadItem::style(MORE.url()),
            ]
        };
        let items = app
            .ajax(asked(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        let urls: Vec<&str> = items.iter().map(|item| item.url.as_str()).collect();
        assert_eq!(urls.len(), 4, "the bundle once: {urls:?}");
        assert!(urls[0].starts_with("/shop/_bails/shop/all-"), "{urls:?}");
        assert_eq!(urls[1], format!("/shop{}", CART.url()));
        assert_eq!(urls[2..], ["/site.css", "https://cdn.example/x.js"]);
        // An item settled again keeps its URL: it is no longer under `/_bails/`.
        let again = app
            .ajax(items.clone(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(again, items);
    }

    #[test]
    fn a_path_within_the_application_is_written_below_the_base_path_once() {
        let asked = || {
            let mut head = Head::new();
            head.add(HeadItem::style("/site.css").in_app());
            head.add(HeadItem::style("/site.css"));
            head.into_items()
        };
        let shop = PageHead {
            base: Some(BasePath::new("/shop").unwrap()),
            ..PageHead::default()
        };
        let items = shop
            .ajax(asked(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(items, [HeadItem::style("/shop/site.css"), HeadItem::style("/site.css")]);
        assert_eq!(
            shop.check(items.clone(), &[], Mode::Production, &Forms::default())
                .unwrap(),
            items
        );

        let root = PageHead::default();
        let items = root
            .ajax(asked(), &route(), Mode::Production, &Forms::default())
            .unwrap();
        assert_eq!(items, [HeadItem::style("/site.css")]);

        for bad in [
            "site.css",
            "//example.com/site.css",
            "/../site.css",
            "https://example.com/",
        ] {
            let items = vec![HeadItem::style(bad).in_app()];
            assert!(
                shop.ajax(items.clone(), &route(), Mode::Production, &Forms::default())
                    .is_err(),
                "{bad}"
            );
            assert!(
                root.ajax(items, &route(), Mode::Production, &Forms::default()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_keys_warned_about_are_capped() {
        let warned = Mutex::new(HashSet::new());
        for n in 0..MAX_WARNED {
            assert!(first_warning(&warned, &format!("/{n}.js")));
        }
        assert!(!first_warning(&warned, "/0.js"), "once");
        assert!(!first_warning(&warned, "/more.js"), "full");
        assert_eq!(warned.lock().unwrap().len(), MAX_WARNED);
    }

    #[test]
    fn what_the_components_ask_for_is_checked_too() {
        let app = PageHead::default();
        let mut head = Head::new();
        head.script("javascript:alert(1)");

        let error = written(&app, head, Mode::Production).unwrap_err();

        assert_eq!(error.kind(), ErrorKind::Internal);
        assert!(
            app.ajax(
                vec![HeadItem::style("data:text/css,x")],
                &route(),
                Mode::Production,
                &Forms::default()
            )
            .is_err()
        );
        assert!(
            app.check(
                vec![HeadItem::style("https://a@b/c.css")],
                &[],
                Mode::Production,
                &Forms::default()
            )
            .is_err()
        );
    }

    #[test]
    #[should_panic(expected = "cannot add the head item")]
    fn a_malformed_path_is_refused() {
        PageHead::default().add(GlobalHeadItem::new(HeadItem::style("/a.css")).under("admin"));
    }
}

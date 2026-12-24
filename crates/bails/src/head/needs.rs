//! What the head items need (#1578): the items and the assets each names, brought with it, and written before it.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use super::decorate::{Entry, HeadItems, Origin, first_warning};
use super::place::marked;
use super::{HeadItem, HeadKind};
use crate::app::pages::head_end;
use crate::asset::{Asset, AssetNeeds};
use crate::{Error, ErrorKind, Language, Mode, Result, Style};

/// The style and the language of the page, which say the form its assets are taken in (#245).
#[derive(Default)]
pub(crate) struct Forms {
    pub(crate) locale: Option<Language>,
    pub(crate) style: Option<Style>,
}

/// An item asked for, with what it needs.
pub(super) struct Asked {
    pub(super) item: HeadItem,
    pub(super) origin: Origin,
    /// Which entry it is, whatever a decorator makes of its item.
    pub(super) id: usize,
    /// Whether what its item needs was brought.
    pub(super) expanded: bool,
    /// Whether an asset's need made the item: one asked for by itself says better how it is written.
    pub(super) implied: bool,
    pub(super) needs: Vec<Need>,
}

/// An entry another one needs.
pub(super) struct Need {
    id: usize,
    /// The item, to find it again when a decorator takes its entry away and adds it anew.
    item: HeadItem,
}

impl Asked {
    pub(super) fn new(item: HeadItem, origin: Origin, id: usize) -> Self {
        Self {
            item,
            origin,
            id,
            expanded: false,
            implied: false,
            needs: Vec::new(),
        }
    }
}

/// The item of `asset`, which `asker` needs: a script written as the script that asks for it is.
fn implied(asset: &Asset, asker: &HeadItem, forms: &Forms) -> HeadItem {
    let asset = match &forms.locale {
        Some(locale) => asset.in_form(forms.style.as_ref(), locale),
        None => asset,
    };
    if asset.is_style() {
        return HeadItem::style(asset.url());
    }
    let mut item = HeadItem::script(asset.url());
    if asker.is_script() {
        if asker.is_classic() {
            item = item.classic();
        }
        item.set_defer(asker.is_deferred());
        item.set_body_end(asker.is_at_body_end());
        item.set_place(asker.place().map(str::to_owned));
    }
    item
}

impl HeadItems {
    fn asked(&self) -> impl Iterator<Item = &Asked> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Item(asked) => Some(asked),
            Entry::Markup(_) => None,
        })
    }

    fn asked_mut(&mut self) -> impl Iterator<Item = &mut Asked> {
        self.entries.iter_mut().filter_map(|entry| match entry {
            Entry::Item(asked) => Some(asked),
            Entry::Markup(_) => None,
        })
    }

    /// Brings what the items need that were not looked at yet, after the others: [`arrange`](Self::arrange) then puts
    /// each before what needs it.
    pub(super) fn expand(&mut self, assets: &AssetNeeds, forms: &Forms) {
        // By index: those brought come with what they need.
        for at in 0..self.entries.len() {
            let Entry::Item(asked) = &mut self.entries[at] else {
                continue;
            };
            if std::mem::replace(&mut asked.expanded, true) {
                continue;
            }
            let (id, origin) = (asked.id, asked.origin);
            let wanted = wanted(id, &asked.item, assets, forms);
            self.bring_all(wanted, origin, false, assets, forms);
        }
    }

    /// Brings `needed`, what the bundle that the entry `at` became needs, but what a decorator dropped.
    pub(super) fn bring(&mut self, at: usize, needed: &[&'static Asset], assets: &AssetNeeds, forms: &Forms) {
        let Entry::Item(asked) = &self.entries[at] else { return };
        let origin = asked.origin;
        let wanted = needed
            .iter()
            .map(|asset| (asked.id, implied(asset, &asked.item, forms), true))
            .collect();
        self.bring_all(wanted, origin, true, assets, forms);
    }

    /// Brings each item of `wanted`, with what it needs, for the entry whose id is before it; when `dropped_stay`, not
    /// those a decorator dropped. Whether an asset's need made the item comes after it.
    fn bring_all(
        &mut self,
        mut wanted: Vec<(usize, HeadItem, bool)>,
        origin: Origin,
        dropped_stay: bool,
        assets: &AssetNeeds,
        forms: &Forms,
    ) {
        wanted.reverse();
        while let Some((asker, item, implied)) = wanted.pop() {
            let Some((id, new)) = self.resolve(&item, implied, origin, dropped_stay) else {
                continue;
            };
            let mut more = match new {
                true => self::wanted(id, &item, assets, forms),
                // What the item there is needs is brought in its turn.
                false => item.needs.iter().map(|needed| (id, needed.clone(), false)).collect(),
            };
            more.reverse();
            wanted.append(&mut more);
            if let Some(asker) = self.asked_mut().find(|asked| asked.id == asker)
                && !asker.needs.iter().any(|need| need.id == id)
            {
                asker.needs.push(Need { id, item });
            }
        }
    }

    /// The id of the entry of `item`, and whether it was added for it; `None` when a decorator dropped it and
    /// `dropped_stay`.
    fn resolve(&mut self, item: &HeadItem, implied: bool, origin: Origin, dropped_stay: bool) -> Option<(usize, bool)> {
        let first = self.asked().find(|asked| asked.item.same_key(item));
        let first = first.map(|asked| (asked.id, asked.implied));
        let found = first.map(|(id, _)| (id, false));
        if let Some((id, made)) = first {
            if made && !implied {
                if let Some(asked) = self.asked_mut().find(|asked| asked.id == id) {
                    asked.item = item.clone();
                    asked.implied = false;
                }
                return found;
            }
            // One that conflicts is kept too, once, for the page to refuse the two.
            let settled = implied && !made;
            let same = |other: &Asked| other.item.same_key(item) && !other.item.conflicts(item);
            if settled || self.asked().any(same) {
                return found;
            }
        } else if let Some((_, id)) = self.known.iter().rev().find(|(known, _)| known.same_key(item)) {
            if self.asked().any(|asked| asked.id == *id) {
                return Some((*id, false));
            }
            if dropped_stay {
                return None;
            }
        }
        let mut asked = Asked::new(item.clone(), origin, self.next);
        self.next += 1;
        asked.implied = implied;
        asked.expanded = true;
        let id = asked.id;
        self.entries.push(Entry::Item(asked));
        found.or(Some((id, true)))
    }

    /// Remembers which entry each item is, before a decorator changes them.
    pub(super) fn remember(&mut self) {
        let mut known = std::mem::take(&mut self.known);
        for asked in self.asked() {
            if !known
                .iter()
                .any(|(item, id)| *id == asked.id && item.same_key(&asked.item))
            {
                known.push((asked.item.clone(), asked.id));
            }
        }
        self.known = known;
    }

    /// Makes the needs of the entries `merged`, each into the one after it, those of the entries that stay.
    pub(super) fn merge(&mut self, merged: &[(usize, usize)]) {
        if merged.is_empty() {
            return;
        }
        let into: HashMap<usize, usize> = merged.iter().copied().collect();
        for asked in self.asked_mut() {
            for need in &mut asked.needs {
                if let Some(id) = into.get(&need.id) {
                    need.id = *id;
                }
            }
            // The parts of one bundle need nothing of each other.
            let id = asked.id;
            asked.needs.retain(|need| need.id != id);
        }
    }

    /// Puts each entry's needs before it, where the first entry that needs them is; the others stay in their order.
    ///
    /// An error in development when items need each other in a circle; production warns, once, and writes them.
    pub(super) fn arrange(&mut self, mode: Mode, warned: &Mutex<HashSet<String>>) -> Result<()> {
        if self.asked().all(|asked| asked.needs.is_empty()) {
            return Ok(());
        }
        let ids: HashMap<usize, usize> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| match entry {
                Entry::Item(asked) => Some((asked.id, at)),
                Entry::Markup(_) => None,
            })
            .collect();
        // A decorator may have taken an item away and added it anew.
        let mut moved = Vec::new();
        for need in self.asked().flat_map(|asked| &asked.needs) {
            if !ids.contains_key(&need.id)
                && let Some(anew) = self.asked().find(|asked| asked.item.same_key(&need.item))
            {
                moved.push((need.id, anew.id));
            }
        }
        self.merge(&moved);

        let mut order = Order {
            needs: self
                .entries
                .iter()
                .map(|entry| match entry {
                    Entry::Item(asked) => asked
                        .needs
                        .iter()
                        .filter_map(|need| ids.get(&need.id).copied())
                        .collect(),
                    Entry::Markup(_) => Vec::new(),
                })
                .collect(),
            seen: vec![false; self.entries.len()],
            path: Vec::new(),
            order: Vec::with_capacity(self.entries.len()),
            cycle: None,
            back: Vec::new(),
        };
        for at in 0..self.entries.len() {
            order.visit(at);
        }
        if let Some(cycle) = order.cycle {
            let items: Vec<String> = cycle
                .iter()
                .filter_map(|&at| match &self.entries[at] {
                    Entry::Item(asked) => Some(format!("`{}`", asked.item.key())),
                    Entry::Markup(_) => None,
                })
                .collect();
            let problem = format!("head items need each other in a circle: {}", items.join(" needs "));
            if mode == Mode::Development {
                return Err(Error::new(ErrorKind::Internal, problem));
            }
            if first_warning(warned, &problem) {
                tracing::warn!("{problem}: one is written before what it needs");
            }
            // Left out from now on, so that arranging them again keeps the order.
            for (from, to) in order.back {
                let Entry::Item(Asked { id, .. }) = self.entries[to] else {
                    continue;
                };
                if let Entry::Item(asked) = &mut self.entries[from] {
                    asked.needs.retain(|need| need.id != id);
                }
            }
        }
        let mut entries: Vec<Option<Entry>> = std::mem::take(&mut self.entries).into_iter().map(Some).collect();
        self.entries = order.order.into_iter().filter_map(|at| entries[at].take()).collect();
        Ok(())
    }

    /// Moves what an item needs to the item's own place when it would be written after it: in the page `html`, or in an
    /// Ajax answer, whose client knows no places, without one. The items are [arranged](Self::arrange).
    pub(super) fn place_needs(&mut self, html: Option<&str>) {
        let placed = |item: &HeadItem| item.is_at_body_end() || item.place().is_some();
        if !self.asked().any(|asked| placed(&asked.item)) || self.asked().all(|asked| asked.needs.is_empty()) {
            return;
        }
        let places = html.map(marked).unwrap_or_default();
        let at = |name: &str| places.iter().find(|place| place.0 == name).map(|place| place.1);
        let main = at("").unwrap_or_else(|| html.map_or(0, head_end));
        let rank = |item: &HeadItem| match item.place().and_then(at) {
            Some(place) => place,
            None if item.is_at_body_end() => usize::MAX,
            None => main,
        };
        // From the last, so that what needs an item has its place already.
        for index in (0..self.entries.len()).rev() {
            let Entry::Item(asked) = &self.entries[index] else {
                continue;
            };
            let (own, body) = (rank(&asked.item), asked.item.is_at_body_end());
            let place = asked.item.place().map(str::to_owned);
            let needs: Vec<usize> = asked.needs.iter().map(|need| need.id).collect();
            for asked in self.asked_mut().filter(|asked| needs.contains(&asked.id)) {
                // The page writes the import map before its first module, wherever that is.
                if asked.item.kind != HeadKind::ImportMap && rank(&asked.item) > own {
                    asked.item.set_body_end(body);
                    asked.item.set_place(place.clone());
                }
            }
        }
    }
}

/// What `item`, of the entry `id`, needs: the items it names, then the assets its own does.
fn wanted(id: usize, item: &HeadItem, assets: &AssetNeeds, forms: &Forms) -> Vec<(usize, HeadItem, bool)> {
    let named = item.needs.iter().map(|needed| (id, needed.clone(), false));
    let of_asset: &[&Asset] = match item.kind {
        HeadKind::Script | HeadKind::Style => assets.of(&item.url),
        _ => &[],
    };
    named
        .chain(of_asset.iter().map(|asset| (id, implied(asset, item, forms), true)))
        .collect()
}

/// The entries put in order, each after what it needs.
struct Order {
    /// The entries that each needs.
    needs: Vec<Vec<usize>>,
    seen: Vec<bool>,
    /// The entries being put, each needed by the one before it.
    path: Vec<usize>,
    order: Vec<usize>,
    /// The first circle found, its first entry last again.
    cycle: Option<Vec<usize>>,
    /// The needs that close a circle: the entry that has each, and the one it needs.
    back: Vec<(usize, usize)>,
}

impl Order {
    fn visit(&mut self, at: usize) {
        if self.seen[at] {
            if let Some(start) = self.path.iter().position(|&other| other == at) {
                self.back.extend(self.path.last().map(|&from| (from, at)));
                if self.cycle.is_none() {
                    let mut cycle = self.path[start..].to_vec();
                    cycle.push(at);
                    self.cycle = Some(cycle);
                }
            }
            return;
        }
        self.seen[at] = true;
        self.path.push(at);
        for needed in std::mem::take(&mut self.needs[at]) {
            self.visit(needed);
        }
        self.path.pop();
        self.order.push(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset::{Assets, Bundles};

    static BASE_ES: Asset = Asset::new("forms/base_es.css", "text/css", b"b {}");
    static BASE: Asset = Asset::new("forms/base.css", "text/css", b"a {}").with_forms(&[("", "es", &BASE_ES)]);
    static LOOK_ES: Asset = Asset::new("forms/look_es.css", "text/css", b"d {}");
    static LOOK: Asset = Asset::new("forms/look.css", "text/css", b"c {}")
        .with_forms(&[("", "es", &LOOK_ES)])
        .needs(&[&BASE]);

    #[test]
    fn a_form_brings_what_its_asset_needs_in_the_language_of_the_page() {
        let mut assets = Assets::default();
        assets.add(&LOOK);
        let needs = AssetNeeds::new(&assets, &mut Bundles::default());
        let forms = Forms {
            locale: Some(Language::parse("es-PA").unwrap()),
            style: None,
        };
        let mut items = HeadItems::default();
        items.push(HeadItem::style(LOOK_ES.url()));

        items.expand(&needs, &forms);
        items.arrange(Mode::Development, &Mutex::default()).unwrap();

        let urls: Vec<&str> = items.iter().map(|item| item.url.as_str()).collect();
        assert_eq!(urls, [BASE_ES.url(), LOOK_ES.url()]);
    }
}

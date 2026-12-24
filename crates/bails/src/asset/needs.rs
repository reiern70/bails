//! What the application's assets need (#1578): each asset's needs, found by the URL a head item asks for it with, and
//! the refusal of those in a circle.

use std::collections::HashMap;

use super::bundle::main_type;
use super::{Asset, Assets, Bundles, name_and_hash};

impl Asset {
    /// Whether it is a style sheet.
    pub(crate) fn is_style(&self) -> bool {
        main_type(self.content_type) == "text/css"
    }

    /// Whether it is a script.
    pub(super) fn is_script(&self) -> bool {
        matches!(
            main_type(self.content_type).as_str(),
            "text/javascript" | "application/javascript" | "text/ecmascript" | "application/ecmascript"
        )
    }
}

/// The assets that each of the application's assets needs.
#[derive(Default)]
pub(crate) struct AssetNeeds {
    by_url: HashMap<String, Vec<&'static Asset>>,
    /// Those of the assets that know their file, whose URL changes with it in development (#255), by their name
    /// without its extension and their extension.
    by_name: HashMap<(String, String), Vec<&'static Asset>>,
}

impl AssetNeeds {
    /// The needs of `assets`, once the application is built; tells `bundles` theirs.
    ///
    /// # Panics
    ///
    /// When assets need each other in a circle, or as their bundles join them: a mistake of the code, found at startup.
    pub(crate) fn new(assets: &Assets, bundles: &mut Bundles) -> Self {
        let added = &assets.added;
        let mut needs: Vec<Vec<&'static Asset>> = added.iter().map(|asset| asset.needed().to_vec()).collect();
        if needs.iter().all(Vec::is_empty) {
            return Self::default();
        }
        let indexes: HashMap<*const Asset, usize> = added
            .iter()
            .enumerate()
            .map(|(index, asset)| (std::ptr::from_ref(*asset), index))
            .collect();
        let index = |asset: &'static Asset| indexes[&std::ptr::from_ref(asset)];
        // A form needs what its asset does (#245).
        for asset in added {
            for (_, _, form) in asset.forms() {
                needs[index(form)].extend(asset.needed());
            }
        }
        // A need may be brought in any of its forms.
        let edges: Vec<Vec<usize>> = needs
            .iter()
            .map(|needs| {
                let forms = needs.iter().flat_map(|needed| needed.forms().map(|form| form.2));
                needs.iter().copied().chain(forms).map(index).collect()
            })
            .collect();
        if let Some(cycle) = cycle(&edges) {
            let names: Vec<String> = cycle.iter().map(|&at| format!("`{}`", added[at].name())).collect();
            panic!("assets need each other in a circle: {}", names.join(" needs "));
        }

        let parts: Vec<Vec<usize>> = bundles
            .parts()
            .map(|parts| parts.into_iter().map(index).collect())
            .collect();
        // Each asset stands for itself, or for the bundle it is in, after them.
        let mut stands: Vec<usize> = (0..added.len()).collect();
        for (bundle, parts) in parts.iter().enumerate() {
            for &part in parts {
                stands[part] = added.len() + bundle;
            }
        }
        let mut joined: Vec<Vec<usize>> = vec![Vec::new(); added.len() + parts.len()];
        for (at, edges) in edges.iter().enumerate() {
            let outside = edges.iter().map(|&to| stands[to]).filter(|&to| to != stands[at]);
            joined[stands[at]].extend(outside);
        }
        if let Some(cycle) = cycle(&joined) {
            let steps: Vec<String> = cycle
                .windows(2)
                .filter_map(|step| {
                    let (from, to) = edges
                        .iter()
                        .enumerate()
                        .filter(|(at, _)| stands[*at] == step[0])
                        .find_map(|(at, edges)| Some((at, *edges.iter().find(|&&to| stands[to] == step[1])?)))?;
                    Some(format!("`{}` needs `{}`", added[from].name(), added[to].name()))
                })
                .collect();
            panic!(
                "assets need each other in a circle as their bundles join them: {}",
                steps.join(", ")
            );
        }
        let bundled = parts
            .iter()
            .enumerate()
            .map(|(bundle, parts)| {
                let mut outside: Vec<&'static Asset> = Vec::new();
                for needed in parts.iter().flat_map(|&part| &needs[part]) {
                    let known = outside.iter().any(|other| std::ptr::eq(*other, *needed));
                    if stands[index(needed)] != added.len() + bundle && !known {
                        outside.push(needed);
                    }
                }
                outside
            })
            .collect();
        bundles.set_needs(bundled);

        let mut all = Self::default();
        for (asset, needs) in added.iter().zip(needs).filter(|(_, needs)| !needs.is_empty()) {
            if asset.source.is_some()
                && let Some((stem, extension)) = asset.name().rsplit_once('.')
            {
                let name = (stem.to_owned(), extension.to_owned());
                all.by_name.insert(name, needs.clone());
            }
            all.by_url.insert(asset.made().0.clone(), needs);
        }
        all
    }

    /// Whether no asset needs another.
    pub(crate) fn is_empty(&self) -> bool {
        self.by_url.is_empty()
    }

    /// The assets that the one at `url` needs.
    pub(crate) fn of(&self, url: &str) -> &[&'static Asset] {
        if self.is_empty() {
            return &[];
        }
        self.by_url
            .get(url)
            .or_else(|| self.by_name.get(&name_and_hash(url)?.0))
            .map_or(&[], Vec::as_slice)
    }
}

/// A circle in the graph whose node `n` leads to `edges[n]`, its first node last again.
fn cycle(edges: &[Vec<usize>]) -> Option<Vec<usize>> {
    fn visit(at: usize, edges: &[Vec<usize>], done: &mut [bool], path: &mut Vec<usize>) -> bool {
        if let Some(start) = path.iter().position(|&other| other == at) {
            path.drain(..start);
            path.push(at);
            return true;
        }
        if done[at] {
            return false;
        }
        path.push(at);
        if edges[at].iter().any(|&to| visit(to, edges, done, path)) {
            return true;
        }
        path.pop();
        done[at] = true;
        false
    }
    let mut done = vec![false; edges.len()];
    let mut path = Vec::new();
    (0..edges.len())
        .any(|at| visit(at, edges, &mut done, &mut path))
        .then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HeadItem;
    use crate::asset::Bundle;

    static BASE: Asset = Asset::new("needs/base.css", "text/css", b"a {}");
    static MIDDLE: Asset = Asset::new("needs/middle.css", "text/css", b"b {}").needs(&[&BASE]);
    static TOP: Asset = Asset::new("needs/top.css", "text/css", b"c {}").needs(&[&MIDDLE]);
    static ONE: Asset = Asset::new("needs/one.css", "text/css", b"d {}").needs(&[&TWO]);
    static TWO: Asset = Asset::new("needs/two.css", "text/css", b"e {}").needs(&[&ONE]);
    static LOGO: Asset = Asset::new("needs/logo.svg", "image/svg+xml", b"<svg/>");
    static BADGE: Asset = Asset::new("needs/badge.css", "text/css", b"f {}").needs(&[&LOGO]);

    fn needs(assets: &[&'static Asset], bundle: Option<Bundle>) -> (AssetNeeds, Assets, Bundles) {
        let (mut served, mut bundles) = (Assets::default(), Bundles::default());
        for asset in assets {
            served.add(asset);
        }
        if let Some(bundle) = bundle {
            bundles.add(bundle, &mut served);
        }
        (AssetNeeds::new(&served, &mut bundles), served, bundles)
    }

    #[test]
    fn an_asset_serves_what_it_needs() {
        let (needs, served, _) = needs(&[&TOP], None);

        assert!(served.by_url.contains_key(BASE.url()));
        assert_eq!(needs.of(TOP.url())[0].name(), "needs/middle.css");
        assert!(needs.of(BASE.url()).is_empty());
    }

    #[test]
    fn a_bundle_needs_what_its_parts_need_outside_it() {
        let (_, _, mut bundles) = needs(&[], Some(Bundle::styles("needs/all.css", [&MIDDLE, &TOP])));

        let mut item = HeadItem::style(TOP.url());
        bundles.finish(true, HashMap::new(), None);
        bundles.apply(&mut item);
        let needed: Vec<&str> = bundles.needed(&item.url).iter().map(|asset| asset.name()).collect();
        assert_eq!(needed, ["needs/base.css"]);
    }

    #[test]
    #[should_panic(expected = "`needs/one.css` needs `needs/two.css` needs `needs/one.css`")]
    fn a_circle_is_refused() {
        needs(&[&ONE], None);
    }

    #[test]
    #[should_panic(expected = "as their bundles join them: ")]
    fn a_circle_through_a_bundle_is_refused() {
        needs(&[], Some(Bundle::styles("needs/all.css", [&BASE, &TOP])));
    }

    #[test]
    #[should_panic(expected = "its part `needs/top.css` needs `needs/middle.css`, which comes after it")]
    fn a_bundle_joins_a_part_after_what_it_needs() {
        needs(&[], Some(Bundle::styles("needs/all.css", [&TOP, &MIDDLE])));
    }

    #[test]
    #[should_panic(expected = "needs `needs/logo.svg`, which is `image/svg+xml`")]
    fn only_style_sheets_and_scripts_are_needed() {
        needs(&[&BADGE], None);
    }
}

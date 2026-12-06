//! Bundles: several assets served as one (#182).

use std::collections::HashMap;
use std::fmt;

use super::{Asset, Assets, css, integrity_of};
use crate::head::{HeadItem, HeadKind, LinkRel};

/// Several [assets](Asset) served as one file: a head item that asks for any of them, its parts, gets the bundle,
/// once, where the first part was asked for. [`AppBuilder::bundle`](crate::AppBuilder::bundle) adds one.
///
/// - [`Bundle::styles`] joins style sheets into one when the application is built, so each reads as on its own: their
///   relative `url()`s are written relative to the bundle's folder, their source map comments go, and an `@import` is
///   refused (see [`AppBuilder::bundle`](crate::AppBuilder::bundle)).
/// - [`Bundle::covering`] is a file the application's bundler (esbuild) made of its parts, as one script of several
///   ES modules, which Bails could not join. Bails trusts it to hold its parts: that is the application's promise. In
///   [`Mode::Development`](crate::Mode::Development), where the parts load on their own, nothing hides a part it
///   lacks.
///
/// Bundles are written in [`Mode::Production`](crate::Mode::Production), and the parts in development, where each
/// keeps its own name, content and source map; [`AppBuilder::bundling`](crate::AppBuilder::bundling) says otherwise.
/// The parts and the bundle are served in both modes.
///
/// A part's head item is written as the bundle only when it agrees with the bundle's on everything but its URL, its
/// integrity and its place: a style sheet without `media` or `crossorigin`; a script that is a module or classic, and
/// deferred or not, as the bundle is, and neither `async` nor with `crossorigin`. Another keeps its part, which then
/// loads on its own, beside the bundle when another part brings it; development warns of it, once. The item gets the
/// bundle's `integrity`, so no item without one takes the place of one with it; in development, a part's item keeps
/// its own, which the browser checks, so a wrong hash shows there first.
///
/// The style sheets and modules of the templates' `<bails:head>`s are items as the components' (#36), so they get the
/// bundle too; an asset's URL written into the markup, as an `<img>`'s, stays the part's.
///
/// ```
/// use bails::asset::{Asset, Bundle};
///
/// static LOOK: Asset = Asset::new("shop/look.css", "text/css; charset=utf-8", b".cart { display: grid }");
/// static ICONS: Asset = Asset::new("shop/icons.css", "text/css; charset=utf-8", b".icon { inline-size: 1em }");
///
/// let app = bails::App::builder()
///     .bundle(Bundle::styles("shop/all.css", [&LOOK, &ICONS]))
///     .build();
/// ```
pub struct Bundle {
    made: Made,
    parts: Vec<&'static Asset>,
    classic: bool,
    defer: bool,
}

enum Made {
    /// Style sheets joined, under this name.
    Styles(String),
    /// A file made of the parts.
    Covering(&'static Asset),
}

impl Bundle {
    /// The style sheets `parts`, joined in their order into one served as `name`, a path below `/_bails/` as an
    /// asset's, with a hash of its content.
    pub fn styles(name: impl Into<String>, parts: impl IntoIterator<Item = &'static Asset>) -> Self {
        Self {
            made: Made::Styles(name.into()),
            parts: parts.into_iter().collect(),
            classic: false,
            defer: false,
        }
    }

    /// `bundle`, a file the application's bundler made of `parts`, served in their place: of the same content type,
    /// scripts or style sheets. It is trusted to hold them.
    pub fn covering(bundle: &'static Asset, parts: impl IntoIterator<Item = &'static Asset>) -> Self {
        Self {
            made: Made::Covering(bundle),
            parts: parts.into_iter().collect(),
            classic: false,
            defer: false,
        }
    }

    /// A bundle of scripts written as a classic script, not an ES module: its parts' items are classic.
    pub fn classic(mut self) -> Self {
        self.classic = true;
        self
    }

    /// A bundle of scripts written with `defer`: its parts' items are deferred.
    pub fn defer(mut self) -> Self {
        self.defer = true;
        self
    }

    fn name(&self) -> &str {
        match &self.made {
            Made::Styles(name) => name,
            Made::Covering(asset) => asset.name(),
        }
    }
}

impl fmt::Debug for Bundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bundle")
            .field("name", &self.name())
            .field("parts", &self.parts.iter().map(|part| part.name()).collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// The main type of `content_type`, lowercase, without its parameters.
fn main_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// Whether `content_type` is a style sheet in UTF-8, or in no charset said.
fn is_utf8_css(content_type: &str) -> bool {
    let mut parts = content_type.split(';');
    parts
        .next()
        .is_some_and(|main| main.trim().eq_ignore_ascii_case("text/css"))
        && parts.all(|parameter| match parameter.split_once('=') {
            Some((name, value)) if name.trim().eq_ignore_ascii_case("charset") => {
                value.trim().trim_matches('"').eq_ignore_ascii_case("utf-8")
            }
            _ => true,
        })
}

/// Refuses the bundle `name`, for `problem`.
fn fail(name: &str, problem: String) -> ! {
    panic!("the bundle `{name}` cannot be served: {problem}")
}

/// A bundle, built.
struct Built {
    url: String,
    integrity: String,
    /// What its parts' items must agree on to be written as the bundle: a script's or a style sheet's; none for
    /// other files.
    shape: Option<HeadItem>,
}

/// The application's bundles, and the `integrity` of its assets when it gives them (#182): what the head items that
/// ask for the assets become.
#[derive(Default)]
pub(crate) struct Bundles {
    built: Vec<Built>,
    /// Which bundle each part's URL belongs to.
    by_part: HashMap<String, usize>,
    /// Whether parts are written as their bundles.
    bundling: bool,
    /// The `integrity` of each asset and bundle by URL, when the application gives them.
    integrity: HashMap<String, String>,
}

impl Bundles {
    /// Builds `bundle`, and serves it and its parts from `assets`.
    ///
    /// # Panics
    ///
    /// When the bundle has no parts, a part is the bundle or in another bundle, or the bundle in another, a part is not
    /// of the bundle's content type, a style sheet cannot be joined, or a name is malformed: mistakes of the code, found
    /// at startup.
    pub(crate) fn add(&mut self, bundle: Bundle, assets: &mut Assets) {
        let name = bundle.name().to_owned();
        if bundle.parts.is_empty() {
            fail(&name, "it has no parts".into());
        }
        let (url, integrity, content_type) = match &bundle.made {
            Made::Styles(_) => {
                if bundle.classic || bundle.defer {
                    fail(&name, "a bundle of style sheets is neither classic nor deferred".into());
                }
                if let Some(part) = bundle.parts.iter().find(|part| !is_utf8_css(part.content_type())) {
                    fail(
                        &name,
                        format!(
                            "its part `{}` is `{}`, not a style sheet in UTF-8",
                            part.name(),
                            part.content_type()
                        ),
                    );
                }
                let sheets: Vec<(&str, &[u8])> = bundle.parts.iter().map(|part| (part.name(), part.bytes())).collect();
                let bytes = css::join(&name, &sheets).unwrap_or_else(|problem| fail(&name, problem));
                let integrity = integrity_of(&bytes);
                let url = assets.add_built(&name, "text/css; charset=utf-8", bytes);
                (url, integrity, "text/css".to_owned())
            }
            Made::Covering(asset) => {
                let content_type = main_type(asset.content_type());
                if let Some(part) = bundle
                    .parts
                    .iter()
                    .find(|part| main_type(part.content_type()) != content_type)
                {
                    fail(
                        &name,
                        format!(
                            "its part `{}` is `{}`, not `{content_type}`",
                            part.name(),
                            part.content_type()
                        ),
                    );
                }
                assets.add(asset);
                (asset.url().to_owned(), asset.integrity().to_owned(), content_type)
            }
        };
        let shape = match content_type.as_str() {
            "text/css" => Some(HeadItem::style("").shape()),
            "text/javascript" | "application/javascript" | "text/ecmascript" | "application/ecmascript" => {
                let mut script = HeadItem::script("");
                if bundle.classic {
                    script = script.classic();
                }
                if bundle.defer {
                    script = script.defer();
                }
                Some(script.shape())
            }
            _ => None,
        };
        if self.by_part.contains_key(&url) {
            fail(&name, "it is a part of another bundle".into());
        }
        let index = self.built.len();
        for part in &bundle.parts {
            assets.add(part);
            let part_url = part.url();
            if part_url == url {
                fail(&name, format!("its part `{}` is the bundle", part.name()));
            }
            if self.built.iter().any(|built| built.url == part_url) {
                fail(&name, format!("its part `{}` is another bundle", part.name()));
            }
            match self.by_part.insert(part_url.to_owned(), index) {
                Some(other) if other != index => fail(
                    &name,
                    format!(
                        "its part `{}` is a part of the bundle {} too",
                        part.name(),
                        self.built[other].url
                    ),
                ),
                _ => {}
            }
        }
        self.built.push(Built { url, integrity, shape });
    }

    /// Sets whether parts are written as their bundles, and the `integrity` to give the head items of each asset that
    /// have none, if any: once the application is built.
    pub(crate) fn finish(&mut self, bundling: bool, integrity: Option<HashMap<String, String>>) {
        self.bundling = bundling;
        self.integrity = integrity.unwrap_or_default();
    }

    /// Whether no head item changes.
    pub(crate) fn is_empty(&self) -> bool {
        self.built.is_empty() && self.integrity.is_empty()
    }

    /// Makes `item` its bundle's when it is a part's, agrees with it, and parts are written as their bundles; and
    /// gives an asset's item its `integrity` when the application gives them. What is wrong with a part's item that
    /// does not agree, for a warning.
    pub(crate) fn apply(&self, item: &mut HeadItem) -> Option<String> {
        let mut problem = None;
        if let Some(built) = self.by_part.get(&item.url).map(|&index| &self.built[index]) {
            match &built.shape {
                Some(shape) if shape.kind == item.kind && *shape == item.shape() => {
                    if self.bundling {
                        item.url.clone_from(&built.url);
                        item.set_integrity(built.integrity.clone());
                        return None;
                    }
                }
                Some(shape) if shape.kind == item.kind => {
                    let mut bundled = shape.clone();
                    bundled.url.clone_from(&built.url);
                    problem = Some(format!(
                        "the head item {} is a part of the bundle {} but not as the bundle is written, {}: it loads on \
                         its own, beside the bundle when another part brings it",
                        item.html(),
                        built.url,
                        bundled.html()
                    ));
                }
                _ => {}
            }
        }
        let integral = match item.kind {
            HeadKind::Script | HeadKind::Style => true,
            HeadKind::Related => matches!(item.rel(), Some(LinkRel::Preload | LinkRel::ModulePreload)),
            _ => false,
        };
        if integral
            && item.integrity_hashes().is_none()
            && let Some(integrity) = self.integrity.get(&item.url)
        {
            item.set_integrity(integrity.clone());
        }
        problem
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::head::CrossOrigin;

    static LOOK: Asset = Asset::new(
        "widgets/look.css",
        "text/css; charset=utf-8",
        b"a { background: url(img/a.svg) }",
    );
    static PRINT: Asset = Asset::new("shop/print.css", "text/css", b"\xEF\xBB\xBF@charset \"utf-8\";\nb {}");
    static A_JS: Asset = Asset::new("shop/a.js", "text/javascript; charset=utf-8", b"export const a = 1;");
    static B_JS: Asset = Asset::new("shop/b.js", "text/javascript; charset=utf-8", b"export const b = 2;");
    static ALL_JS: Asset = Asset::new(
        "shop/all.js",
        "text/javascript; charset=utf-8",
        b"const a = 1; const b = 2;",
    );

    fn bundles(bundling: bool, more: impl FnOnce(&mut Bundles, &mut Assets)) -> (Bundles, Assets) {
        let mut assets = Assets::new();
        let mut bundles = Bundles::default();
        bundles.add(Bundle::styles("site/all.css", [&LOOK, &PRINT]), &mut assets);
        bundles.add(Bundle::covering(&ALL_JS, [&A_JS, &B_JS]), &mut assets);
        more(&mut bundles, &mut assets);
        bundles.finish(bundling, None);
        (bundles, assets)
    }

    #[test]
    fn style_sheets_are_joined_into_one_file_served_at_a_hashed_url() {
        let (bundles, assets) = bundles(true, |_, _| {});
        let built = &bundles.built[0];
        let served = &assets.by_url[&built.url];

        assert!(
            built.url.starts_with("/_bails/site/all-") && built.url.ends_with(".css"),
            "{}",
            built.url
        );
        assert_eq!(
            served.bytes.as_ref(),
            b"a { background: url(../widgets/img/a.svg) }\n\nb {}\n"
        );
        assert_eq!(served.content_type, "text/css; charset=utf-8");
        assert_eq!(built.integrity, integrity_of(&served.bytes));
        for part in [&LOOK, &PRINT, &A_JS, &B_JS, &ALL_JS] {
            assert!(assets.by_url.contains_key(part.url()), "{} is served", part.name());
        }
    }

    #[test]
    fn a_parts_item_becomes_its_bundles_with_the_bundles_integrity() {
        let (bundles, _) = bundles(true, |_, _| {});
        let mut style = HeadItem::style(PRINT.url()).integrity(PRINT.integrity()).at_body_end();
        let mut script = HeadItem::script(B_JS.url());

        assert_eq!(bundles.apply(&mut style), None);
        assert_eq!(bundles.apply(&mut script), None);

        assert_eq!(
            style,
            HeadItem::style(&bundles.built[0].url)
                .integrity(&bundles.built[0].integrity)
                .at_body_end()
        );
        assert_eq!(script, HeadItem::script(ALL_JS.url()).integrity(ALL_JS.integrity()));
    }

    #[test]
    fn without_bundling_a_part_stays_with_its_own_integrity() {
        let (bundles, _) = bundles(false, |_, _| {});
        let asked = HeadItem::style(LOOK.url()).integrity(LOOK.integrity());
        let mut item = asked.clone();

        assert_eq!(bundles.apply(&mut item), None);
        assert_eq!(item, asked);
    }

    #[test]
    fn a_parts_item_that_differs_from_the_bundles_keeps_its_part_with_a_warning() {
        for bundling in [true, false] {
            let (bundles, _) = bundles(bundling, |_, _| {});
            for asked in [
                HeadItem::style(LOOK.url()).media("print"),
                HeadItem::style(LOOK.url()).crossorigin(CrossOrigin::Anonymous),
                HeadItem::script(A_JS.url()).asynchronous(),
                HeadItem::script(A_JS.url()).classic(),
                HeadItem::script(A_JS.url()).defer(),
            ] {
                let mut item = asked.clone();
                let problem = bundles.apply(&mut item).expect("a warning");
                assert_eq!(item, asked);
                assert!(problem.contains("but not as the bundle is written"), "{problem}");
            }
        }
    }

    #[test]
    fn a_classic_deferred_bundle_takes_classic_deferred_parts() {
        static C_JS: Asset = Asset::new("legacy/c.js", "text/javascript", b"var c = 3;");
        static ALL_LEGACY: Asset = Asset::new("legacy/all.js", "text/javascript", b"var c = 3;");
        let (bundles, _) = bundles(true, |bundles, assets| {
            bundles.add(Bundle::covering(&ALL_LEGACY, [&C_JS]).classic().defer(), assets);
        });
        let mut item = HeadItem::script(C_JS.url()).classic().defer();
        let mut module = HeadItem::script(C_JS.url());

        assert_eq!(bundles.apply(&mut item), None);
        assert_eq!(item.url, ALL_LEGACY.url());
        assert!(bundles.apply(&mut module).is_some());
    }

    #[test]
    fn links_and_items_of_another_kind_stay_as_they_are() {
        let (bundles, _) = bundles(true, |_, _| {});
        for asked in [
            HeadItem::preload(crate::head::Preload::Style, LOOK.url()),
            HeadItem::script(LOOK.url()),
        ] {
            let mut item = asked.clone();
            assert_eq!(bundles.apply(&mut item), None);
            assert_eq!(item, asked);
        }
    }

    #[test]
    fn the_application_may_give_its_assets_items_their_integrity() {
        let mut assets = Assets::new();
        let mut bundles = Bundles::default();
        assets.add(&LOOK);
        assets.add(&A_JS);
        bundles.finish(false, Some(assets.integrities()));
        let mut style = HeadItem::style(LOOK.url());
        let mut preload = HeadItem::link(LinkRel::ModulePreload, A_JS.url());
        let mut kept = HeadItem::script(A_JS.url()).integrity("sha256-AAAA");
        let mut other = HeadItem::script("/elsewhere.js");

        for item in [&mut style, &mut preload, &mut kept, &mut other] {
            bundles.apply(item);
        }

        assert_eq!(style.integrity_hashes(), Some(LOOK.integrity()));
        assert_eq!(preload.integrity_hashes(), Some(A_JS.integrity()));
        assert_eq!(kept.integrity_hashes(), Some("sha256-AAAA"));
        assert_eq!(other.integrity_hashes(), None);
    }

    #[test]
    #[should_panic(expected = "the bundle `site/none.css` cannot be served: it has no parts")]
    fn a_bundle_without_parts_is_refused() {
        Bundles::default().add(Bundle::styles("site/none.css", []), &mut Assets::new());
    }

    #[test]
    #[should_panic(expected = "is a part of the bundle")]
    fn a_part_of_two_bundles_is_refused() {
        bundles(true, |bundles, assets| {
            bundles.add(Bundle::styles("site/other.css", [&LOOK]), assets);
        });
    }

    #[test]
    #[should_panic(expected = "its part `shop/all.js` is the bundle")]
    fn a_bundle_that_is_its_own_part_is_refused() {
        Bundles::default().add(Bundle::covering(&ALL_JS, [&ALL_JS]), &mut Assets::new());
    }

    #[test]
    #[should_panic(expected = "its part `shop/all.js` is another bundle")]
    fn a_bundle_that_is_a_part_of_another_is_refused() {
        bundles(true, |bundles, assets| {
            static MORE: Asset = Asset::new("shop/more.js", "text/javascript", b"");
            bundles.add(Bundle::covering(&MORE, [&ALL_JS]), assets);
        });
    }

    #[test]
    #[should_panic(expected = "its part `shop/a.js` is `text/javascript; charset=utf-8`, not a style sheet")]
    fn a_style_bundle_takes_style_sheets_alone() {
        Bundles::default().add(Bundle::styles("site/x.css", [&LOOK, &A_JS]), &mut Assets::new());
    }

    #[test]
    #[should_panic(expected = "its part `widgets/look.css` is `text/css; charset=utf-8`, not `text/javascript`")]
    fn a_covering_bundle_takes_parts_of_its_type_alone() {
        Bundles::default().add(Bundle::covering(&ALL_JS, [&A_JS, &LOOK]), &mut Assets::new());
    }

    #[test]
    #[should_panic(expected = "`widgets/bad.css` has the URL `../../x.png`, which climbs above /_bails/")]
    fn a_style_sheet_that_cannot_be_joined_is_refused() {
        static BAD: Asset = Asset::new("widgets/bad.css", "text/css", b"a { b: url(../../x.png) }");
        Bundles::default().add(Bundle::styles("site/x.css", [&BAD]), &mut Assets::new());
    }

    #[test]
    fn content_types() {
        assert!(is_utf8_css("text/css"));
        assert!(is_utf8_css("Text/CSS; Charset=\"UTF-8\""));
        assert!(!is_utf8_css("text/css; charset=iso-8859-1"));
        assert!(!is_utf8_css("text/plain"));
        assert_eq!(main_type("Text/JavaScript; charset=utf-8"), "text/javascript");
    }
}

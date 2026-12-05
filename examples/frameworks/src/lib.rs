//! Bootstrap's and daisyUI's own style sheets (#223), which the examples serve for the looks and themes of Antilia
//! Widgets that are made of them. The widgets bring only the sheets that bridge a framework to them
//! (`look-bootstrap.css`); a page in Bootstrap's look, or under one of Bootstrap's themes, needs Bootstrap's own
//! sheet too, and one in daisyUI's look daisyUI's.
//!
//! The sheets are those of Bootstrap 5.3.9 and daisyUI 5.7.50, the versions Advanced Widgets' demo pins, each under
//! its MIT license, next to it in `vendor/`. `scripts/fetch.mjs` takes them out of their npm tarballs, whose integrity
//! it pins, and its `--check`, which CI runs, fails unless the committed files are those. They hold no URL but `data:`
//! ones, so a page that uses them fetches nothing else, and nothing from a third party.
//!
//! An example serves them with [`FrameworksExt::frameworks`], and its styled element asks for those its theme and its
//! look need, before every other sheet, so the widgets' and the page's win over them:
//!
//! ```ignore
//! let app = App::builder().widgets().frameworks();
//! let body = Body(page).look(|page: &Page| page.look).theme(|page: &Page| page.theme.clone()).brings(Frameworks::styles);
//! ```
//!
//! A page loads a framework's sheet only while its theme or its look needs it. An Ajax answer adds the sheets it asks
//! for after those the page has, and takes none away, so a page whose new theme or look needs another framework, or
//! no longer needs one, loads anew, and one whose frameworks stay the same is updated by Ajax:
//! [`Frameworks::follow`] tells which.

use antilia_widgets::{Look, Theme};
use bails::AppBuilder;
use bails::asset::Asset;
use serde::{Deserialize, Serialize};

/// Bootstrap's style sheet, `bootstrap.min.css` of Bootstrap 5.3.9.
pub static BOOTSTRAP: Asset = Asset::new(
    "frameworks/bootstrap.min.css",
    "text/css; charset=utf-8",
    include_bytes!("../vendor/bootstrap.min.css"),
);

/// daisyUI's style sheet, `daisyui.css` of daisyUI 5.7.50.
pub static DAISYUI: Asset = Asset::new(
    "frameworks/daisyui.css",
    "text/css; charset=utf-8",
    include_bytes!("../vendor/daisyui.css"),
);

/// Serves the frameworks' style sheets, with [`frameworks`](FrameworksExt::frameworks).
pub trait FrameworksExt {
    /// The application, serving [`BOOTSTRAP`] and [`DAISYUI`].
    fn frameworks(self) -> Self;
}

impl FrameworksExt for AppBuilder {
    fn frameworks(self) -> Self {
        self.asset(&BOOTSTRAP).asset(&DAISYUI)
    }
}

/// The frameworks whose style sheets a theme and a look need, which a page keeps in its state to know those it loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frameworks {
    bootstrap: bool,
    daisyui: bool,
}

impl Frameworks {
    /// Those `theme` and `look` need: Bootstrap's for one of Bootstrap's themes or a look made of Bootstrap's, and
    /// daisyUI's for a look made of daisyUI's.
    pub fn of(theme: Option<&Theme>, look: Option<&Look>) -> Self {
        Frameworks {
            bootstrap: theme.is_some_and(|theme| theme.bootstrap_mode().is_some())
                || look.is_some_and(|look| look.uses(Look::BOOTSTRAP)),
            daisyui: look.is_some_and(|look| look.uses(Look::DAISYUI)),
        }
    }

    /// Their style sheets.
    pub fn sheets(self) -> Vec<&'static Asset> {
        [(self.bootstrap, &BOOTSTRAP), (self.daisyui, &DAISYUI)]
            .into_iter()
            .filter_map(|(needed, sheet)| needed.then_some(sheet))
            .collect()
    }

    /// The style sheets `theme` and `look` need, for [`Styled::brings`](antilia_widgets::Styled::brings).
    pub fn styles(theme: Option<&Theme>, look: Option<&Look>) -> Vec<&'static Asset> {
        Frameworks::of(theme, look).sheets()
    }

    /// Becomes those `theme` and `look` need, the page's new theme and look; `true` when they are others, and the page
    /// must load anew for its sheets to be those, in their order.
    pub fn follow(&mut self, theme: Option<&Theme>, look: Option<&Look>) -> bool {
        let needed = Frameworks::of(theme, look);
        let changed = needed != *self;
        *self = needed;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_or_a_theme_of_a_framework_needs_its_sheet() {
        let names = |theme: &Theme, look: &Look| -> Vec<&str> {
            Frameworks::styles(Some(theme), Some(look))
                .into_iter()
                .map(Asset::url)
                .collect()
        };
        assert!(names(&Theme::DEFAULT, &Look::ANTILIA).is_empty());
        assert_eq!(names(&Theme::DEFAULT, &Look::BOOTSTRAP), [BOOTSTRAP.url()]);
        assert_eq!(names(&Theme::BOOTSTRAP_DARK, &Look::ANTILIA), [BOOTSTRAP.url()]);
        assert_eq!(names(&Theme::DARK, &Look::DAISYUI), [DAISYUI.url()]);
        let mixed = Look::DAISYUI.with(antilia_widgets::Aspect::Color, Look::BOOTSTRAP);
        assert_eq!(names(&Theme::DARK, &mixed), [BOOTSTRAP.url(), DAISYUI.url()]);
        assert!(Frameworks::styles(None, None).is_empty());
    }

    #[test]
    fn following_a_choice_tells_whether_the_frameworks_change() {
        let mut shown = Frameworks::default();
        assert!(!shown.follow(Some(&Theme::DARK), Some(&Look::ANTILIA)));
        assert!(shown.follow(Some(&Theme::DARK), Some(&Look::BOOTSTRAP)));
        assert!(!shown.follow(Some(&Theme::BOOTSTRAP), Some(&Look::BOOTSTRAP)));
        assert!(!shown.follow(Some(&Theme::BOOTSTRAP), Some(&Look::ANTILIA)));
        assert!(shown.follow(Some(&Theme::DEFAULT), Some(&Look::ANTILIA)));
        assert_eq!(shown, Frameworks::default());
    }

    #[test]
    fn the_frameworks_are_kept_in_a_pages_state() {
        let shown = Frameworks::of(Some(&Theme::DARK), Some(&Look::DAISYUI));
        let bytes = postcard::to_allocvec(&shown).expect("written");
        assert_eq!(postcard::from_bytes::<Frameworks>(&bytes).expect("read"), shown);
    }

    #[test]
    fn the_sheets_are_the_vendored_files() {
        assert!(
            BOOTSTRAP
                .bytes()
                .starts_with(b"@charset \"UTF-8\";/*!\n * Bootstrap  v5.3.9")
        );
        assert!(std::str::from_utf8(DAISYUI.bytes()).is_ok_and(|css| css.contains("daisyUI")));
    }
}

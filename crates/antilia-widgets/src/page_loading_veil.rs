//! Advanced Widgets' veil over a page while it loads (#420).

use bails::{Component, Head, HeadItem, Markup, RenderContext, Result};

use crate::{assets, modules};

/// The class that veils the page's `<html>`.
pub const CSS_CLASS: &str = "antilia-page-loading";

/// The media of the style sheet that lifts the veil in a browser that runs no script.
pub const NO_SCRIPT_MEDIA: &str = "(scripting: none)";

/// Advanced Widgets' `PageLoadingVeilBehavior`: veils the page's `<html>` until its modules have started.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageLoadingVeil;

impl<S> Component<S> for PageLoadingVeil {
    fn deaf() -> bool {
        true
    }

    fn is_deaf(&self) -> bool {
        true
    }

    fn loadless() -> bool {
        true
    }

    fn is_loadless(&self) -> bool {
        true
    }

    fn handleless() -> bool {
        true
    }

    fn is_handleless(&self) -> bool {
        true
    }

    fn render(&self, _markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.append_html_attribute("class", CSS_CLASS, " ")
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(assets::PAGE_LOADING_VEIL_CSS.url());
        head.add(HeadItem::style(assets::PAGE_LOADING_VEIL_NOSCRIPT_CSS.url()).media(NO_SCRIPT_MEDIA));
        head.script(modules::PAGE_LOADING_VEIL_JS.url());
        Ok(())
    }
}

//! The development aids of an application in [`Mode::Development`] (#184), which it asks for with
//! [`AppBuilder::client_log`](crate::AppBuilder::client_log) and
//! [`AppBuilder::debug_bar`](crate::AppBuilder::debug_bar), as Wicket's Ajax debug mode and its debug bar:
//!
//! - The log of the Ajax calls in the browser's console: each call's event, element, URL and fields as it goes, and
//!   its answer as it comes. The state tokens, the request token, the link keys and the tickets are cut to their first
//!   4 characters, the values of password fields hidden, and the markup of the updates told by its size alone.
//! - The debug bar, at the bottom of each page: the size of the page's state as the store keeps it, the size of the
//!   session's data, and the page's version, after every event. Never an id, a token or what the session holds.
//!
//! Both come from a script of their own, `/_bails/debug-<hash>.js`, with a style sheet for the bar,
//! `/_bails/debug-<hash>.css`, which the client's tests build from `client/src/debug.ts` and
//! `client/src/inspector.ts` and check, as the client's.
//! They are served only by an application in development mode that asks for an aid, and so only to the machines near
//! it (#272), as any of its requests; the page writes them after the client's script, with the answer's nonce under a
//! Content Security Policy (#183), and the bar's look comes from the style sheet alone. The bar's sizes come in the
//! page's `<meta name="bails-debug">`, and then in the [`debug`](crate::ajax::AjaxResponse::debug) of each event's
//! answer.
//!
//! The bar shows figures of the application's own too (#1149), those of
//! [`AppBuilder::debug_figure`](crate::AppBuilder::debug_figure), as the text they give.
//!
//! Its panel shows the components rendered, with their types, places in the templates and render times (#1394).
//!
//! [`Mode::Production`] never writes nor serves them, even when asked: the build logs a warning and leaves them out.

use crate::Mode;
use crate::ajax::{DebugFigure, DebugRender, DebugSizes};
use crate::app::base::{self, BasePath};
use crate::asset::Asset;
use crate::current::CurrentRequest;
use crate::html::HtmlWriter;

/// The script of the development aids, built from `client/src/debug.ts`.
pub(crate) static SCRIPT: Asset = Asset::new(
    "debug.js",
    "text/javascript; charset=utf-8",
    include_bytes!("../../assets/debug.js"),
);

/// The style sheet of the debug bar.
pub(crate) static STYLE: Asset = Asset::new(
    "debug.css",
    "text/css; charset=utf-8",
    include_bytes!("../../assets/debug.css"),
);

/// The name of the page's `<meta>` that tells the script which aids are on, in its `content`: `log`, `bar`, or both,
/// separated by a space; with the bar, the sizes and the version in its `data-state`, `data-session` and
/// `data-version`, the application's figures, as JSON, in its `data-figures`, and the components rendered in its
/// `data-rendered`.
pub(crate) const META: &str = "bails-debug";

/// The most figures of the application's own the bar shows.
pub(crate) const MAX_FIGURES: usize = 20;

/// The most characters of a figure's value.
const MAX_VALUE: usize = 200;

/// A figure of the application's own (#1149): its name, and what gives its value for a request.
pub(crate) struct Figure {
    pub(crate) name: String,
    pub(crate) value: Box<dyn Fn(&CurrentRequest) -> String + Send + Sync>,
}

impl Figure {
    /// What the bar shows of `figures` for the request being answered, each value cut to [`MAX_VALUE`].
    pub(crate) fn shown(figures: &[Self]) -> Vec<DebugFigure> {
        let Some(request) = crate::current::request().filter(|_| !figures.is_empty()) else {
            return Vec::new();
        };
        figures
            .iter()
            .map(|figure| DebugFigure {
                name: figure.name.clone(),
                value: (figure.value)(&request).chars().take(MAX_VALUE).collect(),
            })
            .collect()
    }
}

/// The development aids an application turned on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DebugAids {
    /// The log of the Ajax calls in the browser's console.
    pub(crate) log: bool,
    /// The debug bar.
    pub(crate) bar: bool,
}

impl DebugAids {
    /// The aids an application in `mode` that asked for the log and the bar has: none in [`Mode::Production`], with a
    /// warning logged when it asked for any.
    pub(crate) fn new(mode: Mode, log: bool, bar: bool) -> Option<Self> {
        if let Some(refused) = refused(mode, log, bar) {
            tracing::warn!("{refused}");
        }
        (mode == Mode::Development && (log || bar)).then_some(Self { log, bar })
    }

    /// The assets the aids need served.
    pub(crate) fn assets(&self) -> impl Iterator<Item = &'static Asset> {
        [Some(&SCRIPT), self.bar.then_some(&STYLE)].into_iter().flatten()
    }

    /// The page's `<meta>`, script and style sheet of the aids, to write after the client's script, with the page's
    /// `sizes`, the application's `figures`, the components `rendered` and the answer's `nonce`, below the
    /// application's `base` path (#199).
    pub(crate) fn markup(
        &self,
        sizes: DebugSizes,
        figures: &[DebugFigure],
        rendered: Option<&DebugRender>,
        nonce: Option<&str>,
        base: Option<&BasePath>,
    ) -> String {
        let mut writer = HtmlWriter::new();
        let content = match (self.log, self.bar) {
            (true, true) => "log bar",
            (true, false) => "log",
            (false, _) => "bar",
        };
        writer.markup("<meta");
        writer.attribute("name", META);
        writer.attribute("content", content);
        if self.bar {
            writer.attribute("data-state", &sizes.state.to_string());
            writer.attribute("data-session", &sizes.session.to_string());
            writer.attribute("data-version", &sizes.version.to_string());
            if !figures.is_empty() {
                let json = serde_json::to_string(figures).expect("names and values are written as JSON");
                writer.attribute("data-figures", &json);
            }
            if let Some(rendered) = rendered {
                let json = serde_json::to_string(rendered).expect("components are written as JSON");
                writer.attribute("data-rendered", &json);
            }
        }
        writer.markup(">");
        if self.bar {
            writer.markup("<link");
            writer.attribute("rel", "stylesheet");
            writer.attribute("href", &base::join(base, STYLE.url()));
            if let Some(nonce) = nonce {
                writer.attribute("nonce", nonce);
            }
            writer.markup(">");
        }
        writer.markup("<script");
        writer.attribute("src", &base::join(base, SCRIPT.url()));
        if let Some(nonce) = nonce {
            writer.attribute("nonce", nonce);
        }
        writer.markup("></script>");
        writer.into_string()
    }
}

/// The warning an application in `mode` that asked for the log and the bar gets: one in [`Mode::Production`] that
/// asked for any, which never writes them.
fn refused(mode: Mode, log: bool, bar: bool) -> Option<String> {
    let asked: Vec<&str> = [(log, "`client_log`"), (bar, "`debug_bar`")]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
    (mode == Mode::Production && !asked.is_empty()).then(|| {
        format!(
            "the application runs in production mode, which never writes the development aids: {} left out",
            asked.join(" and ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_has_no_aid_and_says_so_when_it_asked_for_any() {
        assert_eq!(DebugAids::new(Mode::Production, true, true), None);
        assert_eq!(
            refused(Mode::Production, true, true).as_deref(),
            Some(
                "the application runs in production mode, which never writes the development aids: `client_log` and \
                 `debug_bar` left out"
            )
        );
        assert!(
            refused(Mode::Production, false, true)
                .unwrap()
                .contains("`debug_bar` left out")
        );
        assert_eq!(refused(Mode::Production, false, false), None);
        for (log, bar) in [(true, true), (true, false), (false, true)] {
            assert_eq!(refused(Mode::Development, log, bar), None);
        }
    }

    #[test]
    fn development_has_the_aids_it_asked_for() {
        assert_eq!(DebugAids::new(Mode::Development, false, false), None);
        assert_eq!(
            DebugAids::new(Mode::Development, true, false),
            Some(DebugAids { log: true, bar: false })
        );
        let both = DebugAids::new(Mode::Development, true, true).unwrap();
        assert_eq!(both.assets().count(), 2);
        assert_eq!(DebugAids { log: true, bar: false }.assets().count(), 1);
    }

    #[test]
    fn the_markup_carries_sizes_only_with_the_bar() {
        let sizes = DebugSizes {
            state: 120,
            session: 7,
            version: 3,
        };

        let log = DebugAids { log: true, bar: false }.markup(sizes, &[], None, None, None);
        assert!(
            log.starts_with("<meta name=\"bails-debug\" content=\"log\"><script src=\"/_bails/debug-"),
            "{log}"
        );
        assert!(!log.contains("data-") && !log.contains("stylesheet"), "{log}");

        let bar = DebugAids { log: false, bar: true }.markup(sizes, &[], None, Some("n0nce"), None);
        assert!(
            bar.starts_with(
                "<meta name=\"bails-debug\" content=\"bar\" data-state=\"120\" data-session=\"7\" data-version=\"3\">\
                 <link rel=\"stylesheet\" href=\"/_bails/debug-"
            ),
            "{bar}"
        );
        assert!(
            bar.contains(".css\" nonce=\"n0nce\"><script src=\"/_bails/debug-"),
            "{bar}"
        );
        assert!(bar.ends_with(".js\" nonce=\"n0nce\"></script>"), "{bar}");

        // Below the application's base path (#199).
        let shop = BasePath::new("/shop").unwrap();
        let bar = DebugAids { log: true, bar: true }.markup(sizes, &[], None, None, Some(&shop));
        assert!(bar.contains("href=\"/shop/_bails/debug-"), "{bar}");
        assert!(bar.contains("<script src=\"/shop/_bails/debug-"), "{bar}");
    }
}

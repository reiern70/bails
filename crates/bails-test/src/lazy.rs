//! The tester's side of lazy panels (#1816): it loads the content of a [`LazyPanel`](bails::LazyPanel) as the JavaScript
//! client does, and applies the answer to the current page.

use std::future::Future;
use std::time::Duration;

use bails::NamedRef;
use bails::ajax::{SHORTEST_TIMER_INTERVAL, STATE_FIELD};
use bails::lazy::{CONTENT_LOADED_EVENT, LAZY_ATTRIBUTE, LAZY_WAIT_ATTRIBUTE};
use http::Method;
use percent_encoding::utf8_percent_encode;
use scraper::{ElementRef, Html};

use crate::{Element, Found, PATH_ATTRIBUTE, Posted, QUERY_VALUE, Tester};

/// How many contents [`Tester::load_all_lazy`] loads before it gives up.
const MOST_LOADS: usize = 1000;

impl Tester {
    /// Loads the content of the lazy panel at `path` (#1816), as the client does once the page shows: the content takes
    /// the placeholder's place in the current page, so every assertion and step works on it, and a panel's
    /// [`on_content_loaded`](bails::LazyPanel::on_content_loaded) runs, whose answer is applied too.
    ///
    /// An answer that is an error becomes the current page, as [`fire`](Self::fire) says, where a browser would keep the
    /// page and show the panel's failure.
    ///
    /// ```
    /// # use bails::{App, Component, Label, LazyPanel, Link, Mode, Page, PageContext, Result, template};
    /// # use bails_test::Tester;
    /// # #[template("tests/templates/counter.html")]
    /// # struct ReportView;
    /// # struct ReportPage;
    /// # impl Page for ReportPage {
    /// #     type Params = ();
    /// #     type State = ();
    /// #     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
    /// #         Ok(())
    /// #     }
    /// #     fn build(_state: &()) -> Box<dyn Component<()>> {
    /// #         Box::new(ReportView {
    /// #             count: LazyPanel::new(Label::new(|_: &()| "The report")),
    /// #             increment: Link::new(|_: &mut (), _| {}),
    /// #         })
    /// #     }
    /// # }
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() {
    /// # let app = App::builder().mount::<ReportPage>("/").mode(Mode::Development).build();
    /// # let mut tester = Tester::new(app);
    /// tester.start::<ReportPage>(()).await;
    /// tester.assert_not_loaded("count");
    /// tester.load_lazy("count").await.assert_text("count", "The report");
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// When the page shows no placeholder of a lazy panel at `path`, as once its content is loaded; when the content is
    /// not [ready](bails::LazyPanel::ready_when), which [`load_lazy_if_ready`](Self::load_lazy_if_ready) tells and
    /// [`load_lazy_within`](Self::load_lazy_within) waits for; and without JavaScript, where the placeholder stays.
    #[track_caller]
    pub fn load_lazy(&mut self, path: &(impl NamedRef + ?Sized)) -> impl Future<Output = &mut Self> {
        let path = self.lazy_at(path);
        async move {
            if !self.load_content(&path).await {
                self.fail(format_args!("the content of the lazy panel at `{path}` is not ready"));
            }
            self
        }
    }

    /// Loads the content of the lazy panel at `path` when it is [ready](bails::LazyPanel::ready_when), as
    /// [`load_lazy`](Self::load_lazy) does, and gives whether it was. When it is not, the placeholder stays, and the test
    /// can ask again.
    ///
    /// # Panics
    ///
    /// As [`load_lazy`](Self::load_lazy), but not for a content that is not ready.
    #[track_caller]
    pub fn load_lazy_if_ready(&mut self, path: &(impl NamedRef + ?Sized)) -> impl Future<Output = bool> {
        let path = self.lazy_at(path);
        async move { self.load_content(&path).await }
    }

    /// Loads the content of the lazy panel at `path`, as [`load_lazy`](Self::load_lazy) does, once it is
    /// [ready](bails::LazyPanel::ready_when): it asks again at the panel's [interval](bails::LazyPanel::ask_every), as the
    /// client does, for `bound` at most. The time is Tokio's, which a test may pause.
    ///
    /// # Panics
    ///
    /// As [`load_lazy`](Self::load_lazy), and when the content is not ready within `bound`.
    #[track_caller]
    pub fn load_lazy_within(
        &mut self,
        path: &(impl NamedRef + ?Sized),
        bound: Duration,
    ) -> impl Future<Output = &mut Self> {
        let path = self.lazy_at(path);
        async move {
            let started = tokio::time::Instant::now();
            while !self.load_content(&path).await {
                let left = bound.saturating_sub(started.elapsed());
                if left.is_zero() {
                    self.fail(format_args!(
                        "the content of the lazy panel at `{path}` was not ready in {bound:?}"
                    ));
                }
                // One that became ready as its placeholder rendered has no interval.
                let interval = self
                    .placeholder(&path)
                    .and_then(|element| element.attribute(LAZY_WAIT_ATTRIBUTE)?.parse().ok())
                    .map_or(SHORTEST_TIMER_INTERVAL, Duration::from_millis);
                tokio::time::sleep(interval.min(left)).await;
            }
            self
        }
    }

    /// Loads the contents of all the lazy panels of the current page, in its order, those inside a loaded panel too, each
    /// as [`load_lazy`](Self::load_lazy) does. A panel whose content is not [ready](bails::LazyPanel::ready_when) keeps its
    /// placeholder, as [`assert_not_loaded`](Self::assert_not_loaded) tells; it is asked again once another one loaded,
    /// whose `on_content_loaded` may have made it ready.
    ///
    /// # Panics
    ///
    /// Without JavaScript, where the placeholders stay, and when the panels load without end, as one whose
    /// `on_content_loaded` renders the panel itself again.
    #[track_caller]
    pub fn load_all_lazy(&mut self) -> impl Future<Output = &mut Self> {
        self.mode_with_paths();
        self.client_loads();
        async move {
            let mut waiting: Vec<String> = Vec::new();
            let mut loads = 0;
            while let Some(path) = self.placeholders().into_iter().find(|path| !waiting.contains(path)) {
                if !self.load_content(&path).await {
                    waiting.push(path);
                    continue;
                }
                waiting.clear();
                loads += 1;
                if loads == MOST_LOADS {
                    self.fail(format_args!(
                        "the lazy panels of the page load without end: {MOST_LOADS} contents came, the last at `{path}`"
                    ));
                }
            }
            self
        }
    }

    /// Asserts that the current page shows the placeholder of the lazy panel at `path`, whose content is not loaded yet
    /// (#1816).
    #[track_caller]
    pub fn assert_not_loaded(&self, path: &(impl NamedRef + ?Sized)) -> &Self {
        let path = &self.named(path);
        self.shown(path);
        if self.placeholder(path).is_none() {
            self.fail(format_args!(
                "expected the content of `{path}` not to be loaded, but the page shows it: it has no placeholder of a \
                 lazy panel"
            ));
        }
        self
    }

    /// The path of the lazy panel `component` names, whose content the client would load.
    #[track_caller]
    fn lazy_at(&self, component: &(impl NamedRef + ?Sized)) -> String {
        let path = self.named(component);
        self.client_loads();
        self.shown(&path);
        if self.placeholder(&path).is_none() {
            self.fail(format_args!(
                "cannot load `{path}`: it is no lazy panel, or its content is loaded"
            ));
        }
        path
    }

    #[track_caller]
    fn client_loads(&self) {
        if !self.javascript {
            self.fail(format_args!(
                "cannot load a lazy panel without JavaScript: only the client loads its content"
            ));
        }
    }

    /// The placeholder of the lazy panel at `path`.
    fn placeholder(&self, path: &str) -> Option<Element> {
        match self.find_preferring(path, |element| element.attribute(LAZY_ATTRIBUTE).is_some()) {
            Found::Element(element) => element.attribute(LAZY_ATTRIBUTE).is_some().then_some(element),
            Found::Placeholder | Found::Missing => None,
        }
    }

    /// The paths of the lazy panels of the current page whose content is not loaded, in the page's order.
    fn placeholders(&self) -> Vec<String> {
        Html::parse_document(self.html())
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .filter(|element| element.value().attr(LAZY_ATTRIBUTE).is_some())
            .filter_map(|element| element.value().attr(PATH_ATTRIBUTE).map(str::to_owned))
            .collect()
    }

    /// Loads the content of the placeholder at `path` once, and sends the event that tells that it came; `false` when it
    /// is not ready, and the placeholder stays.
    async fn load_content(&mut self, path: &str) -> bool {
        self.ajax = None;
        self.downloaded = None;
        self.redirects.clear();
        let Some(placeholder) = self.placeholder(path) else {
            self.fail(format_args!("the page no longer shows the lazy panel at `{path}`"));
        };
        let state = self.meta(STATE_FIELD).unwrap_or_default();
        let url = at_version(placeholder.attribute(LAZY_ATTRIBUTE).unwrap_or_default(), &state);
        self.inspector.take();
        let answer = self.send(&Method::GET, &url, None, true).await;
        let Some(ajax) = self.ajax_answer_of(&url, answer).await else {
            return true;
        };
        let keeps = ajax.redirect.is_none() && !ajax.reload;
        self.answered(&url, ajax).await;
        if !keeps {
            return true;
        }
        if self.placeholder(path).is_some() {
            return false;
        }
        if let Ok(url) = self.try_event_url(path, CONTENT_LOADED_EVENT)
            && let Ok(tokens) = self.tokens()
        {
            self.post_event(url, Posted::form(&tokens)).await;
        }
        true
    }
}

/// `url` with the version of the page's state token `state` in its `s`, as the client asks for a content.
fn at_version(url: &str, state: &str) -> String {
    let version = state.split_once('~').map_or(state, |(version, _)| version);
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let version = format!("s={}", utf8_percent_encode(version, QUERY_VALUE));
    let pairs: Vec<&str> = std::iter::once(version.as_str())
        .chain(
            query
                .split('&')
                .filter(|pair| !pair.is_empty() && !pair.starts_with("s=")),
        )
        .collect();
    format!("{path}?{}", pairs.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_content_is_asked_at_the_version_of_the_page() {
        assert_eq!(at_version("/a?s=1.1&r=b.c", "1.2~render"), "/a?s=1.2&r=b.c");
        assert_eq!(at_version("/a?q=1&r=b.c&s=", "1.2"), "/a?s=1.2&q=1&r=b.c");
    }
}

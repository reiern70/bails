use std::fmt;
use std::future::ready;

use bails::ajax::{DOWNLOAD_FAILED_EVENT, DOWNLOADED_EVENT, EVENT_ATTRIBUTE_PREFIX};
use bails::{BoxFuture, Component, Download, DownloadFailure, Event, EventContext, Head, Link, Markup, Model};
use bails::{RenderContext, Result};

use crate::{ButtonExt, ButtonOptions, DrawnAsButton};

/// A `<button>` or an `<a>` drawn as a [`Button`](crate::Button) that downloads a file without leaving the page, and is
/// busy by itself, ignoring clicks, from the click until the browser says how the download ended. The browser alone
/// keeps it busy, so a button rendered again is done.
///
/// ```
/// use antilia_widgets::{ButtonOptions, DownloadButton, font_awesome};
/// use bails::{Download, Handle};
///
/// struct Orders { exported: bool }
///
/// // Given to the table and the feedback panel.
/// let (table, feedback) = (Handle::new(), Handle::new());
/// let export = DownloadButton::new(
///     |_: &Orders| ButtonOptions::new("Export").icon(font_awesome::DOWNLOAD),
///     move |_: &mut Orders, _| Download::resource(&table, "csv"),
/// )
/// .on_success(|orders, _| orders.exported = true)
/// .on_failure(|_, cx, failure| cx.error(format!("The export failed: {}", failure.text())))
/// .on_completed(move |_, cx| cx.add(&feedback));
/// # let _ = export;
/// ```
///
/// A form's button that downloads once the form is valid is a [`bails::Button`] drawn as a button
/// [busy while calling](ButtonOptions::busy_while_calling).
pub struct DownloadButton<S, M, F> {
    button: DrawnAsButton<Link<Handler<S>>, BusyWhileCalling<M>>,
    download: F,
    success: Option<Box<Hook<S>>>,
    failure: Option<Box<FailureHook<S>>>,
    completed: Option<Box<Hook<S>>>,
}

type Handler<S> = fn(&mut S, &mut EventContext<'_>);
type Hook<S> = dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync;
type FailureHook<S> = dyn Fn(&mut S, &mut EventContext<'_>, &DownloadFailure) + Send + Sync;

/// The options of `M`, busy while calling.
struct BusyWhileCalling<M>(M);

impl<S, M: Model<S, Value = ButtonOptions>> Model<S> for BusyWhileCalling<M> {
    type Value = ButtonOptions;

    fn get(&self, state: &S) -> ButtonOptions {
        self.0.get(state).busy_while_calling()
    }
}

impl<S, M, F> DownloadButton<S, M, F>
where
    S: Send + Sync,
    M: Model<S, Value = ButtonOptions>,
    F: Fn(&mut S, &mut EventContext<'_>) -> Download + Send + Sync,
{
    /// A button as `options` says, whose click downloads what `download` gives.
    pub fn new(options: M, download: F) -> Self {
        let click: Handler<S> = |_, _| {};
        Self {
            button: Link::new(click).drawn_as_button(BusyWhileCalling(options)),
            download,
            success: None,
            failure: None,
            completed: None,
        }
    }

    /// Runs `hook` once the file came.
    pub fn on_success(mut self, hook: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.success = Some(Box::new(hook));
        self
    }

    /// Runs `hook` when the download failed, also when the browser blocked the new window. Without it nor
    /// [`on_completed`](Self::on_completed), the client shows its own message.
    pub fn on_failure(
        mut self,
        hook: impl Fn(&mut S, &mut EventContext<'_>, &DownloadFailure) + Send + Sync + 'static,
    ) -> Self {
        self.failure = Some(Box::new(hook));
        self
    }

    /// Runs `hook` when the download ended, after [`on_success`](Self::on_success) or
    /// [`on_failure`](Self::on_failure).
    pub fn on_completed(mut self, hook: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.completed = Some(Box::new(hook));
        self
    }

    fn handle(&self, event: &Event, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        cx.keep_page();
        match event.name() {
            DOWNLOADED_EVENT => {
                if let Some(hook) = &self.success {
                    hook(state, cx);
                }
            }
            DOWNLOAD_FAILED_EVENT => {
                let failure = DownloadFailure::of(event.form())?;
                if let Some(hook) = &self.failure {
                    hook(state, cx, &failure);
                }
            }
            _ => {
                let download = (self.download)(state, cx);
                return cx.download(download);
            }
        }
        if let Some(hook) = &self.completed {
            hook(state, cx);
        }
        Ok(())
    }
}

impl<S, M, F> Component<S> for DownloadButton<S, M, F>
where
    S: Send + Sync,
    M: Model<S, Value = ButtonOptions>,
    F: Fn(&mut S, &mut EventContext<'_>) -> Download + Send + Sync,
{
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

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if cx.is_enabled() {
            let completed = self.completed.is_some();
            for (event, heard) in [
                (DOWNLOADED_EVENT, completed || self.success.is_some()),
                (DOWNLOAD_FAILED_EVENT, completed || self.failure.is_some()),
            ] {
                if heard {
                    let url = cx.event_url(event);
                    cx.set_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}{event}"), &url);
                }
            }
        }
        self.button.render(markup, state, cx)
    }

    fn has_markup_id(&self) -> bool {
        true
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        state: &'a mut S,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        match event.name() {
            "click" | DOWNLOADED_EVENT | DOWNLOAD_FAILED_EVENT => Box::pin(ready(self.handle(event, state, cx))),
            _ => self.button.on_event(event, state, cx),
        }
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.button.head(state, head)
    }
}

impl<S, M, F> fmt::Debug for DownloadButton<S, M, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DownloadButton").finish_non_exhaustive()
    }
}

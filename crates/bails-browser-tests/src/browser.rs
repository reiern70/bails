//! A headless Chrome or Chromium, driven over the DevTools protocol with `chromiumoxide`, and its tabs.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use chromiumoxide::BrowserConfig;
use chromiumoxide::cdp::browser_protocol::browser::{SetDownloadBehaviorBehavior, SetDownloadBehaviorParams};
use chromiumoxide::cdp::browser_protocol::emulation::{
    SetDeviceMetricsOverrideParams, SetScriptExecutionDisabledParams,
};
use chromiumoxide::cdp::browser_protocol::input::{
    DispatchKeyEventParams, DispatchKeyEventType, DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::cdp::browser_protocol::network::EventLoadingFailed;
use chromiumoxide::cdp::browser_protocol::page::{
    DialogType, EventJavascriptDialogOpening, GetNavigationHistoryParams, HandleJavaScriptDialogParams, NavigateParams,
    NavigateToHistoryEntryParams,
};
use chromiumoxide::cdp::js_protocol::runtime::{AddBindingParams, EvaluateParams, EventBindingCalled};
use chromiumoxide::keys::USKEYBOARD_LAYOUT;
use chromiumoxide::layout::Point;
use chromiumoxide::listeners::EventStream;
use chromiumoxide::page::Page;
use chromiumoxide::types::ClickOptions;
use futures_util::{FutureExt, StreamExt};
use serde::de::DeserializeOwned;
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio::task::JoinHandle;

use crate::eventually;

/// What a test says when it finds no browser.
const NO_BROWSER: &str = "the browser tests need Chrome or Chromium: install one, or set CHROME to its path";

/// How many browsers run at once, across the tests of a binary.
static SLOTS: Semaphore = Semaphore::const_new(4);

/// Numbers the browsers' profiles.
static PROFILES: AtomicUsize = AtomicUsize::new(0);

/// How long a browser may take to start, before it is tried again.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);

/// How many times a browser is started before the test gives up (#861).
const LAUNCH_ATTEMPTS: u32 = 2;

/// How long [`Tab::wait_for`] waits for one look at its condition: a page that navigates meanwhile may never answer it.
const LOOK: Duration = Duration::from_secs(2);

/// What Chrome says of a request it dropped because an address of the machine came or went, as when a container starts
/// (#1492).
const NETWORK_CHANGED: &str = "net::ERR_NETWORK_CHANGED";

/// The function through which a page tells the test what its Content Security Policy refused (#183).
const VIOLATION_BINDING: &str = "cspViolation";

/// What every document of a tab runs first: it tells the test each violation of its Content Security Policy.
const VIOLATION_LISTENER: &str = "document.addEventListener('securitypolicyviolation', (event) => {
    if (typeof cspViolation === 'function') {
        cspViolation(`${event.disposition} ${event.effectiveDirective}: ${event.blockedURI || 'inline'} at \
${event.sourceFile}:${event.lineNumber}:${event.columnNumber}${event.sample ? ` (${event.sample})` : ''} \
on ${event.documentURI}`);
    }
}, true);";

/// What every document of a tab defines first: `byPath(path)`, the element of the component at `path`, as
/// [`by_path`] names it, or `null`.
const BY_PATH: &str =
    "globalThis.byPath = (path) => document.querySelector(`[bails\\\\:path=${JSON.stringify(path)}]`);";

/// A headless browser, with a profile of its own, which it removes when it is dropped.
///
/// Its tabs run under the Content Security Policy their pages send, as Bails' are by default (#183): every violation
/// of it fails the test, when the browser is [closed](Self::close) or dropped, unless the test
/// [takes](Self::take_violations) it.
pub struct Browser {
    browser: chromiumoxide::Browser,
    handler: JoinHandle<()>,
    profile: PathBuf,
    _slot: SemaphorePermit<'static>,
    /// What the tabs' pages report of the violations of their policies.
    violations: Mutex<Vec<EventStream<EventBindingCalled>>>,
}

impl Browser {
    /// Starts a browser, once fewer than four others run.
    ///
    /// # Panics
    ///
    /// When there is no browser to start, or it does not start.
    pub async fn launch() -> Self {
        Self::launch_with(&[]).await
    }

    /// Starts a browser with the switches `args` besides, such as `--short-reporting-delay`, once fewer than four
    /// others run. It takes the certificates of the tests' servers over HTTPS, as every browser of the tests does.
    ///
    /// # Panics
    ///
    /// As [`launch`](Self::launch).
    pub async fn launch_with(args: &[&str]) -> Self {
        Self::start(args, true).await
    }

    /// As [`launch`](Self::launch), but the windows its pages open get the size they ask for (#1143): a size on
    /// Chrome's command line, or the driver's for each tab, would replace it.
    ///
    /// # Panics
    ///
    /// As [`launch`](Self::launch).
    pub async fn launch_unsized() -> Self {
        Self::start(&[], false).await
    }

    /// Starts the browser with `args`, its windows of the tests' size when `sized`.
    async fn start(args: &[&str], sized: bool) -> Self {
        let slot = SLOTS.acquire().await.expect("the slots are never closed");
        let mut attempt = 1;
        let (browser, mut events, profile) = loop {
            let profile = std::env::temp_dir().join(format!(
                "bails-browser-{}-{}",
                std::process::id(),
                PROFILES.fetch_add(1, Ordering::Relaxed)
            ));
            let config = BrowserConfig::builder();
            let config = if sized {
                config.window_size(1024, 768)
            } else {
                config.viewport(None)
            };
            let config = config
                .new_headless_mode()
                // The tests open only their own pages, and the sandbox needs what CI's machines may not give.
                .no_sandbox()
                .user_data_dir(&profile)
                // Four browsers starting at once on a busy CI machine may take longer than the default 20 s (#861).
                .launch_timeout(LAUNCH_TIMEOUT)
                // A key or click sent before a page's first frame is painted is otherwise dropped, as on a busy machine.
                .arg("allow-pre-commit-input")
                // The tabs take the servers' certificates, but uploads no tab makes, as the Reporting API's, need this (#438).
                .arg("ignore-certificate-errors")
                // The launcher writes the dashes of each switch itself.
                .args(args.iter().map(|arg| arg.trim_start_matches('-')))
                .build()
                .unwrap_or_else(|error| panic!("{NO_BROWSER} ({error})"));
            match chromiumoxide::Browser::launch(config).await {
                Ok((browser, events)) => break (browser, events, profile),
                Err(error) if attempt < LAUNCH_ATTEMPTS => {
                    eprintln!("the browser does not start ({error}), trying again (#861)");
                    let _ = std::fs::remove_dir_all(&profile);
                    attempt += 1;
                }
                Err(error) => panic!("the browser does not start ({error}); {NO_BROWSER}"),
            }
        };
        let handler = tokio::spawn(async move {
            while let Some(event) = events.next().await {
                if event.is_err() {
                    break;
                }
            }
        });
        Self {
            browser,
            handler,
            profile,
            _slot: slot,
            violations: Mutex::new(Vec::new()),
        }
    }

    /// Opens `url` in a new tab, once it has loaded.
    ///
    /// The new tab comes to the front. The browser draws no frames for the tabs behind it, so a CSS transition one of
    /// them started just before waits at its first value until that tab comes back with
    /// `tab.page().bring_to_front()` (#138).
    ///
    /// # Panics
    ///
    /// When the tab cannot be opened.
    pub async fn open(&self, url: &str) -> Tab {
        let page = self
            .browser
            .new_page("about:blank")
            .await
            .unwrap_or_else(|error| panic!("cannot open a tab: {error}"));
        self.watch(&page).await;
        // The page takes the place of the blank one, which the history then does not keep.
        let tab = Tab { page };
        let url = serde_json::to_string(url).expect("a string is JSON");
        tab.run(&format!("location.replace({url})")).await;
        tab.wait_for("location.href !== 'about:blank' && document.readyState === 'complete'")
            .await;
        tab
    }

    /// Opens `url` in a new tab whose pages run no script of their own, as a browser whose JavaScript is turned off:
    /// they match `@media (scripting: none)`. The test's own scripts and the keys still work in them, but the tab has
    /// no `byPath`, [`by_path`] names the elements, and [`Tab::click`] waits for ever: the test focuses an element and
    /// presses a key instead.
    ///
    /// # Panics
    ///
    /// When the tab cannot be opened, or the browser does not turn its scripts off.
    pub async fn open_without_scripts(&self, url: &str) -> Tab {
        let page = self
            .browser
            .new_page("about:blank")
            .await
            .unwrap_or_else(|error| panic!("cannot open a tab: {error}"));
        page.execute(SetScriptExecutionDisabledParams::new(true))
            .await
            .unwrap_or_else(|error| panic!("cannot turn the tab's scripts off: {error}"));
        self.watch(&page).await;
        // Navigated by the protocol, which waits for no script of the page.
        page.execute(NavigateParams::new(url))
            .await
            .unwrap_or_else(|error| panic!("cannot open {url}: {error}"));
        let tab = Tab { page };
        tab.wait_for("location.href !== 'about:blank' && document.readyState === 'complete'")
            .await;
        tab
    }

    /// The tab that `script`, run in `tab`, opens, as `window.open(location.href)` does: a window opened without
    /// `noopener` gets a copy of its opener's `sessionStorage`, as a duplicated tab does (#180).
    ///
    /// # Panics
    ///
    /// When the script throws, or no tab opens within [`PATIENCE`](crate::PATIENCE).
    pub async fn opened_by(&self, tab: &Tab, script: &str) -> Tab {
        let known: Vec<_> = self
            .browser
            .pages()
            .await
            .unwrap_or_else(|error| panic!("cannot list the tabs: {error}"))
            .iter()
            .map(|page| page.target_id().clone())
            .collect();
        tab.run(script).await;
        let page = eventually(
            "a new tab",
            || {
                let known = known.clone();
                async move {
                    let pages = self.browser.pages().await.ok()?;
                    pages.into_iter().find(|page| !known.contains(page.target_id()))
                }
            },
            String::new,
        )
        .await;
        self.watch(&page).await;
        Tab { page }
    }

    /// Lets the browser save the files it downloads (#179), into a folder of its profile, which it gives: a headless
    /// browser saves none otherwise.
    ///
    /// # Panics
    ///
    /// When the folder cannot be made, or the browser refuses.
    pub async fn allow_downloads(&self) -> PathBuf {
        let folder = self.profile.join("downloads");
        std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("cannot make {}: {error}", folder.display()));
        let params = SetDownloadBehaviorParams::builder()
            .behavior(SetDownloadBehaviorBehavior::Allow)
            .download_path(folder.to_string_lossy())
            .build()
            .expect("the parameters are complete");
        self.browser
            .execute(params)
            .await
            .unwrap_or_else(|error| panic!("the browser does not save downloads: {error}"));
        folder
    }

    /// Hears from every document `page` shows what its Content Security Policy refused (#183), and writes to the test's
    /// output each request the browser dropped because the machine's network changed (#1492).
    async fn watch(&self, page: &Page) {
        let mut failures = page
            .event_listener::<EventLoadingFailed>()
            .await
            .unwrap_or_else(|error| panic!("cannot listen to the tab's requests: {error}"));
        tokio::spawn(async move {
            while let Some(failure) = failures.next().await {
                if failure.error_text == NETWORK_CHANGED {
                    eprintln!(
                        "the machine's network changed, as when a container starts, and the browser dropped a request \
                         ({:?}): the page may lack what it asked for (#1492)",
                        failure.r#type
                    );
                }
            }
        });
        let calls = page
            .event_listener::<EventBindingCalled>()
            .await
            .unwrap_or_else(|error| panic!("cannot listen to the tab: {error}"));
        page.execute(AddBindingParams::new(VIOLATION_BINDING))
            .await
            .unwrap_or_else(|error| panic!("cannot add the tab's binding: {error}"));
        page.evaluate_on_new_document(VIOLATION_LISTENER)
            .await
            .unwrap_or_else(|error| panic!("cannot listen to the tab's violations: {error}"));
        page.evaluate_on_new_document(BY_PATH)
            .await
            .unwrap_or_else(|error| panic!("cannot give the tab its byPath: {error}"));
        self.violations.lock().unwrap().push(calls);
    }

    /// The violations of their Content Security Policies the tabs' pages reported so far, which then fail the test no
    /// more: for a test that makes one on purpose.
    ///
    /// A page reports a violation as it happens, so the step that made it, and any that awaited the page after it,
    /// brought it.
    pub fn take_violations(&self) -> Vec<String> {
        let mut found = Vec::new();
        for calls in self
            .violations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter_mut()
        {
            while let Some(Some(call)) = calls.next().now_or_never() {
                if call.name == VIOLATION_BINDING {
                    found.push(call.payload.clone());
                }
            }
        }
        found
    }

    /// Closes the browser and waits for it to end.
    ///
    /// # Panics
    ///
    /// When a page reported a violation of its Content Security Policy that the test did not
    /// [take](Self::take_violations).
    pub async fn close(mut self) {
        let violations = self.take_violations();
        // Closing a browser whose connection is gone fails: then it is killed when it is dropped.
        if self.browser.close().await.is_ok() {
            let _ = self.browser.wait().await;
        }
        assert!(
            violations.is_empty(),
            "the Content Security Policy refused what a page asked for (#183):\n{}",
            violations.join("\n")
        );
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // A browser the test did not close: its violations fail it too, unless it failed already.
        if !std::thread::panicking() {
            let violations = self.take_violations();
            if !violations.is_empty() {
                self.kill();
                panic!(
                    "the Content Security Policy refused what a page asked for (#183):\n{}",
                    violations.join("\n")
                );
            }
        }
        self.kill();
    }
}

impl Browser {
    /// Kills the browser, unless it ended, and removes its profile.
    fn kill(&mut self) {
        self.handler.abort();
        if let Some(child) = self.browser.get_mut_child() {
            // A browser that was not closed, as when its test failed, is killed, and its profile removed once it ended.
            let _ = child.inner.start_kill();
            for _ in 0..200 {
                if !matches!(child.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

/// A tab of a [`Browser`]: what a user does in it, with real mouse and keyboard events, and what its page holds.
pub struct Tab {
    page: Page,
}

impl Tab {
    /// Gives the tab a window `width` by `height` CSS pixels, as a phone's.
    ///
    /// # Panics
    ///
    /// When the browser refuses.
    pub async fn resize(&self, width: i64, height: i64) {
        self.page
            .execute(SetDeviceMetricsOverrideParams::new(width, height, 1.0, false))
            .await
            .unwrap_or_else(|error| panic!("cannot resize the tab: {error}"));
    }

    /// The tab's page, for what this type does not offer.
    pub fn page(&self) -> &Page {
        &self.page
    }

    /// The value of the JavaScript expression `script`, awaited when it is a promise.
    ///
    /// # Panics
    ///
    /// When the expression throws, or its value is not a `T`.
    pub async fn eval<T: DeserializeOwned>(&self, script: &str) -> T {
        match self.try_eval(script).await {
            Ok(value) => serde_json::from_value(value)
                .unwrap_or_else(|error| panic!("the value of `{script}` does not read: {error}")),
            Err(error) => panic!("`{script}` fails: {error}"),
        }
    }

    /// Runs the JavaScript `script`, dropping its value.
    ///
    /// # Panics
    ///
    /// When it throws.
    pub async fn run(&self, script: &str) {
        if let Err(error) = self.evaluate(script, false).await {
            panic!("`{script}` fails: {error}");
        }
    }

    async fn try_eval(&self, script: &str) -> Result<serde_json::Value, String> {
        self.evaluate(script, true).await
    }

    async fn evaluate(&self, script: &str, by_value: bool) -> Result<serde_json::Value, String> {
        let params = EvaluateParams::builder()
            .expression(script)
            .await_promise(true)
            .return_by_value(by_value)
            .build()
            .map_err(|error| error.to_string())?;
        let result = self.page.evaluate(params).await.map_err(|error| error.to_string())?;
        Ok(result.value().cloned().unwrap_or(serde_json::Value::Null))
    }

    /// Waits until the JavaScript expression `condition` is true, as the page changes or loads anew.
    ///
    /// # Panics
    ///
    /// When it is not within [`PATIENCE`](crate::PATIENCE); the message tells what the expression was at the last look.
    pub async fn wait_for(&self, condition: &str) {
        // Each look asks for a frame: what the compositor scrolled reaches an idle page's scripts only with its next
        // frame, which nothing else may ask for (#1027).
        let script = format!("requestAnimationFrame(() => {{}}); Boolean({condition})");
        let last = Mutex::new(String::from("it was never read"));
        eventually(
            &format!("`{condition}`"),
            || async {
                // A look the page's navigation cut short may never be answered: it counts as one that failed.
                match tokio::time::timeout(LOOK, self.try_eval(&script)).await {
                    Ok(Ok(serde_json::Value::Bool(true))) => Some(()),
                    Ok(Ok(value)) => {
                        *last.lock().unwrap() = format!("it was {value}");
                        None
                    }
                    Ok(Err(error)) => {
                        *last.lock().unwrap() = format!("it failed: {error}");
                        None
                    }
                    Err(_) => {
                        *last.lock().unwrap() = format!("it was not answered within {LOOK:?}");
                        None
                    }
                }
            },
            || last.lock().unwrap().clone(),
        )
        .await;
    }

    /// Loads the page again, and waits until the new one is loaded: the old one, still shown until then, may meet any
    /// other condition (#1027).
    ///
    /// # Panics
    ///
    /// When the new page is not loaded within [`PATIENCE`](crate::PATIENCE).
    pub async fn reload(&self) {
        self.leave("location.reload()").await;
    }

    /// Loads the page again as [`reload`](Self::reload) does, once the browser asked whether to leave it, and the user
    /// said yes: it asks only on a page the user touched.
    ///
    /// # Panics
    ///
    /// When the browser does not ask, or the new page is not loaded, within [`PATIENCE`](crate::PATIENCE).
    pub async fn reload_when_asked(&self) {
        let mut dialogs = self
            .page
            .event_listener::<EventJavascriptDialogOpening>()
            .await
            .unwrap_or_else(|error| panic!("cannot listen to the tab: {error}"));
        self.run("window.leaving = true; setTimeout(() => location.reload())")
            .await;
        let dialog = tokio::time::timeout(crate::PATIENCE, dialogs.next())
            .await
            .expect("the browser asks before the page is left")
            .expect("the tab is open");
        assert_eq!(dialog.r#type, DialogType::Beforeunload);
        self.page
            .execute(HandleJavaScriptDialogParams::new(true))
            .await
            .unwrap_or_else(|error| panic!("cannot answer the dialog: {error}"));
        self.loaded().await;
    }

    /// Goes to `url`, which may be the page's own, and waits until the new page is loaded, as [`reload`](Self::reload).
    ///
    /// # Panics
    ///
    /// When the new page is not loaded within [`PATIENCE`](crate::PATIENCE).
    pub async fn go(&self, url: &str) {
        self.leave(&format!("location.href = {}", quoted(url))).await;
    }

    /// Goes back one entry in the tab's history, as `history.back()`, without waiting for the page shown then: the
    /// browser is asked, not the page, which the navigation may end before it answers (#1431).
    ///
    /// # Panics
    ///
    /// When there is no entry before the one shown, or the browser does not go there.
    pub async fn back(&self) {
        self.traverse(-1).await;
    }

    /// Goes forward one entry in the tab's history, as [`back`](Self::back) goes back.
    ///
    /// # Panics
    ///
    /// When there is no entry after the one shown, or the browser does not go there.
    pub async fn forward(&self) {
        self.traverse(1).await;
    }

    async fn traverse(&self, offset: i64) {
        let history = self
            .page
            .execute(GetNavigationHistoryParams::default())
            .await
            .unwrap_or_else(|error| panic!("cannot read the tab's history: {error}"))
            .result;
        let entry = usize::try_from(history.current_index + offset)
            .ok()
            .and_then(|index| history.entries.get(index))
            .unwrap_or_else(|| panic!("the tab's history has no entry {offset} from {}", history.current_index));
        self.page
            .execute(NavigateToHistoryEntryParams::new(entry.id))
            .await
            .unwrap_or_else(|error| panic!("cannot go to {}: {error}", entry.url));
    }

    async fn leave(&self, script: &str) {
        self.run(&format!("window.leaving = true; {script}")).await;
        self.loaded().await;
    }

    async fn loaded(&self) {
        self.wait_for(
            "window.leaving === undefined && location.href !== 'about:blank' && document.readyState === 'complete'",
        )
        .await;
    }

    /// Clicks the middle of the element `selector` names, scrolled into view, as the mouse does: whatever is on top
    /// there takes the click, but a veil, which a user waits out.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn click(&self, selector: &str) {
        self.click_at(self.unveiled(selector).await, 1).await;
    }

    /// Clicks where [`click`](Self::click) does, whatever covers the element, a veil too.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn click_through(&self, selector: &str) {
        self.click_at(self.middle(selector).await, 1).await;
    }

    /// Double-clicks the middle of the element `selector` names: two clicks, then the `dblclick`.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn double_click(&self, selector: &str) {
        let point = self.unveiled(selector).await;
        self.click_at(point, 1).await;
        self.click_at(point, 2).await;
    }

    /// Moves the mouse to the middle of the element `selector` names, scrolled into view, where it rests: whatever is
    /// on top there gets the pointer.
    ///
    /// # Panics
    ///
    /// When there is no such element, or it has no box to point at.
    pub async fn hover(&self, selector: &str) {
        let point = self.middle(selector).await;
        self.page
            .move_mouse(point)
            .await
            .unwrap_or_else(|error| panic!("cannot move the mouse to {point:?}: {error}"));
    }

    /// Drags the middle of the element `selector` names, scrolled into view, by `x` and `y` pixels with the mouse's
    /// left button, in a few moves, as a user does: whatever is on top there takes the press.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn drag(&self, selector: &str, x: f64, y: f64) {
        let at = self.drag_and_hold(selector, x, y).await;
        self.drop_at(at).await;
    }

    /// Drags as [`drag`](Self::drag) does, and holds the button: gives the point where [`drop_at`](Self::drop_at)
    /// releases it.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn drag_and_hold(&self, selector: &str, x: f64, y: f64) -> Point {
        const MOVES: u32 = 5;
        let from = self.middle(selector).await;
        let at = |step: u32| Point {
            x: from.x + x * f64::from(step) / f64::from(MOVES),
            y: from.y + y * f64::from(step) / f64::from(MOVES),
        };
        self.left_button(DispatchMouseEventType::MouseMoved, from, 0).await;
        self.left_button(DispatchMouseEventType::MousePressed, from, 1).await;
        for step in 1..=MOVES {
            self.left_button(DispatchMouseEventType::MouseMoved, at(step), 1).await;
        }
        at(MOVES)
    }

    /// Moves the mouse to `point` with its left button held, after [`drag_and_hold`](Self::drag_and_hold): the browser
    /// loses the moves made while its own drag and drop starts.
    ///
    /// # Panics
    ///
    /// When the browser refuses the event.
    pub async fn hold_at(&self, point: Point) {
        self.left_button(DispatchMouseEventType::MouseMoved, point, 1).await;
    }

    /// Releases the mouse's left button at `point`, where a drag holds it.
    ///
    /// # Panics
    ///
    /// When the browser refuses the event.
    pub async fn drop_at(&self, point: Point) {
        self.left_button(DispatchMouseEventType::MouseReleased, point, 0).await;
    }

    async fn left_button(&self, kind: DispatchMouseEventType, point: Point, buttons: i64) {
        let event = DispatchMouseEventParams::builder()
            .r#type(kind)
            .x(point.x)
            .y(point.y)
            .button(MouseButton::Left)
            .buttons(buttons)
            .click_count(1)
            .build()
            .expect("a mouse event has its type and its point");
        self.page
            .execute(event)
            .await
            .unwrap_or_else(|error| panic!("cannot drag at {point:?}: {error}"));
    }

    /// Presses the mouse's left button on the middle of the element `selector` names, scrolled into view, and holds
    /// it: whatever is on top there takes the press.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn mouse_down(&self, selector: &str) {
        self.mouse_at(selector, DispatchMouseEventType::MousePressed, 1).await;
    }

    /// Releases the mouse's left button on the middle of the element `selector` names: whatever is on top there takes
    /// the release.
    ///
    /// # Panics
    ///
    /// When there is no such element with a box within [`PATIENCE`](crate::PATIENCE).
    pub async fn mouse_up(&self, selector: &str) {
        self.mouse_at(selector, DispatchMouseEventType::MouseReleased, 0).await;
    }

    async fn mouse_at(&self, selector: &str, kind: DispatchMouseEventType, buttons: i64) {
        let point = self.middle(selector).await;
        let event = DispatchMouseEventParams::builder()
            .r#type(kind)
            .x(point.x)
            .y(point.y)
            .button(MouseButton::Left)
            .buttons(buttons)
            .click_count(1)
            .build()
            .expect("a mouse event has its type and its point");
        self.page
            .execute(event)
            .await
            .unwrap_or_else(|error| panic!("cannot press the mouse on `{selector}`: {error}"));
    }

    async fn middle(&self, selector: &str) -> Point {
        self.point(selector, false).await
    }

    /// The middle of the element `selector` names, once no veil covers it.
    async fn unveiled(&self, selector: &str) -> Point {
        self.point(selector, true).await
    }

    async fn point(&self, selector: &str, unveiled: bool) -> Point {
        let quoted = serde_json::to_string(selector).expect("a string is JSON");
        let script = format!(
            "(() => {{ const e = document.querySelector({quoted}); if (!e) return 'there is no such element'; \
             e.scrollIntoViewIfNeeded(true); const r = e.getBoundingClientRect(); \
             if (r.width <= 0 || r.height <= 0) return 'it has no box yet'; \
             const l = Math.max(r.left, 0), t = Math.max(r.top, 0); \
             const w = Math.min(r.right, innerWidth) - l, h = Math.min(r.bottom, innerHeight) - t; \
             if (w <= 0 || h <= 0) return 'it is not in the window'; \
             const x = l + w / 2, y = t + h / 2; \
             if ({unveiled} && document.elementFromPoint(x, y)?.closest('.bails-veil, .bails-local-veil')) \
             return 'a veil covers it'; \
             return [x, y]; }})()"
        );
        let last = Mutex::new(String::from("it was never read"));
        eventually(
            &format!("an element `{selector}` with a box to press"),
            || async {
                match tokio::time::timeout(LOOK, self.try_eval(&script)).await {
                    Ok(Ok(serde_json::Value::Array(at))) => match at.as_slice() {
                        [serde_json::Value::Number(x), serde_json::Value::Number(y)] => {
                            return Some(Point {
                                x: x.as_f64()?,
                                y: y.as_f64()?,
                            });
                        }
                        _ => *last.lock().unwrap() = format!("it was {at:?}"),
                    },
                    Ok(Ok(value)) => *last.lock().unwrap() = format!("{value}"),
                    Ok(Err(error)) => *last.lock().unwrap() = format!("it failed: {error}"),
                    Err(_) => *last.lock().unwrap() = format!("it was not answered within {LOOK:?}"),
                }
                None
            },
            || last.lock().unwrap().clone(),
        )
        .await
    }

    async fn click_at(&self, point: Point, count: i64) {
        let options = ClickOptions::builder().click_count(count).build();
        self.page
            .click_with(point, options)
            .await
            .unwrap_or_else(|error| panic!("cannot click at {point:?}: {error}"));
    }

    /// Clicks into the element `selector` names, then types `text` into it, a key at a time.
    ///
    /// # Panics
    ///
    /// When there is no such element, or a character has no key.
    pub async fn type_into(&self, selector: &str, text: &str) {
        self.click(selector).await;
        self.type_text(text).await;
    }

    /// Types `text` where the focus is, a key at a time.
    ///
    /// # Panics
    ///
    /// When a character has no key.
    pub async fn type_text(&self, text: &str) {
        for key in text.chars() {
            self.press(&key.to_string()).await;
        }
    }

    /// Presses and lets go of `key`, such as `a`, `Enter` or `ArrowLeft`, where the focus is.
    ///
    /// # Panics
    ///
    /// When there is no such key.
    pub async fn press(&self, key: &str) {
        self.press_with(key, 0).await;
    }

    /// Presses and lets go of `key` with Shift held, as Shift+Tab, where the focus is.
    ///
    /// # Panics
    ///
    /// When there is no such key.
    pub async fn press_shifted(&self, key: &str) {
        // The modifiers of the protocol: Alt 1, Ctrl 2, Meta 4, Shift 8.
        self.press_with(key, 8).await;
    }

    /// Presses and lets go of `key` with Alt held, as Alt+ArrowDown, where the focus is.
    ///
    /// # Panics
    ///
    /// When there is no such key.
    pub async fn press_alt(&self, key: &str) {
        self.press_with(key, 1).await;
    }

    /// Presses and lets go of `key` with Ctrl held, as Ctrl+S, where the focus is.
    ///
    /// # Panics
    ///
    /// When there is no such key.
    pub async fn press_ctrl(&self, key: &str) {
        self.press_with(key, 2).await;
    }

    async fn press_with(&self, key: &str, modifiers: i64) {
        let definition = USKEYBOARD_LAYOUT
            .iter()
            .find(|definition| definition.key == key)
            .unwrap_or_else(|| panic!("no key {key:?}"));
        // As Puppeteer does: a key that types a character goes down with its text, the others raw.
        let text = definition
            .text
            .or((definition.key.len() == 1).then_some(definition.key));
        let event = DispatchKeyEventParams::builder()
            .modifiers(modifiers)
            .key(definition.key)
            .code(definition.code)
            .windows_virtual_key_code(definition.key_code)
            .native_virtual_key_code(definition.key_code);
        let down = match text {
            Some(text) => event.clone().r#type(DispatchKeyEventType::KeyDown).text(text),
            None => event.clone().r#type(DispatchKeyEventType::RawKeyDown),
        };
        for event in [down, event.r#type(DispatchKeyEventType::KeyUp)] {
            let event = event.build().expect("a key event has its type");
            self.page
                .execute(event)
                .await
                .unwrap_or_else(|error| panic!("cannot press {key:?}: {error}"));
        }
    }

    /// The text of the element `selector` names.
    ///
    /// # Panics
    ///
    /// When there is no such element.
    pub async fn text(&self, selector: &str) -> String {
        self.eval(&format!("{}.textContent", element(selector))).await
    }

    /// The value of the form control `selector` names.
    ///
    /// # Panics
    ///
    /// When there is no such element.
    pub async fn value(&self, selector: &str) -> String {
        self.eval(&format!("{}.value", element(selector))).await
    }

    /// Whether the page has an element that `selector` names.
    pub async fn has(&self, selector: &str) -> bool {
        self.eval(&format!("document.querySelector({}) !== null", quoted(selector)))
            .await
    }
}

/// The CSS selector of the element with the id `id`, which may hold characters such as `:`, as in `bails-form:name`.
pub fn by_id(id: &str) -> String {
    format!("[id={}]", quoted(id))
}

/// The CSS selector of the element of the component at `path`, such as `form:name`, by its `bails:path` attribute:
/// in [development](bails::Mode::Development) only, where every component's element carries one, as the tester finds
/// them. A component's element carries an id only where it needs one (#140); a test of a page in production finds it
/// by an id the page gives it. In the page's scripts, `byPath(path)` is the element, or `null`.
pub fn by_path(path: &str) -> String {
    format!("[bails\\:path={}]", quoted(path))
}

/// The JavaScript expression of the element `selector` names, which throws when there is none.
fn element(selector: &str) -> String {
    let selector = quoted(selector);
    format!("(document.querySelector({selector}) ?? (() => {{ throw new Error('no element ' + {selector}); }})())")
}

/// `text` as a JavaScript string.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).expect("a string is JSON")
}

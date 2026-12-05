//! The tasks: a list of tasks shared by everyone who opens it, which the server pushes to every page (#13).
//!
//! The tasks live in a [`Board`], kept in memory, which stands for a database: the application puts it into every
//! request's extensions. The page is a [`DataPage`]: its state keeps only who the visitor is and the task they are
//! typing, and it loads the tasks for each request. Whoever adds a task, marks it done or removes it changes the board,
//! and pushes to the topic `tasks` a push that fires it, with what happened.
//!
//! Every page open on the list subscribes its `tasks` to the topic, with a handler: when the push comes, each page's
//! client sends the event `push` to its own page, by Ajax, in its own session, and the handler adds the list, rendered
//! from the board loaded again, and says with a notification of Advanced Widgets who did what. The page that did it
//! needs neither: its own answer brought the list already. So no page renders the list for another, and what each
//! shows is its own.
//!
//! The application takes WebSockets when asked (#14): each page then gets its pushes, and sends its events, over one
//! socket, rather than over server-sent events and Ajax; the page says which.
//!
//! `main.rs` serves the application on Axum, and `tests/tasks.rs` drives two visitors with the tester.

use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::{Notifications, NotifyExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_of, for_each_child_of};
use bails::form::Level;
use bails::push::{Audience, Push};
use bails::{
    App, Button, Child, Children, Component, ComponentExt, Container, DataPage, EventContext, FeedbackPanel, Form,
    Head, InState, Label, Link, ListView, Loaded, Markup, Mode, PageContext, RenderContext, Result, TextField,
    WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[template("page.html")]
struct PageView;

/// The page's style sheet, served by the application with a hash of its content in its URL.
pub static STYLE: Asset = Asset::new("tasks/page.css", "text/css; charset=utf-8", include_bytes!("page.css"));

/// The topic every page of the list subscribes to.
pub const TOPIC: &str = "tasks";

/// A task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Its key.
    pub id: u64,
    /// What there is to do.
    pub text: String,
    /// Who added it.
    pub by: String,
    /// Whether it is done.
    pub done: bool,
}

/// The tasks, which every request of every visitor shares: a database, in an application of its own.
#[derive(Clone, Default)]
pub struct Board {
    tasks: Arc<Mutex<(u64, Vec<Task>)>>,
}

impl Board {
    /// An empty board.
    pub fn new() -> Self {
        Self::default()
    }

    /// The tasks, in the order they were added.
    pub fn tasks(&self) -> Vec<Task> {
        self.lock().1.clone()
    }

    /// Adds a task to do, by `by`.
    pub fn add(&self, text: impl Into<String>, by: impl Into<String>) -> Task {
        let mut board = self.lock();
        board.0 += 1;
        let task = Task {
            id: board.0,
            text: text.into(),
            by: by.into(),
            done: false,
        };
        board.1.push(task.clone());
        task
    }

    /// Marks the task done, or not done; `None` when there is none of `id`.
    pub fn toggle(&self, id: u64) -> Option<Task> {
        let mut board = self.lock();
        let task = board.1.iter_mut().find(|task| task.id == id)?;
        task.done = !task.done;
        Some(task.clone())
    }

    /// Removes the task; `None` when there is none of `id`.
    pub fn remove(&self, id: u64) -> Option<Task> {
        let mut board = self.lock();
        let index = board.1.iter().position(|task| task.id == id)?;
        Some(board.1.remove(index))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (u64, Vec<Task>)> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The page's parameters: who the visitor is, `/?name=Bea`.
#[derive(Default, Serialize, Deserialize)]
pub struct Who {
    /// The visitor's name, `Ana` when none.
    pub name: Option<String>,
}

/// What the page keeps between requests: who the visitor is, and the task they are typing. Not the tasks.
#[derive(Default, Serialize, Deserialize)]
pub struct Desk {
    /// The visitor's name.
    pub name: String,
    /// The task the visitor is typing.
    pub draft: String,
    /// Whether the application takes WebSockets.
    pub websocket: bool,
}

/// In the requests' extensions when the application takes WebSockets: the page says so.
#[derive(Clone, Copy, Debug)]
pub struct WebSockets;

/// What the page's tree reads: its state, with the tasks loaded for it in this request.
pub type View = Loaded<Desk, Vec<Task>>;

/// The page, at `/`.
pub struct TasksPage;

impl DataPage for TasksPage {
    type Params = Who;
    type State = Desk;
    type Data = Vec<Task>;

    async fn init(who: Who, cx: &PageContext<'_>) -> Result<Desk> {
        let name = who
            .name
            .map(|name| name.trim().chars().take(20).collect::<String>())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Ana".into());
        Ok(Desk {
            name,
            draft: String::new(),
            websocket: cx.extension::<WebSockets>().is_some(),
        })
    }

    async fn load(_desk: &Desk, cx: &PageContext<'_>) -> Result<Vec<Task>> {
        Ok(cx.extension::<Board>().map(Board::tasks).unwrap_or_default())
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        use page_view::page::tasks;

        Box::new(PageView {
            page: Body(page_view::Page {
                notifications: Notifications::new(),
                name: Label::new(|page: &View| page.name.clone()),
                other: Container::new(page_view::page::Other {
                    name: Label::new(|page: &View| other(&page.name).to_owned()),
                })
                .set_attribute("href", |page: &View| format!("/?name={}", other(&page.name))),
                transport: Label::new(|page: &View| {
                    if page.websocket {
                        "Changes come over a WebSocket, over which the page sends its own too."
                    } else {
                        "Changes come over server-sent events, and the page sends its own by Ajax."
                    }
                }),
                form: Form::new(page_view::page::Form {
                    text: TextField::new(InState(lens!(Desk => draft))).required(),
                    add: Button::new(|page: &mut View, cx| {
                        let text = std::mem::take(&mut page.draft);
                        if let Some(board) = cx.extension::<Board>() {
                            let task = board.add(text.trim(), page.name.clone());
                            tell(cx, &page.name, "added", &task);
                        }
                        cx.add("page:form");
                        cx.add("page:tasks");
                    }),
                    messages: FeedbackPanel::within_parent(),
                })
                .on_error(|_: &mut View, cx| cx.add("page:form")),
                tasks: Container::new(page_view::page::Tasks {
                    summary: Label::new(|page: &View| summary(page.data())),
                    empty: Container::empty().visible_when(|page: &View| page.data().is_empty()),
                    rows: ListView::new(
                        |page: &View| page.data().iter().map(|task| task.id).collect::<Vec<_>>(),
                        |id: u64| tasks::Rows {
                            task: Container::new(tasks::rows::Task {
                                toggle: Link::new(move |page: &mut View, cx| {
                                    if let Some(task) = cx.extension::<Board>().and_then(|board| board.toggle(id)) {
                                        let did = if task.done { "done" } else { "reopened" };
                                        tell(cx, &page.name, did, &task);
                                    }
                                    cx.add("page:tasks");
                                })
                                .set_attribute("aria-pressed", move |page: &View| {
                                    task(page, id, |task| task.done.to_string())
                                })
                                .set_attribute("title", move |page: &View| {
                                    task(page, id, |task| if task.done { "Not done" } else { "Done" }.to_owned())
                                }),
                                text: Label::new(move |page: &View| task(page, id, |task| task.text.clone())),
                                by: Label::new(move |page: &View| task(page, id, |task| task.by.clone())),
                                remove: Link::new(move |page: &mut View, cx| {
                                    if let Some(task) = cx.extension::<Board>().and_then(|board| board.remove(id)) {
                                        tell(cx, &page.name, "removed", &task);
                                    }
                                    cx.add("page:tasks");
                                }),
                            })
                            .append_attribute(
                                "class",
                                move |page: &View| {
                                    page.data()
                                        .iter()
                                        .any(|task| task.id == id && task.done)
                                        .then_some("done")
                                },
                                " ",
                            ),
                        },
                    ),
                })
                // Another page changed the board: this one renders its list again, from the board as it is now, and
                // says who did what. The page that did it has its list already.
                .on_push(TOPIC, |_page: &mut View, cx, data| {
                    if data["page"].as_str() == Some(cx.page_key().as_str()) {
                        return;
                    }
                    cx.add("page:tasks");
                    if let Some(text) = news(data) {
                        cx.notify(Level::Info, text);
                    }
                }),
            }),
        })
    }

    fn params(desk: &Desk) -> Option<Who> {
        Some(Who {
            name: Some(desk.name.clone()),
        })
    }
}

/// Pushes to every page of the list that `name` did `did` to `task`, with the key of the page that did it, which
/// needs no telling.
fn tell(cx: &mut EventContext<'_>, name: &str, did: &str, task: &Task) {
    let page = cx.page_key();
    cx.push(
        Audience::topic(TOPIC),
        Push::new().fire(
            TOPIC,
            json!({ "page": page.as_str(), "by": name, "did": did, "text": task.text }),
        ),
    );
}

/// What a push to the topic says happened, as a notification: `Bea added «Buy milk».`
pub fn news(data: &Value) -> Option<String> {
    let by = data["by"].as_str()?;
    let text = data["text"].as_str()?;
    let did = match data["did"].as_str()? {
        "added" => "added",
        "done" => "finished",
        "reopened" => "reopened",
        "removed" => "removed",
        _ => return None,
    };
    Some(format!("{by} {did} «{text}»."))
}

/// Someone else than `name`, to open the page as.
fn other(name: &str) -> &'static str {
    if name == "Bea" { "Ana" } else { "Bea" }
}

/// How many tasks there are, and how many are done.
fn summary(tasks: &[Task]) -> String {
    let done = tasks.iter().filter(|task| task.done).count();
    match tasks.len() {
        0 => String::new(),
        1 => format!("1 task, {done} done"),
        count => format!("{count} tasks, {done} done"),
    }
}

/// What `read` reads of the task `id`, or nothing when it is gone.
fn task(page: &View, id: u64, read: impl Fn(&Task) -> String) -> String {
    page.data()
        .iter()
        .find(|task| task.id == id)
        .map(read)
        .unwrap_or_default()
}

/// The page's `<body>`, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<View>> Component<View> for Body<C> {
    fn render(&self, markup: &Markup, page: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, page)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _page: &View, id: &str) -> Option<Child<'a, View>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _page: &View,
        visit: &mut dyn FnMut(&str, Child<'_, View>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn head(&self, _page: &View, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. Its pages share `board`; it serves the widgets' scripts and style sheets, and the page's. With
/// `websockets`, its pages connect by WebSocket (#14), and keep to server-sent events and Ajax where a socket does not
/// open.
pub fn app(mode: Mode, board: Board, websockets: bool) -> App {
    let builder = App::builder()
        .mount::<TasksPage>("/")
        .widgets()
        .asset(&STYLE)
        .extension(board)
        .mode(mode);
    if websockets {
        builder.websockets().extension(WebSockets).build()
    } else {
        builder.build()
    }
}

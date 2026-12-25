//! The tasks: a list of tasks shared by everyone who opens it, which the server pushes to every page (#13).
//!
//! The tasks live in a [`Board`], kept in memory, which stands for a database: the application puts it into every
//! request's extensions. The page is a [`DataPage`]: its state keeps only who the visitor is and the task they are
//! typing, and it loads the board's topic and tasks for each request. Whoever adds a task, marks it done or removes it
//! changes the board, and pushes to the board's topic, `tasks`, a push that fires it, with what happened.
//!
//! Every page open on the list subscribes its `tasks` to the board's topic, with a handler: when the push comes, each
//! page's client sends the event `push` to its own page, by Ajax, in its own session, and the handler adds the list,
//! rendered from the board loaded again, and says with a notification of Advanced Widgets who did what. The page that
//! did it needs neither: its own answer brought the list already. So no page renders the list for another, and what
//! each shows is its own.
//!
//! A board made with [`Board::apart`] has a topic of its own, `tasks.<id>`: its pushes reach the pages of that board
//! alone. The examples' site gives each visitor such a board (#200), so what one visitor does never reaches another's
//! pages; the page reads the topic from the board of its request, and the server signs a page's subscription only to
//! the topics its own components name. A board keeps a [limited](Board::with_limit) number of tasks, and a task is
//! [`TASK_LENGTH`] characters at most.
//!
//! The application takes WebSockets when asked (#14): each page then gets its pushes, and sends its events, over one
//! socket, rather than over server-sent events and Ajax; the page says which.
//!
//! The page speaks English, Spanish, French and German (#224), each page in its own visitor's language: a push carries
//! what happened, not a sentence, and each page's handler says it in its own. A text can't hold a component yet
//! (#263), so the link to open the page as someone else ends its paragraph. The field's placeholder is a text of the
//! template (#242); the labels with arguments read from the page, as the summary's plural, and the toggle's `title` are
//! texts the code names, [`Label::text`] and [`Text`] (#243), formatted in the language of each render.
//!
//! `main.rs` serves the application on Axum, and `tests/tasks.rs` drives two visitors with the tester.

use std::sync::{Arc, Mutex, PoisonError};

use antilia_widgets::{Notifications, NotifyExt, WidgetTextsExt, WidgetsExt};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::{FormTextsExt, Length, Level};
use bails::push::{PageKey, Push, Topic, TopicOf};
use bails::{
    App, AppBuilder, Args, Button, Child, Children, Component, ComponentExt, Container, DataPage, EventContext,
    FeedbackPanel, Form, Handle, Head, InState, Label, Link, ListView, Loaded, Markup, Mode, PageContext,
    RenderContext, Result, Text, TextField, Texts, WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

const FORM: Handle = Handle::new();
const TASKS: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

/// The topic every page of a [`Board::new`] subscribes to, and the start of the topic of a [`Board::apart`].
pub const TOPIC: TopicOf<News> = TopicOf::new("tasks");

/// What a push to a board's topic says happened.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct News {
    /// The page that did it, which needs no telling.
    pub page: PageKey,
    /// Who did it.
    pub by: String,
    /// What they did.
    pub did: Did,
    /// The task's text.
    pub text: String,
}

/// What happened to a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Did {
    /// It is new.
    Added,
    /// It is done.
    Done,
    /// It is to do again.
    Reopened,
    /// It is gone.
    Removed,
}

/// The most characters a task has.
pub const TASK_LENGTH: usize = 100;

/// The tasks a board starts with when it is not empty, as the one `main.rs` serves and the examples' site gives each
/// visitor: what to do, and who added it.
pub const FIRST_TASKS: [(&str, &str); 2] = [("Water the plants", "Ana"), ("Book the train", "Bea")];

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

/// The tasks, which every request that brings the board shares, of every visitor of an application of its own: a
/// database, in memory. Clones share the tasks.
#[derive(Clone)]
pub struct Board {
    tasks: Arc<Mutex<(u64, Vec<Task>)>>,
    /// The topic its pages subscribe to, and its pushes go to.
    topic: TopicOf<News>,
    /// The most tasks it keeps.
    limit: Option<usize>,
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Board {
    /// An empty board, whose pushes go to the topic [`TOPIC`], `tasks`.
    pub fn new() -> Self {
        Self {
            tasks: Arc::default(),
            topic: TOPIC,
            limit: None,
        }
    }

    /// An empty board of its own, whose pushes go to the topic `tasks.<id>`, and so reach the pages of this board
    /// alone, as the examples' site gives each visitor (#200). `id` is a key the server made, such as random
    /// hexadecimal digits, never one a request brought.
    ///
    /// # Panics
    ///
    /// When `tasks.<id>` is no topic's name ([`Topic::new`]): a mistake of the code.
    pub fn apart(id: &str) -> Self {
        Self {
            topic: Topic::new(format!("{}.{id}", TOPIC.as_str())).into(),
            ..Self::new()
        }
    }

    /// The same board, which keeps `tasks` tasks at most, at least one: a task added past it drops the oldest.
    pub fn with_limit(mut self, tasks: usize) -> Self {
        self.limit = Some(tasks.max(1));
        self
    }

    /// The topic its pages subscribe to, and its pushes go to: `tasks`, or `tasks.<id>` for a board
    /// [apart](Self::apart).
    pub fn topic(&self) -> TopicOf<News> {
        self.topic.clone()
    }

    /// The tasks, in the order they were added.
    pub fn tasks(&self) -> Vec<Task> {
        self.lock().1.clone()
    }

    /// Adds a task to do, by `by`; past the board's limit, the oldest goes.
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
        if let Some(limit) = self.limit {
            let over = board.1.len().saturating_sub(limit);
            board.1.drain(..over);
        }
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

/// What a request loads for the page: its board's topic, and the tasks.
#[derive(Clone, Debug)]
pub struct Listed {
    /// The topic of the request's board, which the page subscribes to.
    pub topic: TopicOf<News>,
    /// The tasks, in the order they were added.
    pub tasks: Vec<Task>,
}

/// What the page's tree reads: its state, with the board's topic and tasks loaded for it in this request.
pub type View = Loaded<Desk, Listed>;

/// The page, at `/`.
pub struct TasksPage;

impl DataPage for TasksPage {
    type Params = Who;
    type State = Desk;
    type Data = Listed;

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

    async fn load(_desk: &Desk, cx: &PageContext<'_>) -> Result<Listed> {
        Ok(cx
            .extension::<Board>()
            .map(|board| Listed {
                topic: board.topic(),
                tasks: board.tasks(),
            })
            .unwrap_or_else(|| Listed {
                topic: TOPIC,
                tasks: Vec::new(),
            }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        use page_view::page::tasks;

        // The topic of the request's board, and of none other: the server signs the page's subscription to it alone.
        let topic = page.data().topic.clone();
        Box::new(PageView {
            page: Body(page_view::Page {
                site_bar: SiteBar::new(),
                notifications: Notifications::new(),
                // Texts with arguments read from the page, in the language of each render (#243).
                you: Label::text("you-are", |page: &View| Args::new().with("name", page.name.clone())),
                other: Label::text("open-as", |page: &View| Args::new().with("name", other(&page.name)))
                    .set_attribute("href", |page: &View| format!("/?name={}", other(&page.name))),
                transport: Label::new(|page: &View| {
                    Text::new(if page.websocket {
                        "over-websocket"
                    } else {
                        "over-events"
                    })
                }),
                form: Form::new(page_view::page::Form {
                    text: TextField::new(InState(lens!(Desk => draft)))
                        .required()
                        .validator(Length::max(TASK_LENGTH)),
                    add: Button::new(|page: &mut View, cx| {
                        let text = std::mem::take(&mut page.draft);
                        if let Some(board) = cx.extension::<Board>().cloned() {
                            let task = board.add(text.trim(), page.name.clone());
                            tell(cx, &board, &page.name, Did::Added, &task);
                        }
                        cx.add(&FORM);
                        cx.add(&TASKS);
                    }),
                    messages: FeedbackPanel::within_parent(),
                })
                .on_error(|_: &mut View, cx| cx.add(&FORM))
                .handle(FORM),
                tasks: Container::new(page_view::page::Tasks {
                    summary: Label::text("tasks-summary", |page: &View| {
                        let tasks = &page.data().tasks;
                        let done = tasks.iter().filter(|task| task.done).count();
                        Args::new().with("count", tasks.len()).with("done", done)
                    })
                    .visible_when(|page: &View| !page.data().tasks.is_empty()),
                    empty: Container::empty().visible_when(|page: &View| page.data().tasks.is_empty()),
                    rows: ListView::new(
                        |page: &View| page.data().tasks.iter().map(|task| task.id).collect::<Vec<_>>(),
                        |id: u64| tasks::Rows {
                            task: Container::new(tasks::rows::Task {
                                toggle: Link::new(move |page: &mut View, cx| {
                                    if let Some(board) = cx.extension::<Board>().cloned()
                                        && let Some(task) = board.toggle(id)
                                    {
                                        let did = if task.done { Did::Done } else { Did::Reopened };
                                        tell(cx, &board, &page.name, did, &task);
                                    }
                                    cx.add(&TASKS);
                                })
                                .set_attribute("aria-pressed", move |page: &View| {
                                    task(page, id, |task| task.done.to_string())
                                })
                                // A text people read, in the language of each render, of a task that may be gone.
                                .set_attribute("title", move |page: &View| {
                                    page.data()
                                        .tasks
                                        .iter()
                                        .find(|task| task.id == id)
                                        .map(|task| Text::new(if task.done { "mark-not-done" } else { "mark-done" }))
                                }),
                                text: Label::new(move |page: &View| task(page, id, |task| task.text.clone())),
                                by: Label::text("by", move |page: &View| {
                                    Args::new().with("name", task(page, id, |task| task.by.clone()))
                                }),
                                remove: Link::new(move |page: &mut View, cx| {
                                    if let Some(board) = cx.extension::<Board>().cloned()
                                        && let Some(task) = board.remove(id)
                                    {
                                        tell(cx, &board, &page.name, Did::Removed, &task);
                                    }
                                    cx.add(&TASKS);
                                }),
                            })
                            .append_attribute(
                                "class",
                                move |page: &View| {
                                    page.data()
                                        .tasks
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
                .on_topic(topic, |_page: &mut View, cx, news| {
                    if news.page == cx.page_key() {
                        return;
                    }
                    cx.add(&TASKS);
                    if let Some(text) = told(cx, news) {
                        cx.notify(Level::Info, text);
                    }
                })
                .handle(TASKS),
            })
            .with_markup_id(),
        })
    }

    fn params(desk: &Desk) -> Option<Who> {
        Some(Who {
            name: Some(desk.name.clone()),
        })
    }
}

/// Pushes to every page of `board` that `name` did `did` to `task`, with the key of the page that did it, which
/// needs no telling.
fn tell(cx: &mut EventContext<'_>, board: &Board, name: &str, did: Did, task: &Task) {
    let news = News {
        page: cx.page_key(),
        by: name.to_owned(),
        did,
        text: task.text.clone(),
    };
    match Push::new().fire_of(board.topic(), &news) {
        Ok(push) => cx.push(board.topic(), push),
        Err(error) => cx.fail(error),
    }
}

/// What a push to the topic says happened, as a notification in the event's language: `Bea added «Buy milk».`
fn told(cx: &EventContext<'_>, news: News) -> Option<String> {
    let key = match news.did {
        Did::Added => "news-added",
        Did::Done => "news-done",
        Did::Reopened => "news-reopened",
        Did::Removed => "news-removed",
    };
    let args = Args::new().with("by", news.by).with("text", news.text);
    cx.text_with(key, &args).ok()
}

/// Someone else than `name`, to open the page as.
fn other(name: &str) -> &'static str {
    if name == "Bea" { "Ana" } else { "Bea" }
}

/// What `read` reads of the task `id`, or nothing when it is gone.
fn task(page: &View, id: u64, read: impl Fn(&Task) -> String) -> String {
    page.data()
        .tasks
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

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _page: &View, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// The texts of the application and its page, the widgets' and the bar's on top of the page, in English, Spanish,
/// French and German.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the tasks' texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. Its pages share `board`; it has [`texts`], and serves the widgets' scripts and style sheets, and
/// the page's. With `websockets`, its pages connect by WebSocket (#14), and keep to server-sent events and Ajax where a
/// socket does not open.
pub fn app(mode: Mode, board: Board, websockets: bool) -> App {
    builder(mode, board, websockets).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175), which puts a board of each visitor's own into each request (#200), found before
/// `board`.
pub fn builder(mode: Mode, board: Board, websockets: bool) -> AppBuilder {
    let builder = App::builder()
        .mount::<TasksPage>("/")
        .texts(texts())
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .extension(board)
        .mode(mode);
    if websockets {
        builder.websockets().extension(WebSockets)
    } else {
        builder
    }
}

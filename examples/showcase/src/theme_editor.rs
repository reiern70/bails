//! The theme editor, `/theme-editor`.

use std::time::Duration;

use antilia_widgets::table::{AntiliaTable, Column, Export, Place, Reading, Selection, TableData, TableState};
use antilia_widgets::tabs::Design;
use antilia_widgets::theme_editor::{EditedTheme, ThemeEditor, draft_theme};
use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, CollapsiblePanel, Dialog, DialogSize, DialogState, FloatingPanel,
    Notification, Notifications, NotifyExt, Placement, ProgressBar, Tabs, ThemeExt, fields,
};
use bails::form::Level;
use bails::{
    Component, ComponentExt, ComponentPath, Container, DataPage, Form, Handle, InState, Link, Loaded, PageContext,
    Result, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::bean_grid::MAX_SEARCH;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, theme_choice};
use crate::json_grid::search_look;
use crate::users::{User, Users};

const DIALOG: Handle = Handle::new();
const PREVIEW: Handle = Handle::new();
const STACK: Handle = Handle::new();

#[template("theme_editor.html")]
struct ThemeEditorView;

/// The levels of the notifications shown, the last on top.
const LEVELS: [(Level, &str); 4] = [
    (Level::Info, "info"),
    (Level::Warning, "warning"),
    (Level::Error, "error"),
    (Level::Success, "success"),
];

/// Which of the preview's collapsible panels are open.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Opened {
    pub collapsible: bool,
    pub nested: bool,
    pub first: bool,
    pub deeper: bool,
    pub second: bool,
    pub floating: bool,
    pub tabs: bool,
    pub dialog: bool,
}

impl Default for Opened {
    fn default() -> Self {
        Self {
            collapsible: true,
            nested: true,
            first: true,
            deeper: true,
            second: false,
            floating: false,
            tabs: false,
            dialog: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThemeStudio {
    pub frame: Frame,
    pub edited: EditedTheme,
    pub tab: String,
    pub pill: String,
    pub opened: Opened,
    pub dialog: DialogState,
    pub floating: DialogState,
    pub json_users: TableState<String>,
    pub bean_users: TableState<String>,
}

/// The users the grids show.
#[derive(Default)]
pub struct Grids {
    pub json_users: TableData<User>,
    pub bean_users: TableData<User>,
}

type View = Loaded<ThemeStudio, Grids>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn theme_chosen(&mut self) {
        self.edited = EditedTheme::starting(&self.frame.theme);
    }
}

/// A panel of the preview titled by the text `title`, open as the place `opened` says, which keeps the user's choice.
macro_rules! folding {
    ($opened:ident, $title:literal) => {
        CollapsiblePanel::new(InState(lens!(ThemeStudio => opened.$opened)), |_: &View| text($title)).remember()
    };
}

/// The grid of a preview, set as Advanced Widgets' previews set theirs.
fn preview_grid<C>(table: AntiliaTable<View, User, String, C>) -> AntiliaTable<View, User, String, C> {
    table
        .selection(Selection::Many)
        .navigation(Place::Top)
        .selection_bar(Place::Top)
        .rows_per_page([10, 25, 50])
        .full_width(true)
        .column_chooser()
        .movable_columns()
        .export(Export::csv(Users).file_name("users.csv"))
        .search_with(MAX_SEARCH, search_look())
}

/// The theme editor's page.
pub struct ThemeEditorPage;

impl DataPage for ThemeEditorPage {
    type Params = ();
    type State = ThemeStudio;
    type Data = Grids;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<ThemeStudio> {
        let frame = Frame::of(cx);
        Ok(ThemeStudio {
            edited: EditedTheme::starting(&frame.theme),
            frame,
            floating: DialogState::shown(),
            ..ThemeStudio::default()
        })
    }

    async fn load(studio: &ThemeStudio, cx: &PageContext<'_>) -> Result<Grids> {
        let reading = || Reading::new().per_page(10).sortable(["first_name", "last_name"]);
        Ok(Grids {
            json_users: reading().load(&Users, &studio.json_users, cx).await?,
            bean_users: reading().load(&Users, &studio.bean_users, cx).await?,
        })
    }

    async fn load_for_event(
        studio: &ThemeStudio,
        target: &ComponentPath,
        cx: &PageContext<'_>,
    ) -> Result<Option<Grids>> {
        let json_users = Reading::new()
            .per_page(10)
            .load_for_event(&Users, &studio.json_users, "preview:tabs:json_grid:users", target, cx)
            .await?;
        if let Some(json_users) = json_users {
            return Ok(Some(Grids {
                json_users,
                ..Grids::default()
            }));
        }
        let bean_users = Reading::new()
            .per_page(10)
            .load_for_event(&Users, &studio.bean_users, "preview:tabs:bean_grid:users", target, cx)
            .await?;
        Ok(bean_users.map(|bean_users| Grids {
            bean_users,
            ..Grids::default()
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        let editor = ComponentPath::parse("editor").unwrap_or_else(|_| ComponentPath::root());
        Box::new(ThemeEditorView {
            layout: demo(page.frame.notifications, Demo::shown_by("theme_editor.rs")),
            start: Form::new(theme_editor_view::Start { theme: theme_choice() }),
            editor: ThemeEditor::new(InState(lens!(ThemeStudio => edited)))
                .compact()
                .on_edit(|_: &mut View, cx| {
                    // The preview's stack shows its notifications again in each render: those shown go first.
                    cx.close_notifications();
                    cx.add(&PREVIEW);
                }),
            preview: Container::new(theme_editor_view::Preview {
                tabs: Tabs::new("tab", InState(lens!(ThemeStudio => tab))).with_children(
                    theme_editor_view::preview::Tabs {
                        progress_tab: Container::new(theme_editor_view::preview::tabs::ProgressTab {
                            running: ProgressBar::of(|_: &View| Some(62.0)),
                            finished: ProgressBar::of(|_: &View| Some(100.0)),
                            unknown: ProgressBar::of(|_: &View| None),
                        }),
                        json_grid: Container::new(theme_editor_view::preview::tabs::JsonGrid {
                            users: preview_grid(AntiliaTable::new(
                                InState(lens!(ThemeStudio => json_users)),
                                |page: &View| &page.data().json_users,
                            ))
                            .columns(theme_editor_view::preview::tabs::json_grid::Users {
                                first_name: Column::new(fields!(User: first_name))
                                    .header("first-name")
                                    .sortable("first_name")
                                    .hideable()
                                    .movable(),
                                last_name: Column::new(fields!(User: last_name))
                                    .header("last-name")
                                    .sortable("last_name")
                                    .hideable()
                                    .movable(),
                                city: Column::new(fields!(User: city)).header("city").hideable().movable(),
                                country: Column::new(fields!(User: country_name))
                                    .header("country")
                                    .hideable()
                                    .movable(),
                            }),
                        }),
                        bean_grid: Container::new(theme_editor_view::preview::tabs::BeanGrid {
                            users: preview_grid(AntiliaTable::new(
                                InState(lens!(ThemeStudio => bean_users)),
                                |page: &View| &page.data().bean_users,
                            ))
                            .columns(theme_editor_view::preview::tabs::bean_grid::Users {
                                first_name: Column::new(fields!(User: first_name))
                                    .header("first-name")
                                    .sortable("first_name")
                                    .hideable()
                                    .movable(),
                                last_name: Column::new(fields!(User: last_name))
                                    .header("last-name")
                                    .sortable("last_name")
                                    .hideable()
                                    .movable(),
                                city: Column::new(fields!(User: city)).header("city").hideable().movable(),
                                country: Column::new(fields!(User: country_name))
                                    .header("country")
                                    .hideable()
                                    .movable(),
                            }),
                        }),
                        panels: Container::new(theme_editor_view::preview::tabs::Panels {
                            collapsible: folding!(collapsible, "theme-editor-collapsible"),
                            nested: folding!(nested, "theme-editor-nested").with_children(
                                theme_editor_view::preview::tabs::panels::Nested {
                                    first: folding!(first, "theme-editor-nested-first").with_children(
                                        theme_editor_view::preview::tabs::panels::nested::First {
                                            deeper: folding!(deeper, "theme-editor-nested-deeper"),
                                        },
                                    ),
                                    second: folding!(second, "theme-editor-nested-second"),
                                },
                            ),
                            floating: folding!(floating, "theme-editor-floating-section").with_children(
                                theme_editor_view::preview::tabs::panels::Floating {
                                    floating: FloatingPanel::new(
                                        InState(lens!(ThemeStudio => floating)),
                                        |_: &View| text("theme-editor-floating-title"),
                                    )
                                    .placement(|_: &View| Placement::Inline),
                                },
                            ),
                            tabs: folding!(tabs, "theme-editor-tabs-section").with_children(
                                theme_editor_view::preview::tabs::panels::Tabs {
                                    pills: Tabs::new("pill", InState(lens!(ThemeStudio => pill)))
                                        .design(Design::Pills)
                                        .with_children(theme_editor_view::preview::tabs::panels::tabs::Pills {
                                            first: Container::empty(),
                                            second: Container::empty(),
                                            third: Container::empty(),
                                        }),
                                },
                            ),
                            dialog: folding!(dialog, "theme-editor-dialog-section").with_children(
                                theme_editor_view::preview::tabs::panels::Dialog {
                                    open: Link::new(|page: &mut View, cx| {
                                        page.dialog.open(cx, &DIALOG);
                                    }),
                                    dialog: Dialog::new(InState(lens!(ThemeStudio => dialog)))
                                        .size(DialogSize::Small)
                                        .handle(DIALOG),
                                },
                            ),
                        }),
                        notifications_tab: Container::new(theme_editor_view::preview::tabs::NotificationsTab {
                            stack: Notifications::new()
                                .timeout(Duration::ZERO)
                                .showing(|_: &View| {
                                    LEVELS
                                        .map(|(level, name)| {
                                            Notification::new(level, text(&format!("theme-editor-notification-{name}")))
                                        })
                                        .to_vec()
                                })
                                .handle(STACK),
                            again: WidgetButton::new(|_: &View| ButtonOptions::new(text("theme-editor-again"))).on(
                                "click",
                                |_: &mut View, cx| {
                                    cx.close_notifications();
                                    cx.add(&STACK);
                                },
                            ),
                        }),
                    },
                ),
            })
            .theme(move |page: &View| draft_theme(&editor, &page.edited))
            .handle(PREVIEW),
        })
    }
}

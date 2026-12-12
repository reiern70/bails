//! The theme editor, `/theme-editor`.

use std::time::Duration;

use antilia_widgets::table::{self, AntiliaTable, Column, Reading, Selection, TableData, TableState};
use antilia_widgets::tabs::Design;
use antilia_widgets::theme_editor::{EditedTheme, ThemeEditor, draft_theme};
use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, Dialog, DialogSize, DialogState, FloatingPanel, Notification, Notifications,
    NotifyExt, ProgressBar, Tabs, ThemeExt, fields,
};
use bails::form::Level;
use bails::{
    Component, ComponentExt, ComponentPath, Container, DataPage, InState, Link, Loaded, PageContext, Result, TextField,
    lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text};
use crate::users::{User, Users};

#[template("theme_editor.html")]
struct ThemeEditorView;

/// The levels of the notifications shown, the last on top.
const LEVELS: [(Level, &str); 4] = [
    (Level::Info, "info"),
    (Level::Warning, "warning"),
    (Level::Error, "error"),
    (Level::Success, "success"),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThemeStudio {
    pub frame: Frame,
    pub edited: EditedTheme,
    pub tab: String,
    pub pill: String,
    pub dialog: DialogState,
    pub floating: DialogState,
    pub json_filter: String,
    pub json_users: TableState<String>,
    pub bean_filter: String,
    pub bean_users: TableState<String>,
}

/// The users the grids show.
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

    fn build(page: &View) -> Box<dyn Component<View>> {
        let editor = ComponentPath::parse("editor").unwrap_or_else(|_| ComponentPath::root());
        Box::new(ThemeEditorView {
            layout: demo(page.frame.notifications, Demo::shown_by("theme_editor.rs")),
            editor: ThemeEditor::new(InState(lens!(ThemeStudio => edited)))
                .starts(crate::frame::themes())
                .on_edit(|_: &mut View, cx| {
                    // The preview's stack shows its notifications again in each render: those shown go first.
                    cx.close_notifications();
                    cx.add("preview");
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
                            filter: TextField::new(InState(lens!(ThemeStudio => json_filter)))
                                .max_length(60)
                                .on_update("input", |page: &mut View, cx| {
                                    let filter = page.json_filter.trim().to_owned();
                                    page.json_users.set_filter(filter);
                                    table::reload(cx, "preview:tabs:json_grid:users");
                                }),
                            users: AntiliaTable::new(InState(lens!(ThemeStudio => json_users)), |page: &View| {
                                &page.data().json_users
                            })
                            .selection(Selection::Many)
                            .columns(theme_editor_view::preview::tabs::json_grid::Users {
                                first_name: Column::new(fields!(User: first_name))
                                    .header("first-name")
                                    .sortable("first_name"),
                                last_name: Column::new(fields!(User: last_name))
                                    .header("last-name")
                                    .sortable("last_name"),
                                city: Column::new(fields!(User: city)).header("city"),
                                country: Column::new(fields!(User: country_name)).header("country"),
                            }),
                        }),
                        bean_grid: Container::new(theme_editor_view::preview::tabs::BeanGrid {
                            filter: TextField::new(InState(lens!(ThemeStudio => bean_filter)))
                                .max_length(60)
                                .on_update("input", |page: &mut View, cx| {
                                    let filter = page.bean_filter.trim().to_owned();
                                    page.bean_users.set_filter(filter);
                                    table::reload(cx, "preview:tabs:bean_grid:users");
                                }),
                            users: AntiliaTable::new(InState(lens!(ThemeStudio => bean_users)), |page: &View| {
                                &page.data().bean_users
                            })
                            .selection(Selection::Many)
                            .columns(theme_editor_view::preview::tabs::bean_grid::Users {
                                first_name: Column::new(fields!(User: first_name))
                                    .header("first-name")
                                    .sortable("first_name"),
                                last_name: Column::new(fields!(User: last_name))
                                    .header("last-name")
                                    .sortable("last_name"),
                                city: Column::new(fields!(User: city)).header("city"),
                                country: Column::new(fields!(User: country_name)).header("country"),
                            }),
                        }),
                        panels: Container::new(theme_editor_view::preview::tabs::Panels {
                            pills: Tabs::new("pill", InState(lens!(ThemeStudio => pill)))
                                .design(Design::Pills)
                                .with_children(theme_editor_view::preview::tabs::panels::Pills {
                                    first: Container::empty(),
                                    second: Container::empty(),
                                    third: Container::empty(),
                                }),
                            open_floating: Link::new(|page: &mut View, cx| {
                                page.floating.open(cx, "preview:tabs:panels:floating");
                            }),
                            floating: FloatingPanel::new(InState(lens!(ThemeStudio => floating)), |_: &View| {
                                text("theme-editor-floating-title")
                            }),
                            open_dialog: Link::new(|page: &mut View, cx| {
                                page.dialog.open(cx, "preview:tabs:panels:dialog");
                            }),
                            dialog: Dialog::new(InState(lens!(ThemeStudio => dialog))).size(DialogSize::Small),
                        }),
                        notifications_tab: Container::new(theme_editor_view::preview::tabs::NotificationsTab {
                            stack: Notifications::new().timeout(Duration::ZERO).showing(|_: &View| {
                                LEVELS
                                    .map(|(level, name)| {
                                        Notification::new(level, text(&format!("theme-editor-notification-{name}")))
                                    })
                                    .to_vec()
                            }),
                            again: WidgetButton::new(|_: &View| ButtonOptions::new(text("theme-editor-again"))).on(
                                "click",
                                |_: &mut View, cx| {
                                    cx.close_notifications();
                                    cx.add("preview:tabs:notifications_tab:stack");
                                },
                            ),
                        }),
                    },
                ),
            })
            .theme(move |page: &View| draft_theme(&editor, &page.edited))
            .with_markup_id(),
        })
    }
}

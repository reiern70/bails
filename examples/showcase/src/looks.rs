//! The looks, `/looks`.

use antilia_widgets::menu::Design;
use antilia_widgets::{
    Aspect, Button as WidgetButton, ButtonOptions, ButtonSize, ButtonVariant, CollapsiblePanel, DatePicker, Dialog,
    DialogSize, DialogState, Dropdown, Icon, Look, LookExt, Menu, MenuItem, NotifyExt, Popover, PopoverOptions,
    PopoverPlacement, PopoverState, ProgressBar, Tabs, font_awesome,
};
use bails::form::Level;
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Lens, Page, PageContext, Result, Text,
    template,
};
use chrono::NaiveDate;
use frameworks::Frameworks;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

/// The parts of a sample. Each column has its own, and an event means those of the column it comes from, the nearest.
const MENU: Handle = Handle::new();
const DIALOG: Handle = Handle::new();
const POPOVER: Handle = Handle::new();
const OPEN_POPOVER: Handle = Handle::new();

#[template("looks.html")]
struct LooksView;

const FRUITS: [&str; 5] = ["apple", "banana", "cherry", "pear", "plum"];

/// The framework whose looks the page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Framework {
    #[default]
    Bootstrap,
    Daisyui,
}

impl Framework {
    pub fn name(self) -> &'static str {
        match self {
            Framework::Bootstrap => "bootstrap",
            Framework::Daisyui => "daisyui",
        }
    }

    fn named(name: &str) -> Option<Framework> {
        [Framework::Bootstrap, Framework::Daisyui]
            .into_iter()
            .find(|framework| framework.name() == name)
    }

    fn look(self) -> Look {
        match self {
            Framework::Bootstrap => Look::BOOTSTRAP,
            Framework::Daisyui => Look::DAISYUI,
        }
    }
}

/// The columns of samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Antilia,
    Framework,
    Mixed,
}

impl Column {
    fn name(self) -> &'static str {
        match self {
            Column::Antilia => "antilia",
            Column::Framework => "framework",
            Column::Mixed => "mixed",
        }
    }

    fn at(self) -> usize {
        self as usize
    }

    fn look(self, framework: Framework) -> Look {
        match self {
            Column::Antilia => Look::ANTILIA,
            Column::Framework => framework.look(),
            Column::Mixed => framework
                .look()
                .with(Aspect::Color, Look::ANTILIA)
                .with(Aspect::Size, Look::ANTILIA),
        }
    }
}

/// What a column's sample keeps.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub fruit: String,
    pub date: Option<NaiveDate>,
    pub expanded: bool,
    pub tab: String,
    /// The tabs closed.
    pub closed: Vec<String>,
    pub popover: PopoverState,
    pub dialog: DialogState,
    pub menu: String,
}

impl Default for Sample {
    fn default() -> Self {
        Sample {
            fruit: "pear".into(),
            date: NaiveDate::from_ymd_opt(2026, 10, 12),
            expanded: true,
            tab: String::new(),
            closed: Vec::new(),
            popover: PopoverState::default(),
            dialog: DialogState::default(),
            menu: "menu-home".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LooksDemo {
    pub frame: Frame,
    pub framework: Framework,
    pub samples: [Sample; 3],
}

impl Framed for LooksDemo {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The page's parameters.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LooksParams {
    /// The framework shown: `bootstrap` or `daisyui`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
}

/// A field of a column's sample.
struct InSample<T: 'static> {
    column: Column,
    get: fn(&Sample) -> &T,
    get_mut: fn(&mut Sample) -> &mut T,
}

impl<T: 'static> Lens<LooksDemo> for InSample<T> {
    type Target = T;

    fn get<'s>(&self, state: &'s LooksDemo) -> Option<&'s T> {
        Some((self.get)(&state.samples[self.column.at()]))
    }

    fn get_mut<'s>(&self, state: &'s mut LooksDemo) -> Option<&'s mut T> {
        Some((self.get_mut)(&mut state.samples[self.column.at()]))
    }
}

/// The looks' page.
pub struct LooksPage;

impl Page for LooksPage {
    type Params = LooksParams;
    type State = LooksDemo;

    async fn init(chosen: LooksParams, cx: &PageContext<'_>) -> Result<LooksDemo> {
        let mut frame = Frame::of(cx);
        let framework =
            chosen
                .framework
                .as_deref()
                .and_then(Framework::named)
                .unwrap_or(if frame.look.uses(Look::DAISYUI) {
                    Framework::Daisyui
                } else {
                    Framework::Bootstrap
                });
        frame.frameworks = Some(Frameworks::of(None, Some(&framework.look())));
        Ok(LooksDemo {
            frame,
            framework,
            ..LooksDemo::default()
        })
    }

    fn params(state: &LooksDemo) -> Option<LooksParams> {
        Some(LooksParams {
            framework: Some(state.framework.name().to_owned()),
        })
    }

    fn build(state: &LooksDemo) -> Box<dyn Component<LooksDemo>> {
        let current = |framework: Framework| move |state: &LooksDemo| (state.framework == framework).then_some("page");
        let named =
            |suffix: &'static str| move |state: &LooksDemo| Text::new(format!("{}{suffix}", state.framework.name()));
        Box::new(LooksView {
            layout: demo(state.frame.notifications, Demo::shown_by("looks.rs")),
            bootstrap_link: Container::empty().set_attribute("aria-current", current(Framework::Bootstrap)),
            daisyui_link: Container::empty().set_attribute("aria-current", current(Framework::Daisyui)),
            antilia: Container::new(looks_view::Antilia {
                sample: sample(Column::Antilia),
            })
            .look(|_: &LooksDemo| Look::ANTILIA)
            .theme(|state: &LooksDemo| state.frame.theme.clone()),
            framework: Container::new(looks_view::Framework {
                title: Label::new(named("")),
                help: Label::new(named("-help")),
                sample: sample(Column::Framework),
            })
            .look(|state: &LooksDemo| Column::Framework.look(state.framework))
            .theme(|state: &LooksDemo| state.frame.theme.clone()),
            mixed: Container::new(looks_view::Mixed {
                title: Label::new(named("-mixed")),
                help: Label::new(named("-mixed-help")),
                sample: sample(Column::Mixed),
            })
            .look(|state: &LooksDemo| Column::Mixed.look(state.framework))
            .theme(|state: &LooksDemo| state.frame.theme.clone()),
            native: Container::new(looks_view::Native {
                title: Label::new(named("-native")),
                help: Label::new(named("-native-help")),
                markup: native(state.framework),
            })
            .look(|state: &LooksDemo| state.framework.look())
            .theme(|state: &LooksDemo| state.frame.theme.clone()),
        })
    }
}

/// The framework's own markup.
fn native(framework: Framework) -> Box<dyn Component<LooksDemo>> {
    match framework {
        Framework::Bootstrap => Box::new(looks_view::Bootstrap {}),
        Framework::Daisyui => Box::new(looks_view::Daisyui {}),
    }
}

/// The components of a column, in its look.
fn sample(column: Column) -> Box<dyn Component<LooksDemo>> {
    let field =
        |get: fn(&Sample) -> &String, get_mut: fn(&mut Sample) -> &mut String| InSample { column, get, get_mut };
    let is_shown = |tab: &'static str| {
        move |state: &LooksDemo| !state.samples[column.at()].closed.iter().any(|closed| closed == tab)
    };
    Box::new(looks_view::Sample {
        primary: button(
            "primary",
            ButtonVariant::Primary,
            ButtonSize::Medium,
            Some(font_awesome::FLOPPY_DISK),
            false,
        ),
        secondary: button(
            "secondary",
            ButtonVariant::Secondary,
            ButtonSize::Medium,
            Some(font_awesome::ARROWS_ROTATE),
            false,
        ),
        ghost: button("ghost", ButtonVariant::Ghost, ButtonSize::Medium, None, false),
        danger: button(
            "danger",
            ButtonVariant::Danger,
            ButtonSize::Medium,
            Some(font_awesome::TRASH_CAN),
            false,
        ),
        small_save: button(
            "small-save",
            ButtonVariant::Primary,
            ButtonSize::Small,
            Some(font_awesome::FLOPPY_DISK),
            true,
        ),
        small_settings: button(
            "small-settings",
            ButtonVariant::Secondary,
            ButtonSize::Small,
            Some(font_awesome::GEAR),
            true,
        ),
        small_delete: button(
            "small-delete",
            ButtonVariant::Danger,
            ButtonSize::Small,
            Some(font_awesome::TRASH_CAN),
            true,
        ),
        form: Form::new(looks_view::sample::Form {
            fruit: Dropdown::new(
                field(|sample| &sample.fruit, |sample| &mut sample.fruit),
                |_: &LooksDemo| FRUITS.map(str::to_owned).to_vec(),
            )
            .renderer((
                |fruit: &String| fruit.clone(),
                |fruit: &String| text(&format!("looks-fruit-{fruit}")),
            ))
            .required(),
            date: DatePicker::new(InSample {
                column,
                get: |sample| &sample.date,
                get_mut: |sample| &mut sample.date,
            }),
        }),
        progress: ProgressBar::of(|_: &LooksDemo| Some(62.0)),
        collapsible: CollapsiblePanel::new(
            InSample {
                column,
                get: |sample| &sample.expanded,
                get_mut: |sample| &mut sample.expanded,
            },
            |_: &LooksDemo| text("looks-collapsible"),
        )
        .remember(),
        tabs: Tabs::new(
            format!("{}_tab", column.name()),
            field(|sample| &sample.tab, |sample| &mut sample.tab),
        )
        .label("tabs")
        .closing(
            |_: &LooksDemo, tab| tab != "general",
            move |state: &mut LooksDemo, _, closing| {
                let sample = &mut state.samples[column.at()];
                if ["notes", "history"].contains(&closing.tab) && !sample.closed.iter().any(|tab| tab == closing.tab) {
                    sample.closed.push(closing.tab.to_owned());
                }
            },
        )
        .with_children(looks_view::sample::Tabs {
            general: Container::empty(),
            notes: Container::empty().visible_when(is_shown("notes")),
            history: Container::empty().visible_when(is_shown("history")),
        }),
        menu: Menu::new()
            .design(Design::Pills)
            .items([
                chosen(column, "menu-home").icon(font_awesome::HOUSE),
                MenuItem::submenu(
                    "menu-products",
                    [
                        chosen(column, "menu-laptops").icon(font_awesome::LAPTOP),
                        MenuItem::separator(),
                        chosen(column, "menu-phones").icon(font_awesome::MOBILE_SCREEN),
                    ],
                ),
                chosen(column, "menu-about"),
            ])
            .handle(MENU),
        open_dialog: WidgetButton::new(|_: &LooksDemo| ButtonOptions::new(text("looks-dialog-open"))).on(
            "click",
            move |state: &mut LooksDemo, cx| {
                state.samples[column.at()].dialog.open(cx, &DIALOG);
            },
        ),
        open_popover: WidgetButton::new(|_: &LooksDemo| ButtonOptions::new(text("looks-popover-open")))
            .handle(OPEN_POPOVER)
            .on("click", move |state: &mut LooksDemo, cx| {
                state.samples[column.at()].popover.open(cx, &POPOVER, &OPEN_POPOVER);
            }),
        popover: Popover::new(
            InSample {
                column,
                get: |sample| &sample.popover,
                get_mut: |sample| &mut sample.popover,
            },
            |_: &LooksDemo| {
                PopoverOptions::new()
                    .title(text("looks-popover-title"))
                    .text(text("looks-popover-body"))
                    .placement(PopoverPlacement::TopCenter)
                    .max_width("16rem")
            },
        )
        .handle(POPOVER),
        dialog: Dialog::new(InSample {
            column,
            get: |sample| &sample.dialog,
            get_mut: |sample| &mut sample.dialog,
        })
        .size(DialogSize::Small)
        .handle(DIALOG),
    })
}

/// An item of the sample's menu, which the server marks as current when it is chosen, redrawing the menu alone.
fn chosen(column: Column, key: &'static str) -> MenuItem<LooksDemo> {
    MenuItem::event(key, move |state: &mut LooksDemo, cx: &mut EventContext<'_>| {
        key.clone_into(&mut state.samples[column.at()].menu);
        cx.add(&MENU);
    })
    .current_when(move |state: &LooksDemo| state.samples[column.at()].menu == key)
}

/// A button that tells it was clicked.
fn button(
    key: &'static str,
    variant: ButtonVariant,
    size: ButtonSize,
    icon: Option<Icon>,
    icon_only: bool,
) -> impl Component<LooksDemo> {
    WidgetButton::new(move |_: &LooksDemo| {
        let mut options = ButtonOptions::new(text(&format!("looks-button-{key}")))
            .variant(variant)
            .size(size);
        if let Some(icon) = icon {
            options = options.icon(icon);
        }
        if icon_only {
            options = options.icon_only();
        }
        options
    })
    .on("click", move |_: &mut LooksDemo, cx| {
        let button = text(&format!("looks-button-{key}"));
        cx.notify(
            Level::Info,
            text_with("looks-clicked", &Args::new().with("button", button)),
        );
    })
}

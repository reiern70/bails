//! The modal dialog, `/modal-dialog`.

use antilia_widgets::{
    Button as WidgetButton, ButtonOptions, ButtonSize, ButtonVariant, Dialog, DialogSize, DialogState, Dropdown, Icon,
    font_awesome,
};
use bails::form::{LabelPosition, Level, Pattern, ValidationError};
use bails::session::SessionGuard;
use bails::{
    Args, Button, CheckBox, Component, ComponentExt, ComponentPath, Container, EventContext, FeedbackPanel, Form,
    Handle, Label, ListView, Page, PageContext, RadioChoice, Result, Text, TextField, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::frame::{Frame, Framed, NOTIFICATIONS, demo, text, text_with};

const TEAM: Handle = Handle::new();
const FEEDBACK: Handle = Handle::new();
const MEMBER_DIALOG: Handle = Handle::new();
const DELETE_DIALOG: Handle = Handle::new();
const WIDTH_FIELD: Handle = Handle::new();
const DIALOG_1: Handle = Handle::new();
const MEMBER_FORM: Handle = Handle::new();
const DIALOG_2: Handle = Handle::new();
const DIALOG_3: Handle = Handle::new();

#[template("modal_dialog.html")]
struct ModalDialogView;

const ROLES: [&str; 4] = ["developer", "designer", "tester", "manager"];

const MAX_LENGTH: usize = 80;

const MAX_MEMBERS: usize = 50;

const SIZES: [&str; 4] = ["fit", "small", "medium", "large"];

const WIDTH: &str = r"\d+(\.\d+)?(em|rem|px|%|vw|ch)";

const DEEPEST: u8 = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub role: String,
}

impl Member {
    fn new(id: u64, name: &str, email: &str, role: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            email: email.to_owned(),
            role: role.to_owned(),
        }
    }
}

/// The team of a session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    members: Vec<Member>,
    last_id: u64,
}

impl Default for Team {
    fn default() -> Self {
        let members = vec![
            Member::new(1, "Ada Lovelace", "ada@example.com", "developer"),
            Member::new(2, "Grace Hopper", "grace@example.com", "manager"),
            Member::new(3, "Alan Turing", "alan@example.com", "tester"),
            Member::new(4, "Hedy Lamarr", "hedy@example.com", "designer"),
        ];
        Self { members, last_id: 4 }
    }
}

impl Team {
    /// The team the session `kept` holds.
    fn of(kept: Result<SessionGuard<'_, Kept>>) -> Self {
        kept.ok().and_then(|kept| kept.team.clone()).unwrap_or_default()
    }

    /// Changes the team of the session; whether `change` did.
    fn change(cx: &mut EventContext<'_>, change: impl FnOnce(&mut Self) -> bool) -> bool {
        cx.session::<Kept>()
            .is_ok_and(|mut kept| change(kept.team.get_or_insert_default()))
    }

    fn find(self, id: u64) -> Option<Member> {
        self.members.into_iter().find(|member| member.id == id)
    }

    /// Adds `member` with an id of its own, unless the team is full.
    fn add(&mut self, member: Member) -> bool {
        if self.members.len() >= MAX_MEMBERS {
            return false;
        }
        self.last_id += 1;
        self.members.push(Member {
            id: self.last_id,
            ..member
        });
        true
    }

    /// Writes `member` over the one of its id, unless that was deleted.
    fn update(&mut self, member: Member) -> bool {
        let held = self.members.iter_mut().find(|held| held.id == member.id);
        held.map(|held| *held = member).is_some()
    }

    fn delete(&mut self, id: u64) -> bool {
        let before = self.members.len();
        self.members.retain(|member| member.id != id);
        self.members.len() < before
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Options {
    pub close_on_escape: bool,
    pub close_button: bool,
    pub close_on_click: bool,
    pub draggable: bool,
    pub foldable: bool,
    pub size: String,
    pub width: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            close_on_escape: true,
            close_button: true,
            close_on_click: false,
            draggable: true,
            foldable: true,
            size: SIZES[2].to_owned(),
            width: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Staff {
    pub frame: Frame,
    /// The team as the page last showed it: another page of the session may have changed it since.
    pub members: Vec<Member>,
    pub draft: Member,
    /// The name of the member edited, as it was when the dialog opened.
    pub editing: String,
    pub member_dialog: DialogState,
    pub deleting: Member,
    pub delete_dialog: DialogState,
    pub options: Options,
    pub dialog_1: DialogState,
    pub dialog_2: DialogState,
    pub dialog_3: DialogState,
}

impl Framed for Staff {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Staff {
    fn member(&self, id: u64) -> Option<&Member> {
        self.members.iter().find(|member| member.id == id)
    }

    fn name_of(&self, id: u64) -> String {
        self.member(id).map(|member| member.name.clone()).unwrap_or_default()
    }

    fn role_of(&self, id: u64) -> String {
        self.member(id)
            .map(|member| text(&format!("role-{}", member.role)))
            .unwrap_or_default()
    }

    /// Shows the team as the session has it now.
    fn show_team(&mut self, cx: &mut EventContext<'_>) {
        self.members = Team::of(cx.session()).members;
        cx.add(&TEAM);
        cx.add(&NOTIFICATIONS);
    }

    fn gone(&mut self, cx: &mut EventContext<'_>) {
        cx.message_for(ComponentPath::root(), Level::Warning, text("team-gone"));
        self.show_team(cx);
    }

    fn save(&mut self, cx: &mut EventContext<'_>) {
        let mut draft = self.draft.clone();
        draft.name = draft.name.trim().to_owned();
        draft.email = draft.email.trim().to_owned();
        let name = draft.name.clone();
        let key = if draft.id == 0 {
            if !Team::change(cx, |team| team.add(draft)) {
                cx.error(text_with("team-full", &Args::new().with("max", MAX_MEMBERS)));
                cx.add(&FEEDBACK);
                return;
            }
            "team-added"
        } else if Team::change(cx, |team| team.update(draft)) {
            "team-saved"
        } else {
            self.member_dialog.close(cx, &MEMBER_DIALOG);
            self.gone(cx);
            return;
        };
        self.member_dialog.close(cx, &MEMBER_DIALOG);
        cx.message_for(
            ComponentPath::root(),
            Level::Info,
            text_with(key, &Args::new().with("name", name)),
        );
        self.show_team(cx);
    }

    fn delete(&mut self, cx: &mut EventContext<'_>) {
        self.delete_dialog.close(cx, &DELETE_DIALOG);
        let id = self.deleting.id;
        if Team::change(cx, |team| team.delete(id)) {
            cx.info(text_with(
                "team-deleted",
                &Args::new().with("name", self.deleting.name.clone()),
            ));
            self.show_team(cx);
        } else {
            self.gone(cx);
        }
    }
}

/// The modal dialog's page.
pub struct ModalDialogPage;

impl Page for ModalDialogPage {
    type Params = ();
    type State = Staff;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Staff> {
        Ok(Staff {
            frame: Frame::of(cx),
            members: Team::of(cx.session()).members,
            ..Staff::default()
        })
    }

    fn build(staff: &Staff) -> Box<dyn Component<Staff>> {
        let options = &staff.options;
        Box::new(ModalDialogView {
            layout: demo(staff.frame.notifications, Demo::shown_by("modal_dialog.rs")),
            add: button("team-add", font_awesome::USER_PLUS, ButtonVariant::Primary).on(
                "click",
                |staff: &mut Staff, cx| {
                    staff.draft = Member {
                        role: ROLES[0].to_owned(),
                        ..Member::default()
                    };
                    staff.member_dialog.open(cx, &MEMBER_DIALOG);
                },
            ),
            team: Container::new(modal_dialog_view::Team {
                members: ListView::new(
                    |staff: &Staff| staff.members.iter().map(|member| member.id).collect::<Vec<_>>(),
                    |id: u64| modal_dialog_view::team::Members {
                        name: Label::new(move |staff: &Staff| staff.name_of(id)),
                        email: Label::new(move |staff: &Staff| {
                            staff.member(id).map(|member| member.email.clone()).unwrap_or_default()
                        }),
                        role: Label::new(move |staff: &Staff| staff.role_of(id)),
                        edit: button("team-edit", font_awesome::PEN, ButtonVariant::Secondary)
                            .on("click", move |staff: &mut Staff, cx| {
                                match Team::of(cx.session()).find(id) {
                                    Some(member) => {
                                        staff.editing.clone_from(&member.name);
                                        staff.draft = member;
                                        staff.member_dialog.open(cx, &MEMBER_DIALOG);
                                    }
                                    None => staff.gone(cx),
                                }
                            })
                            .set_attribute("aria-label", move |staff: &Staff| {
                                format!("{} {}", text("team-edit"), staff.name_of(id))
                            }),
                        delete: button("team-delete", font_awesome::TRASH_CAN, ButtonVariant::Secondary)
                            .on("click", move |staff: &mut Staff, cx| {
                                match Team::of(cx.session()).find(id) {
                                    Some(member) => {
                                        staff.deleting = member;
                                        staff.delete_dialog.open(cx, &DELETE_DIALOG);
                                    }
                                    None => staff.gone(cx),
                                }
                            })
                            .set_attribute("aria-label", move |staff: &Staff| {
                                format!("{} {}", text("team-delete"), staff.name_of(id))
                            }),
                    },
                ),
                empty: Container::empty().visible_when(|staff: &Staff| staff.members.is_empty()),
            })
            .handle(TEAM),
            options: Form::new(modal_dialog_view::Options {
                close_on_escape: CheckBox::new(bails::lens!(Staff => options.close_on_escape))
                    .on_update("change", kept),
                close_button: CheckBox::new(bails::lens!(Staff => options.close_button)).on_update("change", kept),
                close_on_click: CheckBox::new(bails::lens!(Staff => options.close_on_click)).on_update("change", kept),
                draggable: CheckBox::new(bails::lens!(Staff => options.draggable)).on_update("change", kept),
                foldable: CheckBox::new(bails::lens!(Staff => options.foldable)).on_update("change", kept),
                size: RadioChoice::new(bails::lens!(Staff => options.size), |_: &Staff| {
                    SIZES.map(str::to_owned).to_vec()
                })
                .renderer((
                    |size: &String| size.clone(),
                    |size: &String| text(&format!("options-size-{size}")),
                ))
                .label_position(LabelPosition::WrapAfter)
                .required()
                .on_update("change", kept),
                width: TextField::new(bails::lens!(Staff => options.width))
                    .max_length(20)
                    .validator(Pattern::new(WIDTH).expect("the width's pattern is a regular expression"))
                    .on_update("change", kept)
                    .on_update_error(|_: &mut Staff, cx| {
                        cx.add(&WIDTH_FIELD);
                        cx.add(&NOTIFICATIONS);
                    })
                    .handle(WIDTH_FIELD),
                open: WidgetButton::new(|_: &Staff| {
                    ButtonOptions::new(text("options-open"))
                        .icon(font_awesome::WINDOW_RESTORE)
                        .variant(ButtonVariant::Primary)
                })
                .on("click", |staff: &mut Staff, cx| staff.dialog_1.open(cx, &DIALOG_1)),
            }),
            member_dialog: Dialog::new(bails::lens!(Staff => member_dialog))
                .size(DialogSize::Medium)
                .close_on_click(true)
                .confirm_discard()
                .discard_message(|_: &Staff| text("team-discard"))
                .labelled_by("member-dialog-title")
                .with_children(modal_dialog_view::MemberDialog {
                    member_title: Label::new(|staff: &Staff| {
                        if staff.draft.id == 0 {
                            text("team-new")
                        } else {
                            text_with("team-edit-title", &Args::new().with("name", staff.editing.clone()))
                        }
                    }),
                    member_form: Form::new(modal_dialog_view::member_dialog::MemberForm {
                        name: TextField::new(bails::lens!(Staff => draft.name))
                            .max_length(MAX_LENGTH)
                            .required()
                            .set_attribute("placeholder", |_: &Staff| text("team-name")),
                        email: TextField::new(bails::lens!(Staff => draft.email))
                            .max_length(MAX_LENGTH)
                            .required()
                            .validator(|email: &String| an_email(email))
                            .set_attribute("placeholder", |_: &Staff| text("team-email")),
                        role: Dropdown::new(bails::lens!(Staff => draft.role), |_: &Staff| {
                            ROLES.map(str::to_owned).to_vec()
                        })
                        .renderer((
                            |role: &String| role.clone(),
                            |role: &String| text(&format!("role-{role}")),
                        ))
                        .required(),
                        cancel: button("team-cancel", font_awesome::XMARK, ButtonVariant::Secondary),
                        save: Button::new(|staff: &mut Staff, cx| staff.save(cx)),
                        feedback: FeedbackPanel::within_parent().handle(FEEDBACK),
                    })
                    .on_error(|_: &mut Staff, cx| cx.add(&MEMBER_FORM))
                    .handle(MEMBER_FORM),
                })
                .handle(MEMBER_DIALOG),
            delete_dialog: Dialog::new(bails::lens!(Staff => delete_dialog))
                .size(DialogSize::Small)
                .labelled_by("delete-dialog-title")
                .with_children(modal_dialog_view::DeleteDialog {
                    question: Label::new(|staff: &Staff| {
                        text_with(
                            "team-delete-question",
                            &Args::new().with("name", staff.deleting.name.clone()),
                        )
                    }),
                    cancel: button("team-cancel", font_awesome::XMARK, ButtonVariant::Secondary),
                    confirm: button("team-delete", font_awesome::TRASH_CAN, ButtonVariant::Danger)
                        .on("click", |staff: &mut Staff, cx| staff.delete(cx)),
                })
                .handle(DELETE_DIALOG),
            dialog_1: chosen(Dialog::new(bails::lens!(Staff => dialog_1)), options, 1)
                .with_children(modal_dialog_view::Dialog1 {
                    title: title(1),
                    cross: cross(),
                    text: Label::new(|_: &Staff| Text::new("dialog-text")),
                    close: button("dialog-close", font_awesome::XMARK, ButtonVariant::Secondary),
                    nested: button("dialog-nested", font_awesome::LAYER_GROUP, ButtonVariant::Secondary)
                        .on("click", |staff: &mut Staff, cx| staff.dialog_2.open(cx, &DIALOG_2)),
                    ok: button("dialog-ok", font_awesome::CHECK, ButtonVariant::Primary)
                        .on("click", |staff: &mut Staff, cx| staff.dialog_1.close(cx, &DIALOG_1)),
                    dialog_2: chosen(Dialog::new(bails::lens!(Staff => dialog_2)), options, 2)
                        .with_children(modal_dialog_view::dialog_1::Dialog2 {
                            title: title(2),
                            cross: cross(),
                            text: Label::new(|_: &Staff| Text::new("dialog-text")),
                            close: button("dialog-close", font_awesome::XMARK, ButtonVariant::Secondary),
                            nested: button("dialog-nested", font_awesome::LAYER_GROUP, ButtonVariant::Secondary).on(
                                "click",
                                |staff: &mut Staff, cx| {
                                    staff.dialog_3.open(cx, &DIALOG_3);
                                },
                            ),
                            ok: button("dialog-ok", font_awesome::CHECK, ButtonVariant::Primary)
                                .on("click", |staff: &mut Staff, cx| staff.dialog_2.close(cx, &DIALOG_2)),
                            dialog_3: chosen(Dialog::new(bails::lens!(Staff => dialog_3)), options, DEEPEST)
                                .with_children(modal_dialog_view::dialog_1::dialog_2::Dialog3 {
                                    title: title(DEEPEST),
                                    cross: cross(),
                                    text: Label::new(|_: &Staff| Text::new("dialog-deepest")),
                                    close: button("dialog-close", font_awesome::XMARK, ButtonVariant::Secondary),
                                    ok: button("dialog-ok", font_awesome::CHECK, ButtonVariant::Primary).on(
                                        "click",
                                        |staff: &mut Staff, cx| {
                                            staff.dialog_3.close(cx, &DIALOG_3);
                                        },
                                    ),
                                })
                                .handle(DIALOG_3),
                        })
                        .handle(DIALOG_2),
                })
                .handle(DIALOG_1),
        })
    }
}

/// Kept in the options for the next dialog; nothing to draw again.
fn kept(_staff: &mut Staff, _cx: &mut EventContext<'_>) {}

/// A small button of an icon and the text `key`.
fn button(key: &'static str, icon: Icon, variant: ButtonVariant) -> impl Component<Staff> {
    WidgetButton::new(move |_: &Staff| {
        ButtonOptions::new(text(key))
            .icon(icon)
            .variant(variant)
            .size(ButtonSize::Small)
    })
}

fn an_email(email: &str) -> std::result::Result<(), ValidationError> {
    let email = email.trim();
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && !domain.contains('@')
            && domain
                .split_once('.')
                .is_some_and(|(host, top)| !host.is_empty() && !top.is_empty())
            && !email.contains(char::is_whitespace)
    });
    if valid {
        Ok(())
    } else {
        Err(ValidationError::new("not-an-email"))
    }
}

fn chosen<S, L, C>(dialog: Dialog<S, L, C>, options: &Options, level: u8) -> Dialog<S, L, C> {
    let dialog = dialog
        .close_on_escape(options.close_on_escape)
        .close_on_click(options.close_on_click)
        .draggable(options.draggable)
        .foldable(options.foldable)
        .labelled_by(format!("dialog-{level}-title"));
    let dialog = match options.size.as_str() {
        "small" => dialog.size(DialogSize::Small),
        "medium" => dialog.size(DialogSize::Medium),
        "large" => dialog.size(DialogSize::Large),
        _ => dialog,
    };
    match &options.width {
        Some(width) => dialog.width(width.clone()),
        None => dialog,
    }
}

fn title(level: u8) -> impl Component<Staff> {
    Label::new(move |_: &Staff| text_with("dialog-title", &Args::new().with("level", level)))
}

fn cross() -> impl Component<Staff> {
    Container::empty().visible_when(|staff: &Staff| staff.options.close_button)
}

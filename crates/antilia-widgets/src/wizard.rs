//! The wizard (#65): a form that leads the user through its steps, one at a time, each with its title and its fields,
//! as Advanced Widgets' `Wizard` does, drawn with its look (`wizard.css`).
//!
//! # Steps
//!
//! The steps are the children of the wizard's element in the template, each a step, in their order: its `bails:id` is
//! the step's key, and its element holds the step's fields and any other components. The wizard writes its form around
//! the step shown: the trail of the steps visited, the title, the messages of the form ([`FeedbackPanel`]), the step and
//! the buttons, as Advanced Widgets' (#1207).
//!
//! ```html
//! <div bails:id="wizard">
//!   <div bails:id="account"><input type="text" bails:id="email"></div>
//!   <div bails:id="address"><input type="text" bails:id="street"></div>
//!   <div bails:id="confirm"><span bails:id="summary"></span></div>
//! </div>
//! ```
//!
//! A step's title is the text of its key (#11), looked up as the wizard's texts are: `account = Your account` in the
//! application's texts, or `wizard-account = Your account` in the bundle of the page's template. The buttons' texts are
//! `antilia-wizard-cancel`, `antilia-wizard-first`, `antilia-wizard-previous` and so on. A step whose component is hidden
//! ([`ComponentExt::visible_when`]) is skipped: so steps are conditional, on what the steps before took.
//!
//! [`ComponentExt::visible_when`]: bails::ComponentExt::visible_when
//!
//! # The buttons
//!
//! - **Next** submits the step shown: its fields convert, check and write their input into the state, as any form's
//!   (#9), then the step's own [validators](Wizard::validator) check the state; when all pass, the next step shows.
//!   The fields of the other steps are not read, nor checked.
//! - **Previous** shows the step before, without reading or checking the step shown: the input the user typed in it is
//!   kept in the wizard's state, as it was typed, and shown again when the user comes back to the step; a password, and
//!   input longer than its field takes, is not kept.
//! - **Finish**, on the last step in place of Next, submits it as Next does, checks the state with the validators of
//!   every step shown, and runs the wizard's [handler](Wizard::on_finish).
//! - A step says which buttons it shows and enables with [`Wizard::show_when`] and [`Wizard::enable_when`]: Finish shown
//!   before the last step checks the state with the validators of the steps up to the one shown.
//! - **Cancel**, a ghost button, starts again and runs [`Wizard::on_cancel`]; **First**, as Previous to the first step;
//!   **Last**, as Next to the last step; and the step's own ([`Wizard::button`]). [`Wizard::buttons`] picks fewer,
//!   [`Wizard::plain`] shows Previous, Next and Finish alone, where they have something to do.
//!
//! The key Enter in a field presses Next, or Finish where Next is not shown or not enabled. The Ajax answer of each
//! button updates the wizard and puts the focus on the title of the step it shows; when the form refuses the input, it
//! updates the wizard with the messages and the input refused (#63). Without JavaScript the browser loads the page's
//! new version.
//!
//! # The state
//!
//! The wizard keeps the step shown, and the input of the steps the user went back from, in a [`WizardState`] in the
//! page state, which it reaches through a lens; so a page loaded again shows the same step, with the same input. The
//! fields write their values where their own lenses point, as in any form.
//!
//! ```
//! use bails::form::ValidationError;
//! use bails::{Component, Container, Label, Page, PageContext, Result, TextField, lens};
//! use antilia_widgets::Wizard;
//! use antilia_widgets::wizard::WizardState;
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Signup {
//!     wizard: WizardState,
//!     email: String,
//!     street: String,
//!     done: bool,
//! }
//!
//! // <div bails:id="wizard">
//! //   <div bails:id="account"><input type="text" bails:id="email"></div>
//! //   <div bails:id="address"><input type="text" bails:id="street"></div>
//! //   <div bails:id="confirm"><span bails:id="summary"></span></div>
//! // </div>
//! # #[bails::template("tests/templates/wizard_doc.html")]
//! # struct SignupView;
//!
//! struct SignupPage;
//!
//! impl Page for SignupPage {
//!     type Params = ();
//!     type State = Signup;
//!
//!     async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Signup> {
//!         Ok(Signup::default())
//!     }
//!
//!     fn build(_signup: &Signup) -> Box<dyn Component<Signup>> {
//!         Box::new(SignupView {
//!             wizard: Wizard::new(lens!(Signup => wizard))
//!                 .validator("account", |signup: &Signup| {
//!                     if signup.email.contains('@') {
//!                         Ok(())
//!                     } else {
//!                         Err(ValidationError::new("not-an-email").at("email"))
//!                     }
//!                 })
//!                 .on_finish(|signup: &mut Signup, _cx| signup.done = true)
//!                 .with_children(signup_view::Wizard {
//!                     account: Container::new(signup_view::wizard::Account {
//!                         email: TextField::new(lens!(Signup => email)).required(),
//!                     }),
//!                     address: Container::new(signup_view::wizard::Address {
//!                         street: TextField::new(lens!(Signup => street)).required(),
//!                     }),
//!                     confirm: Container::new(signup_view::wizard::Confirm {
//!                         summary: Label::new(|signup: &Signup| format!("{}, {}", signup.email, signup.street)),
//!                     }),
//!                 }),
//!         })
//!     }
//! }
//! ```
//!
//! # Paths
//!
//! The wizard's form is its child `form`, and the step shown sits in its child `body`: the field `email` of the step
//! `account` of the wizard `wizard` is at `wizard:form:body:account:email`, and the browser sends it as
//! `body:account:email`. A validator of a step names its field from the step, `.at("email")`. The texts of a step's
//! components are looked up from the step in the bundle of the page's template: the label of the field `email`, which
//! its messages name, is `account-email-label = Your email`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use bails::form::{
    FeedbackPanel, FormHandler, FormPart, Submitter, ValidationError, Validator, validate_changing, validate_within,
};
use bails::{
    Announcement, Args, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Event, EventContext,
    Form, Head, Lens, Link, Markup, Model, PageContext, RenderContext, Result, Template, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::button::ButtonVariant;
use crate::icon::Icon;
use crate::look::{self, Look, Part, WidgetLook};
use crate::shared::{unknown_name, visible, warn_unknown};

/// The id of the wizard's form, its child.
const FORM: &str = "form";

/// The id of the element of the step shown, the form's child.
const BODY: &str = "body";

/// The id of the step's title, the form's child.
const TITLE: &str = "title";

/// The id of the step's own buttons, the form's child.
const OWN: &str = "own";

/// The id of a crumb of the trail, the trail's child.
const CRUMB: &str = "crumb";

/// The id of a crumb's link, its child.
const LINK: &str = "link";

#[bails::template("wizard.html")]
struct WizardView;

/// The markup of the wizard's form, its buttons at `position`, in the parts of a dialog or not.
fn form_markup(position: ButtonsPosition, dialog: bool) -> &'static Markup {
    let id = match (position, dialog) {
        (ButtonsPosition::Bottom, false) => FORM,
        (ButtonsPosition::Top, false) => "form_top",
        (ButtonsPosition::Bottom, true) => "form_dialog",
        (ButtonsPosition::Top, true) => "form_dialog_top",
    };
    WizardView::<(), (), (), ()>::markup()
        .find(id)
        .expect("wizard.html has the form")
}

/// The `id` of the title of the wizard at path `wizard`, which names the [`Dialog`](crate::Dialog) it is in
/// ([`Wizard::in_dialog`]): `Dialog::labelled_by(title_id("edit:wizard"))`.
pub fn title_id(wizard: &str) -> String {
    let sep = ComponentPath::SEPARATOR;
    format!("{}{wizard}{sep}{FORM}{sep}{TITLE}", ComponentPath::MARKUP_ID_PREFIX)
}

/// What the wizard keeps in the page state: the step shown, and the input of the steps the user went back from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardState {
    /// The key of the step shown; the first step's when it names none shown.
    pub step: String,
    /// The input the user typed in the steps they went back from, as the browser sent it, by the names of their
    /// fields (`body:account:email`), shown again when they come back; the input of a step leaves when it is submitted.
    pub kept: BTreeMap<String, Vec<String>>,
}

impl WizardState {
    /// The state of a wizard at its first step, without input kept: what a wizard starts again from.
    pub fn new() -> Self {
        Self::default()
    }
}

/// A button of the wizard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WizardButton {
    /// Starts again, without reading the step shown.
    Cancel,
    /// Goes back to the first step, as Previous does.
    First,
    /// Goes back to the step before.
    Previous,
    /// Submits the step shown and goes to the next one.
    Next,
    /// Submits the step shown and goes to the last one.
    Last,
    /// Submits the step shown and finishes.
    Finish,
}

impl WizardButton {
    /// Every button, in their order: Advanced Widgets' `IWizardButtonFactory.defaults()`.
    pub const ALL: [WizardButton; 6] = [
        WizardButton::Cancel,
        WizardButton::First,
        WizardButton::Previous,
        WizardButton::Next,
        WizardButton::Last,
        WizardButton::Finish,
    ];

    /// The button's id in the form, the name the browser sends.
    fn id(self) -> &'static str {
        match self {
            WizardButton::Cancel => "cancel",
            WizardButton::First => "first",
            WizardButton::Previous => "previous",
            WizardButton::Next => "next",
            WizardButton::Last => "last",
            WizardButton::Finish => "finish",
        }
    }

    #[cfg(feature = "font-awesome")]
    fn icon(self) -> Option<Icon> {
        use crate::font_awesome;
        Some(match self {
            WizardButton::Cancel => font_awesome::XMARK,
            WizardButton::First => font_awesome::ANGLES_LEFT,
            WizardButton::Previous => font_awesome::ANGLE_LEFT,
            WizardButton::Next => font_awesome::ANGLE_RIGHT,
            WizardButton::Last => font_awesome::ANGLES_RIGHT,
            WizardButton::Finish => font_awesome::CHECK,
        })
    }

    #[cfg(not(feature = "font-awesome"))]
    fn icon(self) -> Option<Icon> {
        None
    }

    /// Whether the form reads and checks the step shown before the button acts.
    fn validates(self) -> bool {
        matches!(self, WizardButton::Next | WizardButton::Last | WizardButton::Finish)
    }
}

/// Where the wizard's buttons are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonsPosition {
    /// Between the header and the body.
    Top,
    /// Below the body.
    #[default]
    Bottom,
}

/// Where the wizard's trail of the steps visited is, which goes back to them; never on the first step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrailPosition {
    /// Nowhere.
    None,
    /// Above the step's title, as Advanced Widgets has it.
    #[default]
    AboveTitle,
    /// In place of the step's title, which only screen readers read then.
    InTitle,
    /// Below the step's title.
    BelowTitle,
}

/// A handler of the wizard.
type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// A handler of the change of step, given the keys of the step shown before and of the one shown now.
type StepHandler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>, &str, &str) + Send + Sync>;

/// A button of a step's own, among the wizard's: see [`Wizard::button`].
pub struct OwnButton<S> {
    key: &'static str,
    icon: Option<Icon>,
    validates: bool,
    /// The paths, from the step, of the fields taken before the handler runs, when the button keeps the input.
    kept: Option<Vec<String>>,
    handler: Handler<S>,
}

impl<S> OwnButton<S> {
    /// A button whose id and text are `key`, which runs `handler` without reading the step shown; the step shows anew
    /// from the state then, without what the user typed; with [`keep_input`](Self::keep_input), it keeps it.
    pub fn new(key: &'static str, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        Self {
            key,
            icon: None,
            validates: false,
            kept: None,
            handler: Box::new(handler),
        }
    }

    /// The same button, with `icon` before its text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The same button, which submits the step shown as Next does before its handler runs.
    pub fn validating(mut self) -> Self {
        self.validates = true;
        self.kept = None;
        self
    }

    /// The same button, which keeps the input of the step shown (#1527), as
    /// [`Button::keep_input`](bails::Button::keep_input): «Add a line» in a step half filled. Nothing is checked or
    /// written to the state, the handler runs, and the step shows again what the user typed, the focus where it was;
    /// when the handler changes the step, the input of the one left is kept, as with Previous.
    ///
    /// [`EventContext::input`] and [`EventContext::clear_input`] look a field up from the step: `cx.input("email")`.
    pub fn keep_input(mut self) -> Self {
        self.validates = false;
        self.kept.get_or_insert_default();
        self
    }

    /// The same button, which [keeps the input](Self::keep_input), but takes the field at `path`, from the step, into the
    /// state before its handler runs, as [`Button::take_input`](bails::Button::take_input): the code an address is
    /// looked up by. For several fields, called for each. When one is refused, the step shows its error message, nothing
    /// is taken and the handler does not run.
    ///
    /// ```
    /// use antilia_widgets::wizard::OwnButton;
    ///
    /// # struct Address { zip: String, city: String }
    /// let look_up = OwnButton::new("look-up", |address: &mut Address, cx| {
    ///     address.city = format!("The city of {}", address.zip);
    ///     cx.clear_input("city");
    /// })
    /// .take_input("zip");
    /// ```
    pub fn take_input(mut self, path: impl Into<String>) -> Self {
        self.validates = false;
        self.kept.get_or_insert_default().push(path.into());
        self
    }
}

/// The wizard of Advanced Widgets: see the [module](self).
pub struct Wizard<S, C = ()> {
    state: Box<dyn Lens<S, Target = WizardState>>,
    validators: Vec<(Cow<'static, str>, Box<dyn Validator<S>>)>,
    on_finish: Option<Handler<S>>,
    on_cancel: Option<Handler<S>>,
    on_step_changed: Option<StepHandler<S>>,
    buttons: Option<Vec<WizardButton>>,
    position: ButtonsPosition,
    trail: TrailPosition,
    title_level: u8,
    dialog: bool,
    title_args: Option<TitleArgs<S>>,
    variants: Vec<(WizardButton, ButtonVariant)>,
    shown_when: Vec<Rule<S>>,
    enabled_when: Vec<Rule<S>>,
    own: Vec<(Cow<'static, str>, OwnButton<S>)>,
    look: WidgetLook<S>,
    children: C,
}

type TitleArgs<S> = Box<dyn Fn(&S) -> Args + Send + Sync>;

type Condition<S> = Box<dyn Fn(&S) -> bool + Send + Sync>;

/// What a step says of a button of the wizard.
struct Rule<S> {
    step: Cow<'static, str>,
    button: WizardButton,
    holds: Condition<S>,
}

/// Whether every one of `rules` about `button` on step `step` holds; `None` without any.
fn ruled<S>(rules: &[Rule<S>], step: &str, button: WizardButton, state: &S) -> Option<bool> {
    let mut about = rules
        .iter()
        .filter(|rule| rule.step == step && rule.button == button)
        .peekable();
    about.peek()?;
    Some(about.all(|rule| (rule.holds)(state)))
}

impl<S> Wizard<S> {
    /// A wizard that keeps its step, and the input it keeps, where `state` points in the page state.
    pub fn new(state: impl Lens<S, Target = WizardState> + 'static) -> Self {
        Self {
            state: Box::new(state),
            validators: Vec::new(),
            on_finish: None,
            on_cancel: None,
            on_step_changed: None,
            buttons: Some(WizardButton::ALL.to_vec()),
            position: ButtonsPosition::Bottom,
            trail: TrailPosition::AboveTitle,
            title_level: 2,
            dialog: false,
            title_args: None,
            variants: vec![(WizardButton::Cancel, ButtonVariant::Ghost)],
            shown_when: Vec::new(),
            enabled_when: Vec::new(),
            own: Vec::new(),
            look: WidgetLook::default(),
            children: (),
        }
    }
}

impl<S, C> Wizard<S, C> {
    /// The same wizard, whose steps are the components of `children`, as the `#[template]` macro writes them.
    pub fn with_children<D>(self, children: D) -> Wizard<S, D> {
        Wizard {
            state: self.state,
            validators: self.validators,
            on_finish: self.on_finish,
            on_cancel: self.on_cancel,
            on_step_changed: self.on_step_changed,
            buttons: self.buttons,
            position: self.position,
            trail: self.trail,
            title_level: self.title_level,
            dialog: self.dialog,
            title_args: self.title_args,
            variants: self.variants,
            shown_when: self.shown_when,
            enabled_when: self.enabled_when,
            own: self.own,
            look: self.look,
            children,
        }
    }

    /// The same wizard, which checks the state with `validator` once the fields of step `step` wrote their input into
    /// it, when the user presses Next on the step, and on Finish, while the step is shown and not after the one
    /// finished on. Its error is about the form, or about the field of the step its [`at`](ValidationError::at) names
    /// from the step: `.at("email")`. A step the wizard has not fails the page as it renders, as its validator would
    /// never run (#1732); in the other methods that take a step it is logged as a warning (#1707).
    pub fn validator(mut self, step: impl Into<Cow<'static, str>>, validator: impl Validator<S> + 'static) -> Self {
        self.validators.push((step.into(), Box::new(validator)));
        self
    }

    /// The same wizard, whose buttons take the classes of the look `look` gives from the page's state, as those of the
    /// widgets inside the element of a [`Styled`](crate::Styled) one: `btn btn-primary` for Next in Bootstrap's. Its
    /// buttons take [the look around it](Look::around) without it (#301).
    pub fn look(mut self, look: impl Model<S, Value = Look> + 'static) -> Self {
        self.look = WidgetLook::of(look);
        self
    }

    /// The same wizard, which runs `handler` when the user pressed Finish and every check passed: it changes the
    /// state, and adds what the Ajax answer updates, as the wizard or the page, or sends the browser elsewhere. When it
    /// adds nothing, the browser loads the page's new version.
    pub fn on_finish(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_finish = Some(Box::new(handler));
        self
    }

    /// The same wizard, which runs `handler` when the user pressed Cancel, once the wizard is back on its first step.
    pub fn on_cancel(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_cancel = Some(Box::new(handler));
        self
    }

    /// The same wizard, which runs `handler` with the keys of the step shown before and of the one shown now when one of
    /// its buttons, its trail or a step's [own button](Self::button) changed the step (#1206), before the wizard updates
    /// itself: it changes the state, and adds what else the Ajax answer updates, as the page's progress. On Cancel it
    /// runs before [`on_cancel`](Self::on_cancel). Finish does not run it, even if [`on_finish`](Self::on_finish)
    /// starts the wizard again.
    pub fn on_step_changed(
        mut self,
        handler: impl Fn(&mut S, &mut EventContext<'_>, &str, &str) + Send + Sync + 'static,
    ) -> Self {
        self.on_step_changed = Some(Box::new(handler));
        self
    }

    /// The same wizard, with `buttons` in place of [`WizardButton::ALL`], as Advanced Widgets has them: each shown,
    /// disabled where it has nothing to do, Finish on the last step alone, each with its icon. A step shows others with
    /// [`show_when`](Self::show_when).
    pub fn buttons(mut self, buttons: &[WizardButton]) -> Self {
        self.buttons = Some(buttons.to_vec());
        self
    }

    /// The same wizard, plain: Previous, Next and Finish without icons, each shown only where it has something to do, and
    /// no trail, as Advanced Widgets' with those buttons alone.
    pub fn plain(mut self) -> Self {
        self.buttons = None;
        self.trail = TrailPosition::None;
        self
    }

    /// The same wizard, whose button `button` is drawn as `variant` (#1053); Cancel is a ghost button, as Advanced
    /// Widgets draws it, Next and Finish are primary buttons and the rest plain otherwise.
    pub fn button_variant(mut self, button: WizardButton, variant: ButtonVariant) -> Self {
        self.variants.retain(|(other, _)| *other != button);
        self.variants.push((button, variant));
        self
    }

    /// The same wizard, whose buttons are at `position`.
    pub fn buttons_position(mut self, position: ButtonsPosition) -> Self {
        self.position = position;
        self
    }

    /// The same wizard, whose trail of the steps visited is at `position`.
    pub fn trail(mut self, position: TrailPosition) -> Self {
        self.trail = position;
        self
    }

    /// The same wizard, whose step title is a heading of level `level`, from 1 to 6; 2 by default.
    pub fn title_level(mut self, level: u8) -> Self {
        self.title_level = level.clamp(1, 6);
        self
    }

    /// The same wizard, laid out in the parts of the [`Dialog`](crate::Dialog) it is the content of, in a
    /// `<bails:container>`, so that its form is the dialog's: the title, a heading of level 1 unless
    /// [`title_level`](Self::title_level) says otherwise, and the trail in the dialog's header, which drags and folds it,
    /// with its cross; the step in its body; the buttons in its footer, or between the header and the body. Cancel
    /// closes the dialog as its cross does, and runs [`on_cancel`](Self::on_cancel) without the client; past the first
    /// step the form says it holds what was entered (`data-modified`). [`title_id`] names the dialog.
    pub fn in_dialog(mut self) -> Self {
        self.dialog = true;
        self.title_level = 1;
        self
    }

    /// The same wizard, whose step titles take the arguments `args` gives of the state, as the name of a file.
    pub fn title_args(mut self, args: impl Fn(&S) -> Args + Send + Sync + 'static) -> Self {
        self.title_args = Some(Box::new(args));
        self
    }

    /// The same wizard, whose Last is enabled on step `step` only while `enabled` says so of the state, as when the
    /// steps after it depend on what is not chosen yet.
    pub fn last_when(
        self,
        step: impl Into<Cow<'static, str>>,
        enabled: impl Fn(&S) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.enable_when(step, WizardButton::Last, enabled)
    }

    /// The same wizard, which shows `button` on step `step` while `shown` says so of the state (#1205), and only then,
    /// whatever its [`buttons`](Self::buttons) are: Finish before the last step, when the rest is optional, or no Cancel.
    /// Of several for the same button and step, all must say so.
    pub fn show_when(
        mut self,
        step: impl Into<Cow<'static, str>>,
        button: WizardButton,
        shown: impl Fn(&S) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.shown_when.push(Rule {
            step: step.into(),
            button,
            holds: Box::new(shown),
        });
        self
    }

    /// The same wizard, whose `button` is enabled on step `step` only while `enabled` says so of the state (#1205), and
    /// where it has something to do. The trail's links back are enabled as Previous is: a step that lets no one go back
    /// disables both First and Previous.
    pub fn enable_when(
        mut self,
        step: impl Into<Cow<'static, str>>,
        button: WizardButton,
        enabled: impl Fn(&S) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.enabled_when.push(Rule {
            step: step.into(),
            button,
            holds: Box::new(enabled),
        });
        self
    }

    /// The same wizard, with `button` after Cancel while step `step` is shown.
    pub fn button(mut self, step: impl Into<Cow<'static, str>>, button: OwnButton<S>) -> Self {
        self.own.push((step.into(), button));
        self
    }
}

impl<S, C> WithChildren for Wizard<S, C> {
    type Children = C;
}

/// A step the wizard shows: its key, its component and its markup.
struct Step<'a, S> {
    key: &'static str,
    component: &'a dyn Component<S>,
    markup: &'static Markup,
}

/// Where a wizard's steps are.
#[derive(Clone)]
struct Steps<'a> {
    /// The markup of the wizard's element, which holds them.
    markup: &'a Markup,
    /// The path of the element of the step shown, below which each is configured, when the wizard's is known.
    body: Option<Arc<ComponentPath>>,
}

impl<'a> Steps<'a> {
    /// The steps in `markup`, of the wizard at `wizard`.
    fn new(markup: &'a Markup, wizard: Option<&ComponentPath>) -> Self {
        let body = wizard.and_then(|wizard| wizard.child(FORM).and_then(|form| form.child(BODY)).ok());
        Self {
            markup,
            body: body.map(Arc::new),
        }
    }
}

impl<S, C: Children<S>> Wizard<S, C> {
    /// Fails for a validator of a step `markup` has not, shown or hidden, as it would never run, and warns of each other
    /// call that names one.
    fn check_named_steps(&self, markup: &Markup) -> Result<()> {
        const PROBLEM: &str = "the wizard has no such step";
        if let Some((step, _)) = self.validators.iter().find(|(step, _)| markup.find(step).is_none()) {
            return Err(unknown_name(markup.location(), "validator", step, PROBLEM));
        }
        let shown = self.shown_when.iter().map(|rule| ("show_when", &rule.step));
        let enabled = self.enabled_when.iter().map(|rule| ("enable_when", &rule.step));
        let own = self.own.iter().map(|(step, _)| ("button", step));
        for (call, step) in shown.chain(enabled).chain(own) {
            if markup.find(step).is_none() {
                warn_unknown(markup.location(), call, step, PROBLEM);
            }
        }
        Ok(())
    }

    /// The steps shown, in the order of the markup.
    fn steps<'a>(&'a self, among: &Steps<'_>, state: &S) -> Vec<Step<'a, S>> {
        among
            .markup
            .children()
            .filter_map(|child| {
                let component = self.children.get(child.id())?;
                visible(component, among.body.as_deref(), child.id(), state).then_some(Step {
                    key: child.id(),
                    component,
                    markup: child,
                })
            })
            .collect()
    }

    /// The place of the step shown among `steps`: the state's, or else the first.
    fn current(&self, steps: &[Step<'_, S>], state: &S) -> Option<usize> {
        let kept = self.state.get(state).map(|wizard| wizard.step.as_str());
        steps
            .iter()
            .position(|step| Some(step.key) == kept)
            .or_else(|| (!steps.is_empty()).then_some(0))
    }

    /// The place of the step shown, and how many steps are shown.
    fn place(&self, among: &Steps<'_>, state: &S) -> Option<(usize, usize)> {
        let steps = self.steps(among, state);
        self.current(&steps, state).map(|current| (current, steps.len()))
    }

    /// The step shown, and whether it is the last.
    fn shown<'a>(&'a self, among: &Steps<'_>, state: &S) -> Option<(Step<'a, S>, bool)> {
        let mut steps = self.steps(among, state);
        let current = self.current(&steps, state)?;
        let last = current + 1 == steps.len();
        Some((steps.swap_remove(current), last))
    }

    /// The keys of the steps before the one shown.
    fn before(&self, among: &Steps<'_>, state: &S) -> Vec<&'static str> {
        let steps = self.steps(among, state);
        let current = self.current(&steps, state).unwrap_or(0);
        steps[..current].iter().map(|step| step.key).collect()
    }

    /// The step's own buttons, each with the step's key.
    fn own_of<'a>(&'a self, step: &'a str) -> impl Iterator<Item = (&'a str, &'a OwnButton<S>)> {
        self.own
            .iter()
            .filter(move |(at, _)| at == step)
            .map(|(at, button)| (at.as_ref(), button))
    }

    /// Whether the step shown shows `button`: as the step says, or else the wizard's buttons.
    fn shows(&self, button: WizardButton, among: &Steps<'_>, state: &S) -> bool {
        let steps = self.steps(among, state);
        let Some(current) = self.current(&steps, state) else {
            return false;
        };
        let last = current + 1 == steps.len();
        ruled(&self.shown_when, steps[current].key, button, state).unwrap_or_else(|| match &self.buttons {
            None => match button {
                WizardButton::Previous => current > 0,
                WizardButton::Next => !last,
                WizardButton::Finish => last,
                _ => false,
            },
            Some(buttons) => buttons.contains(&button) && (button != WizardButton::Finish || last),
        })
    }

    /// Whether `button` is enabled on the step shown: it has something to do, and the step lets it.
    fn enables(&self, button: WizardButton, among: &Steps<'_>, state: &S) -> bool {
        let steps = self.steps(among, state);
        let Some(current) = self.current(&steps, state) else {
            return false;
        };
        let acts = match button {
            WizardButton::First | WizardButton::Previous => current > 0,
            WizardButton::Next | WizardButton::Last => current + 1 < steps.len(),
            WizardButton::Cancel | WizardButton::Finish => true,
        };
        acts && ruled(&self.enabled_when, steps[current].key, button, state).unwrap_or(true)
    }

    /// The button Enter presses on the step shown.
    fn default_button(&self, among: &Steps<'_>, state: &S) -> Option<WizardButton> {
        [WizardButton::Next, WizardButton::Finish]
            .into_iter()
            .find(|button| self.shows(*button, among, state) && self.enables(*button, among, state))
    }

    /// The own buttons of the step shown, each with the step's key.
    fn own_shown(&self, among: &Steps<'_>, state: &S) -> Vec<(&str, &OwnButton<S>)> {
        match self.shown(among, state) {
            Some((step, _)) => self.own_of(step.key).collect(),
            None => Vec::new(),
        }
    }

    /// The errors of the validators of `steps`, their paths from the form. The submit brings the fields of `shown` alone,
    /// so those of the other steps are asked once these passed, whatever fields they depend on.
    fn validate(&self, steps: &[&str], shown: &str, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError> {
        self.validators
            .iter()
            .filter(|(step, _)| steps.contains(&step.as_ref()))
            .filter_map(|(step, validator)| {
                let within = format!("{BODY}{}{step}", ComponentPath::SEPARATOR);
                if step == shown {
                    validate_within(validator.as_ref(), state, cx, &within).err()
                } else if cx.fields_passed() {
                    validate_changing(validator.as_ref(), state, cx, move |error| error.within(&within)).err()
                } else {
                    None
                }
            })
            .collect()
    }

    /// Shows the step `key`, the state's wizard pointing at nothing.
    fn show(&self, state: &mut S, key: &str) -> Result<()> {
        let wizard = self.wizard_state(state)?;
        key.clone_into(&mut wizard.step);
        Ok(())
    }

    /// Runs the handler of the change of step, if the step shown is no longer `from`.
    fn tell_step(&self, among: &Steps<'_>, from: &str, state: &mut S, cx: &mut EventContext<'_>) {
        let Some(handler) = &self.on_step_changed else {
            return;
        };
        // The step shown, and what the input changed, may be what the configure steps hang on.
        bails::configure::forget();
        if let Some(to) = self
            .shown(among, state)
            .map(|(step, _)| step.key)
            .filter(|to| *to != from)
        {
            handler(state, cx, from, to);
        }
    }

    fn wizard_state<'s>(&self, state: &'s mut S) -> Result<&'s mut WizardState> {
        self.state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of the wizard's state points at nothing"))
    }

    /// Keeps the input of the step left, in the form at `form`, as the form keeps it: without passwords and what is
    /// too long.
    fn keep(&self, state: &mut S, form: &ComponentPath, cx: &EventContext<'_>) -> Result<()> {
        let sep = ComponentPath::SEPARATOR.to_string();
        let input = cx.kept_inputs().into_iter().map(|(path, values)| {
            let name: Vec<&str> = path.segments().skip(form.depth()).collect();
            (name.join(&sep), values)
        });
        self.wizard_state(state)?.kept.extend(input);
        Ok(())
    }

    /// Takes the input kept of step `key` out of the state.
    fn forget(&self, state: &mut S, key: &str) {
        if let Some(wizard) = self.state.get_mut(state) {
            let prefix = format!("{BODY}{sep}{key}{sep}", sep = ComponentPath::SEPARATOR);
            wizard.kept.retain(|name, _| !name.starts_with(&prefix));
        }
    }

    /// The texts the wizard shows from its own scope: the titles of the steps up to the one shown, and its own
    /// buttons'.
    fn texts(&self, among: &Steps<'_>, state: &S, cx: &RenderContext<'_>) -> Result<Texts> {
        let steps = self.steps(among, state);
        let Some(current) = self.current(&steps, state) else {
            return Ok(Texts::default());
        };
        let args = self.title_args.as_ref().map(|args| args(state));
        let titles = steps[..=current]
            .iter()
            .map(|step| match &args {
                Some(args) => cx.text_with(step.key, args),
                None => cx.text(step.key),
            })
            .collect::<Result<_>>()?;
        let own = self
            .own_of(steps[current].key)
            .map(|(_, button)| cx.text(button.key))
            .collect::<Result<_>>()?;
        Ok(Texts { titles, own })
    }
}

/// The texts of a [`WizardForm`], empty for an event.
#[derive(Default)]
struct Texts {
    titles: Vec<String>,
    own: Vec<String>,
}

/// The path `up` components above `path`.
fn above(path: &ComponentPath, up: usize) -> Option<ComponentPath> {
    let mut path = path.clone();
    for _ in 0..up {
        path = path.parent()?;
    }
    Some(path)
}

/// Updates the wizard whose form is at `form`: in a dialog, where the wizard has no element of its own, the component
/// around it, the dialog.
fn add(cx: &mut EventContext<'_>, form: &ComponentPath, dialog: bool) {
    if let Some(path) = above(form, if dialog { 2 } else { 1 }) {
        cx.add_path(&path);
    }
}

/// [Updates](add) the wizard whose form is at `form`, the focus on the title of its step.
fn update(cx: &mut EventContext<'_>, form: &ComponentPath, dialog: bool) {
    add(cx, form, dialog);
    if let Ok(title) = form.child(TITLE) {
        cx.focus_path(&title);
    }
}

impl<S: Send + Sync, C: Children<S>> Component<S> for Wizard<S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() || markup.has_tag() == self.dialog || (!self.dialog && cx.markup_id(markup).is_none()) {
            let needs = if self.dialog {
                "a Wizard in a dialog needs a `<bails:container>` with a body"
            } else {
                "a Wizard needs an element of its own with a body"
            };
            return Err(Error::new(
                ErrorKind::Internal,
                format!("{needs}, at {}", markup.location()),
            ));
        }
        if let Some((_, button)) = self
            .own
            .iter()
            .find(|(_, button)| !ComponentPath::is_valid_segment(button.key))
        {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "the key `{}` of a wizard's button at {} is no path segment",
                    button.key,
                    markup.location()
                ),
            ));
        }
        self.check_named_steps(markup)?;
        let steps = Steps::new(markup, Some(cx.path()));
        let texts = self.texts(&steps, state, cx)?;
        if !self.dialog {
            self.look.mark(state, cx);
            cx.append_attribute("class", "antilia-wizard-host", " ");
            cx.open_tag(markup);
        }
        let form = WizardForm::new(self, &steps, texts);
        cx.render_child(FORM, &form, form_markup(self.position, self.dialog), state)?;
        if !self.dialog {
            cx.close_tag(markup);
        }
        Ok(())
    }

    /// Each step renders the wizard again (#140), or the dialog around it.
    fn has_markup_id(&self) -> bool {
        !self.dialog
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == FORM).then(|| {
            let steps = Steps::new(markup, bails::configure::path_of(markup).as_ref());
            Child::owned(
                Box::new(WizardForm::new(self, &steps, Texts::default())),
                form_markup(self.position, self.dialog),
            )
        })
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let steps = Steps::new(markup, bails::configure::path_of(markup).as_ref());
        let form = WizardForm::new(self, &steps, Texts::default());
        visit(FORM, Child::borrowed(&form, form_markup(self.position, self.dialog)))
    }

    /// Gives the widgets inside it its own look, if it has one (#301).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, state: &S, head: &mut Head<'_>) -> Result<()> {
        self.look.head(state, head);
        head.style(assets::THEMES_CSS.url());
        head.style(assets::LOOK_CSS.url());
        head.style(assets::WIZARD_CSS.url());
        Ok(())
    }
}

/// The parts of the wizard's form.
struct Parts<'a, S, C> {
    default: DefaultButton<'a, S, C>,
    before: Trail<'a, S, C>,
    title: Text,
    after: Trail<'a, S, C>,
    feedback: FeedbackPanel,
    body: Body<'a, S, C>,
    own: OwnButtons<'a, S, C>,
    buttons: [Button<'a, S, C>; 6],
}

impl<S, C: Children<S>> Children<S> for Parts<'_, S, C> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        Some(match id {
            "default" => &self.default,
            "before" => &self.before,
            TITLE => &self.title,
            "after" => &self.after,
            "feedback" => &self.feedback,
            BODY => &self.body,
            OWN => &self.own,
            _ => {
                return self
                    .buttons
                    .iter()
                    .find(|button| button.kind.id() == id)
                    .map(|button| button as _);
            }
        })
    }
}

/// The wizard's form, made anew for each render and each event, as the step shown asks.
struct WizardForm<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    form: Form<S, Parts<'a, S, C>>,
}

impl<'a, S, C: Children<S>> WizardForm<'a, S, C> {
    fn new(wizard: &'a Wizard<S, C>, steps: &Steps<'a>, texts: Texts) -> Self {
        let trail = |place| Trail {
            wizard,
            steps: steps.clone(),
            place,
            titles: texts.titles.clone(),
        };
        let in_title = wizard.trail == TrailPosition::InTitle && texts.titles.len() > 1;
        Self {
            wizard,
            steps: steps.clone(),
            form: Form::new(Parts {
                default: DefaultButton {
                    wizard,
                    steps: steps.clone(),
                },
                before: trail(Place::Before),
                title: Text {
                    text: texts.titles.last().cloned().unwrap_or_default(),
                    level: Some(wizard.title_level),
                    hidden: in_title,
                },
                after: trail(Place::After),
                feedback: FeedbackPanel::within_parent(),
                body: Body {
                    wizard,
                    steps: steps.clone(),
                },
                own: OwnButtons {
                    wizard,
                    steps: steps.clone(),
                    texts: texts.own,
                },
                buttons: WizardButton::ALL.map(|kind| Button {
                    wizard,
                    steps: steps.clone(),
                    kind,
                }),
            }),
        }
    }
}

impl<S: Send + Sync, C: Children<S>> Component<S> for WizardForm<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if self.wizard.dialog {
            self.wizard.look.mark(state, cx);
        }
        if self.wizard.dialog
            && self
                .wizard
                .place(&self.steps, state)
                .is_some_and(|(current, _)| current > 0)
        {
            cx.set_attribute("data-modified", "true");
        }
        self.form.render(markup, state, cx)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        self.form.child(markup, state, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        self.form.for_each_child(markup, state, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        self.form.child_ids(markup)
    }

    fn on_event<'b>(
        &'b self,
        event: &'b Event,
        state: &'b mut S,
        cx: &'b mut EventContext<'_>,
    ) -> BoxFuture<'b, Result<()>> {
        self.form.on_event(event, state, cx)
    }

    fn on_announcement(&self, announcement: &mut Announcement<'_, S>) {
        self.form.on_announcement(announcement);
    }

    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.form.provide(state, given);
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Form(self))
    }
}

impl<S, C: Children<S>> FormHandler<S> for WizardForm<'_, S, C> {
    /// The validators of the step shown; on the last step, those of every step shown.
    fn validate(&self, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError> {
        // The fields wrote their input since the steps were configured.
        bails::configure::forget();
        let steps = self.wizard.steps(&self.steps, state);
        let Some(current) = self.wizard.current(&steps, state) else {
            return Vec::new();
        };
        let checked: Vec<&str> = if current + 1 == steps.len() {
            steps.iter().map(|step| step.key).collect()
        } else {
            vec![steps[current].key]
        };
        self.wizard.validate(&checked, steps[current].key, state, cx)
    }

    fn checks_dependents(&self) -> bool {
        true
    }

    /// Finish before the last step checks the steps up to the one shown: those after it are optional.
    fn validate_for(&self, button: Option<&str>, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError> {
        // The fields wrote their input since the steps were configured.
        bails::configure::forget();
        let steps = self.wizard.steps(&self.steps, state);
        match self.wizard.current(&steps, state) {
            Some(current) if button == Some(WizardButton::Finish.id()) && current + 1 < steps.len() => {
                let checked: Vec<&str> = steps[..=current].iter().map(|step| step.key).collect();
                self.wizard.validate(&checked, steps[current].key, state, cx)
            }
            _ => self.validate(state, cx),
        }
    }

    fn submit<'a>(&'a self, _state: &'a mut S, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }

    /// Updates the wizard, with the messages and the input refused.
    fn refuse<'a>(&'a self, _state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        if let Some(wizard) = cx.path().parent() {
            cx.add_path(&wizard);
        }
        Box::pin(std::future::ready(()))
    }
}

/// A text of the wizard: the title of the step shown, which may be a heading of its level, or a crumb's.
struct Text {
    text: String,
    level: Option<u8>,
    hidden: bool,
}

impl<S> Component<S> for Text {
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

    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if let Some(level) = self.level {
            cx.set_attribute("aria-level", &level.to_string());
        }
        if self.hidden {
            cx.append_attribute("class", "antilia-wizard-title-hidden", " ");
        }
        cx.open_tag(markup);
        cx.out().text(&self.text);
        cx.close_tag(markup);
        Ok(())
    }

    /// The form's `aria-labelledby` points at the title (#140).
    fn has_markup_id(&self) -> bool {
        self.level.is_some()
    }
}

/// Where a trail is in the header.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Before,
    After,
}

/// The trail of the steps before the one shown, each a link back to it, and the step shown.
struct Trail<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    place: Place,
    titles: Vec<String>,
}

impl<'a, S, C: Children<S>> Trail<'a, S, C> {
    fn parts(&self) -> TrailParts<'a, S, C> {
        TrailParts {
            crumbs: Crumbs {
                wizard: self.wizard,
                steps: self.steps.clone(),
                titles: self.titles.clone(),
            },
            current: Text {
                text: self.titles.last().cloned().unwrap_or_default(),
                level: None,
                hidden: false,
            },
        }
    }
}

impl<S, C: Children<S>> Component<S> for Trail<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if self.wizard.trail == TrailPosition::InTitle {
            cx.append_attribute("class", "antilia-wizard-breadcrumb-in-title", " ");
        }
        cx.render_element(markup, &self.parts(), state)
    }

    fn is_visible(&self, state: &S) -> bool {
        let at = match self.wizard.trail {
            TrailPosition::None => return false,
            TrailPosition::AboveTitle | TrailPosition::InTitle => Place::Before,
            TrailPosition::BelowTitle => Place::After,
        };
        at == self.place
            && self
                .wizard
                .place(&self.steps, state)
                .is_some_and(|(current, _)| current > 0)
    }

    fn child<'b>(&'b self, markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let crumb = markup.find(CRUMB).filter(|_| id == CRUMB)?;
        Some(Child::owned(Box::new(self.parts().crumbs), crumb))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match markup.find(CRUMB) {
            Some(crumb) => visit(CRUMB, Child::borrowed(&self.parts().crumbs, crumb)),
            None => Ok(()),
        }
    }
}

/// The parts of a trail.
struct TrailParts<'a, S, C> {
    crumbs: Crumbs<'a, S, C>,
    current: Text,
}

impl<S, C: Children<S>> Children<S> for TrailParts<'_, S, C> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        match id {
            CRUMB => Some(&self.crumbs),
            "current" => Some(&self.current),
            _ => None,
        }
    }
}

/// The crumbs of a trail, one per step before the one shown, by its key.
struct Crumbs<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    titles: Vec<String>,
}

impl<'a, S, C: Children<S>> Crumbs<'a, S, C> {
    fn crumb(&self, key: &'static str, index: usize) -> Crumb<'a, S, C> {
        Crumb {
            wizard: self.wizard,
            steps: self.steps.clone(),
            key,
            title: self.titles.get(index).cloned().unwrap_or_default(),
        }
    }
}

impl<S, C: Children<S>> Component<S> for Crumbs<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for (index, key) in self.wizard.before(&self.steps, state).into_iter().enumerate() {
            cx.render_child(key, &self.crumb(key, index), markup, state)?;
        }
        Ok(())
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.wizard.enables(WizardButton::Previous, &self.steps, state)
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        let before = self.wizard.before(&self.steps, state);
        let index = before.iter().position(|key| *key == id)?;
        Some(Child::owned(Box::new(self.crumb(before[index], index)), markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for (index, key) in self.wizard.before(&self.steps, state).into_iter().enumerate() {
            visit(key, Child::borrowed(&self.crumb(key, index), markup))?;
        }
        Ok(())
    }
}

/// A crumb of the trail, which holds its link.
struct Crumb<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    key: &'static str,
    title: String,
}

/// A crumb's link back to its step, which forgets nothing of what the steps after it took.
type CrumbLink<'a, S> = Link<Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'a>, LabelPart>;

impl<'a, S, C: Children<S>> Crumb<'a, S, C> {
    fn link(&self) -> CrumbLink<'a, S> {
        let (wizard, steps, key) = (self.wizard, self.steps.clone(), self.key);
        let back = move |state: &mut S, cx: &mut EventContext<'_>| {
            let from = wizard.shown(&steps, state).map(|(step, _)| step.key);
            if let Err(error) = wizard.show(state, key) {
                cx.error(error.to_string());
                return;
            }
            if let Some(from) = from {
                wizard.tell_step(&steps, from, state, cx);
            }
            // The link's path is `<wizard>:form:<trail>:crumb:<key>:link`.
            if let Some(form) = above(cx.path(), 4) {
                update(cx, &form, wizard.dialog);
            }
        };
        Link::new(Box::new(back) as Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'a>).with_children(
            LabelPart(Text {
                text: self.title.clone(),
                level: None,
                hidden: false,
            }),
        )
    }
}

impl<S, C: Children<S>> Component<S> for Crumb<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &CrumbParts(self.link()), state)
    }

    fn child<'b>(&'b self, markup: &'b Markup, _state: &S, id: &str) -> Option<Child<'b, S>> {
        let link = markup.find(LINK).filter(|_| id == LINK)?;
        Some(Child::owned(Box::new(self.link()), link))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match markup.find(LINK) {
            Some(link) => visit(LINK, Child::borrowed(&self.link(), link)),
            None => Ok(()),
        }
    }
}

/// The parts of a crumb: its link.
struct CrumbParts<'a, S>(CrumbLink<'a, S>);

impl<S> Children<S> for CrumbParts<'_, S> {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        (id == LINK).then_some(&self.0 as _)
    }
}

/// The parts of a crumb's link: its label.
struct LabelPart(Text);

impl<S> Children<S> for LabelPart {
    fn get(&self, id: &str) -> Option<&dyn Component<S>> {
        (id == "label").then_some(&self.0 as _)
    }
}

/// The form's first button, which Enter presses: Next, or Finish where Next cannot be pressed. Disabled where neither can,
/// so that Enter does not press the button after it, Cancel.
struct DefaultButton<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
}

impl<S, C: Children<S>> Component<S> for DefaultButton<'_, S, C> {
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
        match self.wizard.default_button(&self.steps, state) {
            // Named as the form names its buttons: in a form inside another, from the outermost one (#142).
            Some(default) => cx.set_attribute("name", &sibling_name(&cx.field_name(), default.id())),
            None => cx.set_flag("disabled"),
        }
        if let Some(action) = cx.inner_form_action() {
            cx.set_attribute("formaction", &action);
        }
        cx.render_element(markup, &(), state)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.wizard.shown(&self.steps, state).is_some()
    }
}

/// The element of the step shown, which holds it.
struct Body<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
}

impl<S, C: Children<S>> Component<S> for Body<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let form = cx.path().parent().unwrap_or_else(ComponentPath::root);
        if let Ok(title) = form.child(TITLE) {
            cx.set_attribute("aria-labelledby", &title.markup_id());
        }
        cx.open_tag(markup);
        if let Some((step, _)) = self.wizard.shown(&self.steps, state) {
            // The input the user typed in the step before going back, shown again.
            if let Some(wizard) = self.wizard.state.get(state) {
                let prefix = format!("{BODY}{sep}{}{sep}", step.key, sep = ComponentPath::SEPARATOR);
                for (name, values) in wizard.kept.iter().filter(|(name, _)| name.starts_with(&prefix)) {
                    let mut path = form.clone();
                    if name
                        .split(ComponentPath::SEPARATOR)
                        .all(|segment| path.push(segment).is_ok())
                    {
                        cx.show_input(path, values.clone());
                    }
                }
            }
            cx.render_child(step.key, step.component, step.markup, state)?;
        }
        cx.close_tag(markup);
        Ok(())
    }

    fn child<'b>(&'b self, _markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        let (step, _) = self.wizard.shown(&self.steps, state)?;
        (step.key == id).then(|| Child::borrowed(step.component, step.markup))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match self.wizard.shown(&self.steps, state) {
            Some((step, _)) => visit(step.key, Child::borrowed(step.component, step.markup)),
            None => Ok(()),
        }
    }
}

/// Writes `icon` as a button's.
fn write_icon(cx: &mut RenderContext<'_>, look: &Look, icon: Icon) {
    let classes = look.classes(&[Part::BUTTON_ICON]);
    let out = cx.out();
    out.markup("<span");
    out.attribute("class", &classes);
    out.markup(r#" aria-hidden="true">"#);
    icon.write(out);
    out.markup("</span>");
}

/// A button of the wizard's form, shown as the step shown and the wizard's [buttons](Wizard::buttons) ask.
struct Button<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    kind: WizardButton,
}

impl<S, C: Children<S>> Component<S> for Button<'_, S, C> {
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
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        let look = self.wizard.look.get(state, cx);
        if let Some((_, variant)) = self.wizard.variants.iter().find(|(button, _)| *button == self.kind) {
            // In place of the classes of its HTML, which are those of its own variant.
            let classes = look.classes(&[Part::BUTTON, variant.part()]);
            cx.set_attribute("class", &format!("{classes} antilia-wizard-{}", self.kind.id()));
        } else {
            let parts: &[Part] = match self.kind {
                WizardButton::Next | WizardButton::Finish => &[Part::BUTTON, Part::BUTTON_PRIMARY],
                _ => &[Part::BUTTON],
            };
            look::add_classes(cx, &look, parts);
        }
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        if self.wizard.buttons.is_none() {
            return cx.render_element(markup, &(), state);
        }
        cx.open_tag(markup);
        if let Some(icon) = self.kind.icon() {
            write_icon(cx, &look, icon);
        }
        cx.render_body(markup, &(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    fn is_visible(&self, state: &S) -> bool {
        self.wizard.shows(self.kind, &self.steps, state)
    }

    fn is_enabled(&self, state: &S) -> bool {
        self.wizard.enables(self.kind, &self.steps, state)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Button(self))
    }
}

impl<S, C: Children<S>> Submitter<S> for Button<'_, S, C> {
    fn validates(&self) -> bool {
        self.kind.validates()
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        matches!(self.kind, WizardButton::First | WizardButton::Previous).then(Vec::new)
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        if let Err(error) = self.press(state, cx) {
            cx.error(error.to_string());
        }
        Box::pin(std::future::ready(()))
    }
}

impl<S, C: Children<S>> Button<'_, S, C> {
    /// What the button does once the form let it: see the [module](self).
    fn press(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let wizard = self.wizard;
        // The fields wrote their input since the steps were configured.
        bails::configure::forget();
        let steps = wizard.steps(&self.steps, state);
        let Some(current) = wizard.current(&steps, state) else {
            return Ok(());
        };
        let key = steps[current].key;
        // The button's path is `<wizard>:form:<kind>`.
        let form = cx.path().parent().unwrap_or_else(ComponentPath::root);
        match self.kind {
            WizardButton::Cancel => {
                drop(steps);
                *wizard.wizard_state(state)? = WizardState::new();
                wizard.tell_step(&self.steps, key, state, cx);
                if let Some(handler) = &wizard.on_cancel {
                    handler(state, cx);
                }
            }
            WizardButton::First | WizardButton::Previous => {
                let to = match self.kind {
                    WizardButton::First => 0,
                    _ => current.saturating_sub(1),
                };
                let to = steps[to].key;
                drop(steps);
                wizard.keep(state, &form, cx)?;
                wizard.show(state, to)?;
                wizard.tell_step(&self.steps, key, state, cx);
            }
            WizardButton::Next | WizardButton::Last => {
                drop(steps);
                wizard.forget(state, key);
                // The steps after this one, as the input it took shows them.
                bails::configure::forget();
                let steps = wizard.steps(&self.steps, state);
                let to = match self.kind {
                    WizardButton::Last => steps.last(),
                    _ => steps
                        .iter()
                        .position(|step| step.key == key)
                        .and_then(|index| steps.get(index + 1)),
                }
                .map(|step| step.key);
                drop(steps);
                if let Some(to) = to {
                    wizard.show(state, to)?;
                    wizard.tell_step(&self.steps, key, state, cx);
                }
            }
            WizardButton::Finish => {
                drop(steps);
                wizard.forget(state, key);
                if let Some(handler) = &wizard.on_finish {
                    handler(state, cx);
                }
                return Ok(());
            }
        }
        update(cx, &form, self.wizard.dialog);
        Ok(())
    }
}

/// The own buttons of the step shown, after Cancel, each by its key.
struct OwnButtons<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    texts: Vec<String>,
}

impl<'a, S, C: Children<S>> OwnButtons<'a, S, C> {
    fn view(&self, (step, button): (&'a str, &'a OwnButton<S>), index: usize) -> OwnButtonView<'a, S, C> {
        OwnButtonView {
            wizard: self.wizard,
            steps: self.steps.clone(),
            step,
            button,
            text: self.texts.get(index).cloned().unwrap_or_default(),
        }
    }
}

impl<S, C: Children<S>> Component<S> for OwnButtons<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        for (index, button) in self.wizard.own_shown(&self.steps, state).into_iter().enumerate() {
            cx.render_child(button.1.key, &self.view(button, index), markup, state)?;
        }
        Ok(())
    }

    fn child<'b>(&'b self, markup: &'b Markup, state: &S, id: &str) -> Option<Child<'b, S>> {
        let shown = self.wizard.own_shown(&self.steps, state);
        let index = shown.iter().position(|(_, button)| button.key == id)?;
        Some(Child::owned(Box::new(self.view(shown[index], index)), markup))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for (index, button) in self.wizard.own_shown(&self.steps, state).into_iter().enumerate() {
            visit(button.1.key, Child::borrowed(&self.view(button, index), markup))?;
        }
        Ok(())
    }
}

/// A button of a step's own.
struct OwnButtonView<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: Steps<'a>,
    /// The key of the button's step, the one shown.
    step: &'a str,
    button: &'a OwnButton<S>,
    text: String,
}

impl<S, C: Children<S>> Component<S> for OwnButtonView<'_, S, C> {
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
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        let look = self.wizard.look.get(state, cx);
        look::add_classes(cx, &look, &[Part::BUTTON]);
        if !self.button.validates {
            cx.set_flag("formnovalidate");
        }
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        cx.open_tag(markup);
        if let Some(icon) = self.button.icon {
            write_icon(cx, &look, icon);
        }
        let classes = look.classes(&[Part::BUTTON_LABEL]);
        let out = cx.out();
        out.markup("<span");
        out.attribute("class", &classes);
        out.markup(">");
        out.text(&self.text);
        out.markup("</span>");
        cx.close_tag(markup);
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Button(self))
    }
}

impl<S, C: Children<S>> Submitter<S> for OwnButtonView<'_, S, C> {
    fn validates(&self) -> bool {
        self.button.validates
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        let sep = ComponentPath::SEPARATOR;
        let takes = self.button.kept.as_ref()?;
        Some(
            takes
                .iter()
                .map(|path| format!("{BODY}{sep}{}{sep}{path}", self.step))
                .collect(),
        )
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        if let Err(error) = self.press(state, cx) {
            cx.error(error.to_string());
        }
        Box::pin(std::future::ready(()))
    }

    /// Shows why a field was not taken; the form itself does when it refuses a button that submits the step.
    fn refuse<'a>(&'a self, _state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        if self.button.kept.is_some()
            && let Some(form) = above(cx.path(), 2)
        {
            add(cx, &form, self.wizard.dialog);
        }
        Box::pin(std::future::ready(()))
    }
}

impl<S, C: Children<S>> OwnButtonView<'_, S, C> {
    fn press(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let (wizard, from) = (self.wizard, self.step);
        // The button's path is `<wizard>:form:own:<key>`.
        let form = above(cx.path(), 2).unwrap_or_else(ComponentPath::root);
        // What an earlier visit kept: the step shows anew from the state, or what it was sent now.
        wizard.forget(state, from);
        let keeps = self.button.kept.is_some();
        if keeps && let Ok(step) = form.child(BODY).and_then(|body| body.child(from)) {
            cx.look_up_input_from(step);
        }
        (self.button.handler)(state, cx);
        bails::configure::forget();
        let stays = wizard
            .shown(&self.steps, state)
            .is_some_and(|(step, _)| step.key == from);
        if keeps && stays {
            add(cx, &form, wizard.dialog);
            return Ok(());
        }
        if keeps {
            wizard.keep(state, &form, cx)?;
        }
        wizard.tell_step(&self.steps, from, state, cx);
        update(cx, &form, wizard.dialog);
        Ok(())
    }
}

/// The name of the control at `path` from the form, a sibling of the control named `name`: `next` beside `body`, and
/// `wizard:form:next` beside `wizard:form:body` in a form inside another, which names its controls from the outermost
/// one (#142).
fn sibling_name(name: &str, path: &str) -> String {
    match name.rfind(ComponentPath::SEPARATOR) {
        Some(at) => format!("{}{path}", &name[..=at]),
        None => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wizard_s_forms_have_their_parts() {
        let parts =
            |position, dialog| -> Vec<&str> { form_markup(position, dialog).children().map(Markup::id).collect() };
        let buttons = ["cancel", OWN, "first", "previous", "next", "last", "finish"];
        let head = ["default", "before", TITLE, "after"];
        let bottom: Vec<&str> = head.into_iter().chain(["feedback", BODY]).chain(buttons).collect();
        let top: Vec<&str> = head.into_iter().chain(buttons).chain(["feedback", BODY]).collect();
        for dialog in [false, true] {
            assert_eq!(parts(ButtonsPosition::Bottom, dialog), bottom);
            assert_eq!(parts(ButtonsPosition::Top, dialog), top);
        }
    }
}

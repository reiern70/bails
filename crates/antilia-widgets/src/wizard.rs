//! The wizard (#65): a form that leads the user through its steps, one at a time, each with its title and its fields,
//! as Advanced Widgets' `Wizard` does, drawn with its look (`wizard.css`).
//!
//! # Steps
//!
//! The steps are the children of the wizard's element in the template, each a step, in their order: its `bails:id` is
//! the step's key, and its element holds the step's fields and any other components. The wizard writes its form around
//! the step shown: the title, the messages of the form ([`FeedbackPanel`]), the step and the buttons Previous, Next and
//! Finish.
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
//! `antilia-wizard-previous`, `antilia-wizard-next` and `antilia-wizard-finish`. A step whose component is hidden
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
//!   kept in the wizard's state, as it was typed, and shown again when the user comes back to the step.
//! - **Finish**, on the last step in place of Next, submits it as Next does, checks the state with the validators of
//!   every step shown, and runs the wizard's [handler](Wizard::on_finish).
//!
//! The key Enter in a field presses Next, or Finish on the last step. The Ajax answer of each button updates the
//! wizard and puts the focus on the title of the step it shows; when the form refuses the input, it updates the wizard
//! with the messages and the input refused (#63). Without JavaScript the browser loads the page's new version.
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

use bails::form::{FeedbackPanel, FormHandler, FormPart, Submitter, ValidationError, Validator};
use bails::{
    Announcement, BoxFuture, Child, Children, Component, ComponentPath, Error, ErrorKind, Event, EventContext, Form,
    Head, Lens, Markup, Model, RenderContext, Result, Template, WithChildren,
};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::look::{self, Look, Part, WidgetLook};

/// The id of the wizard's form, its child.
const FORM: &str = "form";

/// The id of the element of the step shown, the form's child.
const BODY: &str = "body";

/// The id of the step's title, the form's child.
const TITLE: &str = "title";

#[bails::template("wizard.html")]
struct WizardView;

/// The markup of the wizard's form.
fn form_markup() -> &'static Markup {
    WizardView::<()>::markup().find(FORM).expect("wizard.html has the form")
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

/// A handler of the wizard.
type Handler<S> = Box<dyn Fn(&mut S, &mut EventContext<'_>) + Send + Sync>;

/// The wizard of Advanced Widgets: see the [module](self).
pub struct Wizard<S, C = ()> {
    state: Box<dyn Lens<S, Target = WizardState>>,
    validators: Vec<(Cow<'static, str>, Box<dyn Validator<S>>)>,
    on_finish: Option<Handler<S>>,
    look: WidgetLook<S>,
    children: C,
}

impl<S> Wizard<S> {
    /// A wizard that keeps its step, and the input it keeps, where `state` points in the page state.
    pub fn new(state: impl Lens<S, Target = WizardState> + 'static) -> Self {
        Self {
            state: Box::new(state),
            validators: Vec::new(),
            on_finish: None,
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
            look: self.look,
            children,
        }
    }

    /// The same wizard, which checks the state with `validator` once the fields of step `step` wrote their input into
    /// it, when the user presses Next on the step, and on Finish, while the step is shown. Its error is about the
    /// form, or about the field of the step its [`at`](ValidationError::at) names from the step: `.at("email")`.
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

impl<S, C: Children<S>> Wizard<S, C> {
    /// The steps shown, in the order of the markup.
    fn steps<'a>(&'a self, markup: &Markup, state: &S) -> Vec<Step<'a, S>> {
        markup
            .children()
            .filter_map(|child| {
                let component = self.children.get(child.id())?;
                component.is_visible(state).then_some(Step {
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

    /// The step shown, and whether it is the last.
    fn shown<'a>(&'a self, markup: &Markup, state: &S) -> Option<(Step<'a, S>, bool)> {
        let mut steps = self.steps(markup, state);
        let current = self.current(&steps, state)?;
        let last = current + 1 == steps.len();
        Some((steps.swap_remove(current), last))
    }

    /// The errors of the validators of `steps`, their paths from the form.
    fn validate(&self, steps: &[&str], state: &S) -> Vec<ValidationError> {
        self.validators
            .iter()
            .filter(|(step, _)| steps.contains(&step.as_ref()))
            .filter_map(|(step, validator)| {
                validator.validate(state).err().map(|error| match error.path() {
                    Some(path) => {
                        let path = format!("{BODY}{sep}{step}{sep}{path}", sep = ComponentPath::SEPARATOR);
                        error.at(path)
                    }
                    None => error,
                })
            })
            .collect()
    }

    /// Shows the step `key`, the state's wizard pointing at nothing.
    fn show(&self, state: &mut S, key: &str) -> Result<()> {
        let wizard = self
            .state
            .get_mut(state)
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the lens of the wizard's state points at nothing"))?;
        key.clone_into(&mut wizard.step);
        Ok(())
    }

    /// Takes the input kept of step `key` out of the state.
    fn forget(&self, state: &mut S, key: &str) {
        if let Some(wizard) = self.state.get_mut(state) {
            let prefix = format!("{BODY}{sep}{key}{sep}", sep = ComponentPath::SEPARATOR);
            wizard.kept.retain(|name, _| !name.starts_with(&prefix));
        }
    }
}

impl<S: Send + Sync, C: Children<S>> Component<S> for Wizard<S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        if !markup.has_body() || cx.markup_id(markup).is_none() {
            return Err(Error::new(
                ErrorKind::Internal,
                format!(
                    "a Wizard needs an element of its own with a body, at {}",
                    markup.location()
                ),
            ));
        }
        let title = match self.shown(markup, state) {
            Some((step, _)) => cx.text(step.key)?,
            None => String::new(),
        };
        cx.append_attribute("class", "antilia-wizard-host", " ");
        cx.open_tag(markup);
        let form = WizardForm::new(self, markup, title);
        cx.render_child(FORM, &form, form_markup(), state)?;
        cx.close_tag(markup);
        Ok(())
    }

    /// Each step renders the wizard again (#140).
    fn has_markup_id(&self) -> bool {
        true
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        (id == FORM).then(|| Child::owned(Box::new(WizardForm::new(self, markup, String::new())), form_markup()))
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        let form = WizardForm::new(self, markup, String::new());
        visit(FORM, Child::borrowed(&form, form_markup()))
    }

    /// Gives the widgets inside it its own look, if it has one (#301).
    fn provide(&self, state: &S, given: &mut bails::Given<'_>) {
        self.look.provide(state, given);
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        head.style(assets::THEMES_CSS.url());
        head.style(assets::LOOK_CSS.url());
        head.style(assets::WIZARD_CSS.url());
        Ok(())
    }
}

/// The parts of the wizard's form: its default button, its title, its messages, its body and its buttons Previous,
/// Next and Finish.
type Parts<'a, S, C> = wizard_view::Form<
    DefaultButton<'a, S, C>,
    Title,
    FeedbackPanel,
    Body<'a, S, C>,
    Button<'a, S, C>,
    Button<'a, S, C>,
    Button<'a, S, C>,
>;

/// The wizard's form, made anew for each render and each event, as the step shown asks.
struct WizardForm<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    /// The markup of the wizard's element, which holds the steps.
    steps: &'a Markup,
    form: Form<S, Parts<'a, S, C>>,
}

impl<'a, S, C: Children<S>> WizardForm<'a, S, C> {
    fn new(wizard: &'a Wizard<S, C>, steps: &'a Markup, title: String) -> Self {
        let button = |kind| Button { wizard, steps, kind };
        Self {
            wizard,
            steps,
            form: Form::new(wizard_view::Form {
                default: DefaultButton { wizard, steps },
                title: Title(title),
                feedback: FeedbackPanel::within_parent(),
                body: Body { wizard, steps },
                previous: button(Kind::Previous),
                next: button(Kind::Next),
                finish: button(Kind::Finish),
            }),
        }
    }
}

impl<S: Send + Sync, C: Children<S>> Component<S> for WizardForm<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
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
    fn validate(&self, state: &S) -> Vec<ValidationError> {
        let steps = self.wizard.steps(self.steps, state);
        let Some(current) = self.wizard.current(&steps, state) else {
            return Vec::new();
        };
        let checked: Vec<&str> = if current + 1 == steps.len() {
            steps.iter().map(|step| step.key).collect()
        } else {
            vec![steps[current].key]
        };
        self.wizard.validate(&checked, state)
    }

    fn submit(&self, _state: &mut S, _cx: &mut EventContext<'_>) {}

    /// Updates the wizard, with the messages and the input refused.
    fn refuse(&self, _state: &mut S, cx: &mut EventContext<'_>) {
        if let Some(wizard) = cx.path().parent() {
            cx.add(&wizard);
        }
    }
}

/// The title of the step shown.
struct Title(String);

impl<S> Component<S> for Title {
    fn render(&self, markup: &Markup, _state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.open_tag(markup);
        cx.out().text(&self.0);
        cx.close_tag(markup);
        Ok(())
    }

    /// The form's `aria-labelledby` points at it (#140).
    fn has_markup_id(&self) -> bool {
        true
    }
}

/// The form's first button, which Enter presses: Next, or Finish on the last step.
struct DefaultButton<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: &'a Markup,
}

impl<S, C: Children<S>> Component<S> for DefaultButton<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let last = self.wizard.shown(self.steps, state).is_some_and(|(_, last)| last);
        let default = if last { Kind::Finish } else { Kind::Next };
        // Named as the form names its buttons: in a form inside another, from the outermost one (#142).
        cx.set_attribute("name", &sibling_name(&cx.field_name(), default.id()));
        if let Some(action) = cx.inner_form_action() {
            cx.set_attribute("formaction", &action);
        }
        cx.render_element(markup, &(), state)
    }

    fn is_visible(&self, state: &S) -> bool {
        self.wizard.shown(self.steps, state).is_some()
    }
}

/// The element of the step shown, which holds it.
struct Body<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: &'a Markup,
}

impl<S, C: Children<S>> Component<S> for Body<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let form = cx.path().parent().unwrap_or_else(ComponentPath::root);
        if let Ok(title) = form.child(TITLE) {
            cx.set_attribute("aria-labelledby", &title.markup_id());
        }
        cx.open_tag(markup);
        if let Some((step, _)) = self.wizard.shown(self.steps, state) {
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
        let (step, _) = self.wizard.shown(self.steps, state)?;
        (step.key == id).then(|| Child::borrowed(step.component, step.markup))
    }

    fn for_each_child(
        &self,
        _markup: &Markup,
        state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        match self.wizard.shown(self.steps, state) {
            Some((step, _)) => visit(step.key, Child::borrowed(step.component, step.markup)),
            None => Ok(()),
        }
    }
}

/// A button of the wizard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Previous,
    Next,
    Finish,
}

impl Kind {
    /// The button's id in the form, the name the browser sends.
    fn id(self) -> &'static str {
        match self {
            Kind::Previous => "previous",
            Kind::Next => "next",
            Kind::Finish => "finish",
        }
    }
}

/// A button of the wizard's form: shown as the step shown asks, Previous after the first step, Next before the last
/// one, Finish on it.
struct Button<'a, S, C> {
    wizard: &'a Wizard<S, C>,
    steps: &'a Markup,
    kind: Kind,
}

impl<S, C: Children<S>> Component<S> for Button<'_, S, C> {
    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        let name = cx.field_name();
        cx.set_attribute("name", &name);
        let parts: &[Part] = match self.kind {
            Kind::Previous => &[Part::BUTTON],
            Kind::Next | Kind::Finish => &[Part::BUTTON, Part::BUTTON_PRIMARY],
        };
        let look = self.wizard.look.get(state, cx);
        look::add_classes(cx, &look, parts);
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        cx.render_element(markup, &(), state)
    }

    fn is_visible(&self, state: &S) -> bool {
        let steps = self.wizard.steps(self.steps, state);
        let Some(current) = self.wizard.current(&steps, state) else {
            return false;
        };
        let last = current + 1 == steps.len();
        match self.kind {
            Kind::Previous => current > 0,
            Kind::Next => !last,
            Kind::Finish => last,
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Button(self))
    }
}

impl<S, C: Children<S>> Submitter<S> for Button<'_, S, C> {
    fn validates(&self) -> bool {
        self.kind != Kind::Previous
    }

    fn submit(&self, state: &mut S, cx: &mut EventContext<'_>) {
        if let Err(error) = self.press(state, cx) {
            cx.error(error.to_string());
        }
    }
}

impl<S, C: Children<S>> Button<'_, S, C> {
    /// What the button does once the form let it: see the [module](self).
    fn press(&self, state: &mut S, cx: &mut EventContext<'_>) -> Result<()> {
        let wizard = self.wizard;
        let steps = wizard.steps(self.steps, state);
        let Some(current) = wizard.current(&steps, state) else {
            return Ok(());
        };
        let key = steps[current].key;
        // The button's path is `<wizard>:form:<kind>`.
        let form = cx.path().parent().unwrap_or_else(ComponentPath::root);
        match self.kind {
            Kind::Previous => {
                let mut kept = Vec::new();
                let step = &steps[current];
                let mut at = vec![BODY.to_owned(), key.to_owned()];
                fields(step.component, step.markup, state, &mut at, &mut kept)?;
                // The fields are named after their paths from the outermost form, the button's too (#142).
                let named = |name: &str| sibling_name(&cx.field_name(), name);
                let input: Vec<(String, Vec<String>)> = kept
                    .into_iter()
                    .map(|name| {
                        let values = cx.params().get_all(&named(&name)).map(str::to_owned).collect();
                        (name, values)
                    })
                    .collect();
                let before = current.checked_sub(1).map(|index| steps[index].key);
                drop(steps);
                if let Some(wizard_state) = wizard.state.get_mut(state) {
                    wizard_state.kept.extend(input);
                }
                if let Some(before) = before {
                    wizard.show(state, before)?;
                }
            }
            Kind::Next => {
                drop(steps);
                wizard.forget(state, key);
                // The steps after this one, as the input it took shows them.
                let steps = wizard.steps(self.steps, state);
                let next = steps
                    .iter()
                    .position(|step| step.key == key)
                    .and_then(|index| steps.get(index + 1))
                    .map(|step| step.key);
                drop(steps);
                if let Some(next) = next {
                    wizard.show(state, next)?;
                }
            }
            Kind::Finish => {
                drop(steps);
                wizard.forget(state, key);
                if let Some(handler) = &wizard.on_finish {
                    handler(state, cx);
                }
                return Ok(());
            }
        }
        if let Some(path) = form.parent() {
            cx.add(&path);
        }
        if let Ok(title) = form.child(TITLE) {
            cx.focus(&title);
        }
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

/// Collects the names of the visible and enabled fields in `component`, whose element is `markup`, `at` the path from
/// the form, as the form reads them: with those of a form inside, unless it is independent (#163).
fn fields<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    state: &S,
    at: &mut Vec<String>,
    names: &mut Vec<String>,
) -> Result<()> {
    component.for_each_child(markup, state, &mut |id, child| {
        let inner = child.component();
        if !inner.is_visible(state) || !inner.is_enabled(state) {
            return Ok(());
        }
        at.push(id.to_owned());
        let result = match inner.form_part() {
            Some(FormPart::Form(form)) if form.independent() => Ok(()),
            Some(FormPart::Field(_)) => {
                names.push(at.join(&ComponentPath::SEPARATOR.to_string()));
                fields(inner, child.markup(), state, at, names)
            }
            _ => fields(inner, child.markup(), state, at, names),
        };
        at.pop();
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wizard_s_form_has_its_parts() {
        let form = form_markup();
        let ids: Vec<&str> = form.children().map(Markup::id).collect();
        assert_eq!(ids, ["default", TITLE, "feedback", BODY, "previous", "next", "finish"]);
    }
}

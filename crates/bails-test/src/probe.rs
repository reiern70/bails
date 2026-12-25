//! A form, a field and a button that answer what Bails asks of a component and of a form part unlike the traits'
//! defaults, to check that a component that wraps another forwards every answer (#384, #393).

use std::future::ready;
use std::sync::LazyLock;

use bails::configure::Configure;
use bails::form::{
    FeedbackPanel, Field, FormHandler, FormLimits, FormPart, FormSubmitter, SentTwice, Submitter, ValidationError,
};
use bails::hooks::{EachRow, HookContext, KeptRow, Presence, RowPresence};
use bails::{
    BoxFuture, Child, Component, EventContext, Handle, Markup, PageContext, RenderContext, ResourceBody, Result,
};

/// A form part whose every answer that needs no context differs from the trait's default: a component that wraps it
/// gives it back, or does not forward some method.
///
/// A component that wraps another one and is a form part of its own, with another state, as [`InState`] is, and the
/// record of Advanced Widgets' CRUD panel, implements [`FormHandler`], [`Field`] and [`Submitter`] by calling the
/// wrapped one's. A method it does not write answers the trait's default, and the form then does not see what the
/// wrapped component is: a file field checked as the user types, or a form inside that is independent processed with
/// the one around it. A component that holds another one at its own path, as the panel of a tab does, forwards the
/// methods of [`Component`] in the same way: else a disabled component inside it still gets events. A test of the
/// wrapper wraps each probe, [`Probe::ALL`], and asks [`assert_forwarded_by`](Self::assert_forwarded_by): it fails on
/// the first answer that is the default.
///
/// Its answers, as a component, whatever the state: `false` for [`is_visible`](Component::is_visible) and
/// [`is_enabled`](Component::is_enabled), `true` for [`placeholder`](Component::placeholder), [`is_lazy`](Component::is_lazy) and so for
/// [`has_markup_id`](Component::has_markup_id), `true` for [`carries`](Component::carries) of [`Probe::HANDLE`], the
/// child [`Probe::CLOSED`] for [`for_each_closed_child`](Component::for_each_closed_child) and
/// [`child_ids`](Component::child_ids),
/// `true` for [`hears_presence`](Component::hears_presence), the row [`Probe::ROW`] for
/// [`row_presence`](Component::row_presence), visible and enabled once [configured](Component::configure),
/// [`Probe::TIMERS`] for [`timers`](Component::timers), a panel for [`feedback_panel`](Component::feedback_panel), and [`Probe::BODY`] for the
/// [`resource_body`](Component::resource_body) of every name; as a form part:
///
/// - [`Probe::Form`]: `true` for [`independent`](FormHandler::independent),
///   [`takes_inner_submits`](FormHandler::takes_inner_submits),
///   [`checks_dependents`](FormHandler::checks_dependents) and
///   [`validates_as_typed`](FormHandler::validates_as_typed), [`LIMITS`](Self::LIMITS) for
///   [`limits`](FormHandler::limits), and [`SentTwice::Runs`] for
///   [`sent_twice`](FormHandler::sent_twice);
/// - [`Probe::Field`]: `true` for [`takes_files`](Field::takes_files) and [`always_required`](Field::always_required),
///   [`Probe::MAX_LENGTH`] for
///   [`max_length`](Field::max_length), and `false` for [`keeps_input`](Field::keeps_input);
/// - [`Probe::Button`]: `false` for [`validates`](Submitter::validates), [`Probe::FORM`] for [`form`](Submitter::form), and
///   [`Probe::HANDLE`] for [`form_handle`](Submitter::form_handle);
///
/// and each a [`type_name`](Component::type_name) of its own. A method added to one of these traits, with a default,
/// gets an answer here that is not the default, so every wrapper's test checks it. The methods that need a context,
/// as [`on_event`](Component::on_event), [`loaders`](Component::loaders), [`presence`](Component::presence),
/// [`rendering`](Component::rendering), [`update`](Field::update) and [`validated`](FormHandler::validated), cannot be
/// called without a request: a test of the wrapper in a page checks them.
///
/// It renders nothing, takes no input, and its handlers do nothing.
///
/// ```
/// use bails::{InState, Loaded};
/// use bails_test::Probe;
///
/// for probe in Probe::ALL {
///     probe.assert_forwarded_by(&InState(probe), &Loaded::new((), ()));
/// }
/// ```
///
/// [`InState`]: bails::InState
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// A form.
    Form,
    /// A field.
    Field,
    /// A button.
    Button,
}

impl Probe {
    /// Every probe.
    pub const ALL: [Probe; 3] = [Probe::Form, Probe::Field, Probe::Button];

    /// The event of every probe that submits [`Probe::FORM`].
    pub const EVENT: &str = "probe";

    /// The form [`Probe::Button`] submits, and every probe on [`Probe::EVENT`].
    pub const FORM: &str = "probe:form";

    /// What names every probe, as a field.
    pub const LABEL: &str = "Probe";

    /// The handle every probe carries, which is also that of the form [`Probe::Button`] submits.
    pub const HANDLE: Handle = Handle::new();

    /// The id of the one child every probe holds back, as a closed dialog does.
    pub const CLOSED: &str = "probe-closed";

    /// The most characters each value of [`Probe::Field`] may have.
    pub const MAX_LENGTH: usize = 7;

    /// The key of the one row whose presence every probe hears.
    pub const ROW: &str = "probe-row";

    /// The place of the state a field's probe is bound to.
    pub const PLACE: &str = "place";

    /// The timers of every probe.
    pub const TIMERS: usize = 2;

    /// The limits of a probe that is a form.
    pub const LIMITS: FormLimits = FormLimits {
        body: Some(11),
        files: Some(12),
        file_count: Some(13),
    };

    /// How a probe takes the body of each of its resources.
    pub const BODY: ResourceBody = ResourceBody::streamed().limit(7 * 1024);

    /// Checks that `wrapper`, a component that wraps this probe, gives the probe's every answer that needs no context,
    /// in `state`, a state in which the wrapper reaches the probe.
    ///
    /// # Panics
    ///
    /// When `wrapper` is not the probe's kind of form part, or one of its answers is not the probe's, naming the
    /// method.
    #[track_caller]
    pub fn assert_forwarded_by<S>(self, wrapper: &dyn Component<S>, state: &S) {
        match (self, wrapper.form_part()) {
            (Probe::Form, Some(FormPart::Form(form))) => {
                self.check("FormHandler::independent", form.independent(), true);
                self.check("FormHandler::takes_inner_submits", form.takes_inner_submits(), true);
                self.check("FormHandler::checks_dependents", form.checks_dependents(), true);
                self.check("FormHandler::sent_twice", form.sent_twice(), SentTwice::Runs);
                self.check("FormHandler::limits", form.limits(), Self::LIMITS);
                self.check("FormHandler::validates_as_typed", form.validates_as_typed(), true);
            }
            (Probe::Field, Some(FormPart::Field(field))) => {
                self.check("Field::takes_files", field.takes_files(), true);
                self.check("Field::always_required", field.always_required(), true);
                self.check("Field::bound_to", field.bound_to(state).as_deref(), Some(Self::PLACE));
                self.check("Field::max_length", field.max_length(), Some(Self::MAX_LENGTH));
                self.check("Field::keeps_input", field.keeps_input(), false);
            }
            (Probe::Button, Some(FormPart::Button(button))) => {
                self.check("Submitter::validates", button.validates(), false);
                self.check("Submitter::form", button.form().as_deref(), Some(Self::FORM));
                self.check("Submitter::form_handle", button.form_handle(), Some(Self::HANDLE));
            }
            (_, part) => panic!(
                "the wrapper of the probe {self:?} is {} to a form, not what the probe is",
                match part {
                    Some(FormPart::Form(_)) => "a form",
                    Some(FormPart::Field(_)) => "a field",
                    Some(FormPart::Button(_)) => "a button",
                    None => "nothing",
                }
            ),
        }
        self.check("Component::is_visible", wrapper.is_visible(state), false);
        self.check("Component::is_enabled", wrapper.is_enabled(state), false);
        self.check("Component::is_required", wrapper.is_required(state), true);
        self.check(
            "Component::field_label",
            wrapper.field_label(state),
            Some(Self::LABEL.into()),
        );
        let submitter = wrapper.form_submitter(Self::EVENT);
        let form = submitter.as_ref().and_then(|submitter| submitter.form());
        self.check("Component::form_submitter", form.as_deref(), Some(Self::FORM));
        let form = submitter.as_ref().and_then(|submitter| submitter.form_handle());
        self.check("Component::form_submitter", form, Some(Self::HANDLE));
        let configured = bails::configure::of(wrapper, "probe", state);
        self.check(
            "Component::configure",
            (configured.is_visible(), configured.is_enabled()),
            (true, true),
        );
        self.check("Component::hears_presence", wrapper.hears_presence(), true);
        self.check(
            "Component::row_presence",
            rows_of(wrapper, state),
            vec![Self::ROW.to_owned()],
        );
        self.check("Component::timers", wrapper.timers(), Self::TIMERS);
        self.check("Component::placeholder", wrapper.placeholder(), true);
        self.check("Component::is_lazy", wrapper.is_lazy(), true);
        self.check("Component::has_markup_id", wrapper.has_markup_id(), true);
        self.check("Component::carries", wrapper.carries(Self::HANDLE), true);
        let mut closed = Vec::new();
        wrapper
            .for_each_closed_child(Markup::empty(), state, &mut |id, _| {
                closed.push(id.to_owned());
                Ok(())
            })
            .expect("the probe's closed child");
        self.check(
            "Component::for_each_closed_child",
            closed,
            vec![Self::CLOSED.to_owned()],
        );
        self.check(
            "Component::child_ids",
            wrapper.child_ids(Markup::empty()),
            Some(vec![Self::CLOSED]),
        );
        self.check(
            "Component::control_id",
            wrapper.control_id("bails-probe".into()).as_str(),
            "bails-probe-control",
        );
        self.check("Component::feedback_panel", wrapper.feedback_panel().is_some(), true);
        self.check("Component::resource_body", wrapper.resource_body("upload"), Self::BODY);
        self.check("Component::type_name", wrapper.type_name(), self.name());
    }

    #[track_caller]
    fn check<T: PartialEq + std::fmt::Debug>(self, method: &str, answer: T, probe: T) {
        assert!(
            answer == probe,
            "the wrapper of the probe {self:?} answers `{method}` with {answer:?}, not with the probe's {probe:?}: it \
             does not forward it"
        );
    }

    fn name(self) -> &'static str {
        match self {
            Probe::Form => "bails_test::Probe::Form",
            Probe::Field => "bails_test::Probe::Field",
            Probe::Button => "bails_test::Probe::Button",
        }
    }
}

/// The keys of the rows whose presence `component` hears.
fn rows_of<S>(component: &dyn Component<S>, state: &S) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(rows) = component.row_presence() {
        rows.each_row(state, &mut |key, _| {
            keys.push(key.to_owned());
            Ok(())
        })
        .expect("the probe's rows are read");
    }
    keys
}

impl<S> RowPresence<S> for Probe {
    fn each_row(&self, _state: &S, row: &mut EachRow<'_>) -> Result<()> {
        row(Self::ROW, Vec::new())
    }

    fn presence(&self, _state: &S, _row: &KeptRow, _presence: Presence, _cx: &mut HookContext<'_>) {}
}

impl<S> Component<S> for Probe {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn is_visible(&self, _state: &S) -> bool {
        false
    }

    fn is_enabled(&self, _state: &S) -> bool {
        false
    }

    fn is_required(&self, _state: &S) -> bool {
        true
    }

    fn field_label(&self, _state: &S) -> Option<bails::form::MessageText> {
        Some(Self::LABEL.into())
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, S>> {
        (event == Self::EVENT).then(|| FormSubmitter::new(*self))
    }

    fn configure(&self, _state: &S, configure: &mut Configure) {
        configure.set_visible(true);
        configure.set_enabled(true);
    }

    fn hears_presence(&self) -> bool {
        true
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<S>> {
        Some(self)
    }

    fn timers(&self) -> usize {
        Self::TIMERS
    }

    fn placeholder(&self) -> bool {
        true
    }

    fn carries(&self, handle: Handle) -> bool {
        handle == Self::HANDLE
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        visit(Self::CLOSED, Child::borrowed(self, markup))
    }

    fn child_ids(&self, _markup: &Markup) -> Option<Vec<&'static str>> {
        Some(vec![Self::CLOSED])
    }

    fn control_id(&self, id: String) -> String {
        format!("{id}-control")
    }

    fn is_lazy(&self) -> bool {
        true
    }

    fn resource_body(&self, _name: &str) -> ResourceBody {
        Self::BODY
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(match self {
            Probe::Form => FormPart::Form(self),
            Probe::Field => FormPart::Field(self),
            Probe::Button => FormPart::Button(self),
        })
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        static PANEL: LazyLock<FeedbackPanel> = LazyLock::new(FeedbackPanel::next_page);
        Some(&PANEL)
    }

    fn type_name(&self) -> &'static str {
        self.name()
    }
}

impl<S> FormHandler<S> for Probe {
    fn validate(&self, _state: &S, _cx: &PageContext<'_>) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit<'a>(&'a self, _state: &'a mut S, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }

    fn independent(&self) -> bool {
        true
    }

    fn takes_inner_submits(&self) -> bool {
        true
    }

    fn checks_dependents(&self) -> bool {
        true
    }

    fn sent_twice(&self) -> SentTwice {
        SentTwice::Runs
    }

    fn limits(&self) -> FormLimits {
        Self::LIMITS
    }

    fn validates_as_typed(&self) -> bool {
        true
    }
}

impl<S> Field<S> for Probe {
    fn bound_to(&self, _state: &S) -> Option<String> {
        Some(Self::PLACE.to_owned())
    }

    fn always_required(&self) -> bool {
        true
    }

    fn update<'a>(
        &'a self,
        _input: &'a [String],
        _state: &'a mut S,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(Ok(())))
    }

    fn takes_files(&self) -> bool {
        true
    }

    fn max_length(&self) -> Option<usize> {
        Some(Self::MAX_LENGTH)
    }

    fn keeps_input(&self) -> bool {
        false
    }
}

impl<S> Submitter<S> for Probe {
    fn form(&self) -> Option<String> {
        Some(Self::FORM.to_owned())
    }

    fn form_handle(&self) -> Option<Handle> {
        Some(Self::HANDLE)
    }

    fn validates(&self) -> bool {
        false
    }

    fn submit<'a>(&'a self, _state: &'a mut S, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }
}

//! The probe of the form traits (#384) and of `Component` (#393) finds a wrapper that does not forward an answer of
//! what it wraps.

use std::future::ready;

use bails::configure::Configure;
use bails::form::{
    FeedbackPanel, Field, FormHandler, FormLimits, FormPart, FormSubmitter, SentTwice, Submitter, ValidationError,
};
use bails::hooks::RowPresence;
use bails::{
    BoxFuture, Child, Component, EventContext, Handle, Markup, PageContext, RenderContext, ResourceBody, Result,
};
use bails_test::Probe;

/// A wrapper that forwards the form's answers, or leaves them to the traits' defaults, the component's, and its type's
/// name, or not.
struct Wrapper {
    inner: Probe,
    forwards: bool,
    shows: bool,
    names: bool,
}

impl Wrapper {
    fn part(&self) -> FormPart<'_, ()> {
        Component::<()>::form_part(&self.inner).expect("a probe is a form part")
    }
}

impl Component<()> for Wrapper {
    fn render(&self, markup: &Markup, state: &(), cx: &mut RenderContext<'_>) -> Result<()> {
        self.inner.render(markup, state, cx)
    }

    fn is_visible(&self, state: &()) -> bool {
        !self.shows || self.inner.is_visible(state)
    }

    fn form_submitter(&self, event: &str) -> Option<FormSubmitter<'_, ()>> {
        self.inner.form_submitter(event).filter(|_| self.shows)
    }

    fn is_enabled(&self, state: &()) -> bool {
        !self.shows || self.inner.is_enabled(state)
    }

    fn is_required(&self, state: &()) -> bool {
        self.shows && self.inner.is_required(state)
    }

    fn field_label(&self, state: &()) -> Option<bails::form::MessageText> {
        self.inner.field_label(state).filter(|_| self.shows)
    }

    fn configure(&self, state: &(), configure: &mut Configure) {
        if self.shows {
            self.inner.configure(state, configure);
        }
    }

    fn hears_presence(&self) -> bool {
        self.shows && Component::<()>::hears_presence(&self.inner)
    }

    fn row_presence(&self) -> Option<&dyn RowPresence<()>> {
        self.inner.row_presence().filter(|_| self.shows)
    }

    fn timers(&self) -> usize {
        if self.shows {
            Component::<()>::timers(&self.inner)
        } else {
            0
        }
    }

    fn placeholder(&self) -> bool {
        self.shows && Component::<()>::placeholder(&self.inner)
    }

    fn is_lazy(&self) -> bool {
        self.shows && Component::<()>::is_lazy(&self.inner)
    }

    fn carries(&self, handle: Handle) -> bool {
        self.shows && Component::<()>::carries(&self.inner, handle)
    }

    fn for_each_closed_child(
        &self,
        markup: &Markup,
        state: &(),
        visit: &mut dyn FnMut(&str, Child<'_, ()>) -> Result<()>,
    ) -> Result<()> {
        if self.shows {
            self.inner.for_each_closed_child(markup, state, visit)
        } else {
            Ok(())
        }
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        Component::<()>::child_ids(&self.inner, markup).filter(|_| self.shows)
    }

    fn feedback_panel(&self) -> Option<&FeedbackPanel> {
        Component::<()>::feedback_panel(&self.inner).filter(|_| self.shows)
    }

    fn control_id(&self, id: String) -> String {
        if self.shows {
            Component::<()>::control_id(&self.inner, id)
        } else {
            id
        }
    }

    fn resource_body(&self, name: &str) -> ResourceBody {
        if self.shows {
            Component::<()>::resource_body(&self.inner, name)
        } else {
            ResourceBody::whole()
        }
    }

    fn form_part(&self) -> Option<FormPart<'_, ()>> {
        Some(match self.part() {
            FormPart::Form(_) => FormPart::Form(self),
            FormPart::Field(_) => FormPart::Field(self),
            FormPart::Button(_) => FormPart::Button(self),
        })
    }

    fn type_name(&self) -> &'static str {
        if self.names {
            Component::<()>::type_name(&self.inner)
        } else {
            std::any::type_name::<Self>()
        }
    }
}

impl FormHandler<()> for Wrapper {
    fn validate(&self, _state: &(), _cx: &PageContext<'_>) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit<'a>(&'a self, _state: &'a mut (), _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }

    fn independent(&self) -> bool {
        matches!(self.part(), FormPart::Form(form) if self.forwards && form.independent())
    }

    fn takes_inner_submits(&self) -> bool {
        matches!(self.part(), FormPart::Form(form) if self.forwards && form.takes_inner_submits())
    }

    fn checks_dependents(&self) -> bool {
        matches!(self.part(), FormPart::Form(form) if self.forwards && form.checks_dependents())
    }

    fn sent_twice(&self) -> SentTwice {
        match self.part() {
            FormPart::Form(form) if self.forwards => form.sent_twice(),
            _ => SentTwice::default(),
        }
    }

    fn limits(&self) -> FormLimits {
        match self.part() {
            FormPart::Form(form) if self.forwards => form.limits(),
            _ => FormLimits::default(),
        }
    }

    fn validates_as_typed(&self) -> bool {
        matches!(self.part(), FormPart::Form(form) if self.forwards && form.validates_as_typed())
    }
}

impl Field<()> for Wrapper {
    fn update<'a>(
        &'a self,
        _input: &'a [String],
        _state: &'a mut (),
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>> {
        Box::pin(ready(Ok(())))
    }

    fn always_required(&self) -> bool {
        matches!(self.part(), FormPart::Field(field) if self.forwards && field.always_required())
    }

    fn bound_to(&self, state: &()) -> Option<String> {
        match self.part() {
            FormPart::Field(field) if self.forwards => field.bound_to(state),
            _ => None,
        }
    }

    fn takes_files(&self) -> bool {
        matches!(self.part(), FormPart::Field(field) if self.forwards && field.takes_files())
    }

    fn max_length(&self) -> Option<usize> {
        match self.part() {
            FormPart::Field(field) if self.forwards => field.max_length(),
            _ => None,
        }
    }

    fn keeps_input(&self) -> bool {
        !matches!(self.part(), FormPart::Field(field) if self.forwards && !field.keeps_input())
    }
}

impl Submitter<()> for Wrapper {
    fn form(&self) -> Option<String> {
        match self.part() {
            FormPart::Button(button) if self.forwards => button.form(),
            _ => None,
        }
    }

    fn form_handle(&self) -> Option<Handle> {
        match self.part() {
            FormPart::Button(button) if self.forwards => button.form_handle(),
            _ => None,
        }
    }

    fn validates(&self) -> bool {
        match self.part() {
            FormPart::Button(button) if self.forwards => button.validates(),
            _ => true,
        }
    }

    fn submit<'a>(&'a self, _state: &'a mut (), _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(std::future::ready(()))
    }
}

fn check(probe: Probe, forwards: bool, shows: bool, names: bool) {
    let wrapper = Wrapper {
        inner: probe,
        forwards,
        shows,
        names,
    };
    probe.assert_forwarded_by(&wrapper, &());
}

#[test]
fn a_wrapper_that_forwards_every_answer_passes() {
    for probe in Probe::ALL {
        check(probe, true, true, true);
    }
}

#[test]
#[should_panic(expected = "answers `FormHandler::independent` with false, not with the probe's true")]
fn a_form_that_answers_the_default_fails() {
    check(Probe::Form, false, true, true);
}

#[test]
#[should_panic(expected = "answers `Field::takes_files` with false, not with the probe's true")]
fn a_field_that_answers_the_default_fails() {
    check(Probe::Field, false, true, true);
}

#[test]
#[should_panic(expected = "answers `Submitter::validates` with true, not with the probe's false")]
fn a_button_that_answers_the_default_fails() {
    check(Probe::Button, false, true, true);
}

#[test]
#[should_panic(expected = "answers `Component::is_visible` with true, not with the probe's false")]
fn a_wrapper_that_answers_the_component_s_default_fails() {
    check(Probe::Button, true, false, true);
}

#[test]
#[should_panic(expected = "answers `Component::type_name` with \"probe::Wrapper\"")]
fn a_wrapper_that_gives_its_own_type_s_name_fails() {
    check(Probe::Field, true, true, false);
}

#[test]
#[should_panic(expected = "the wrapper of the probe Field is nothing to a form")]
fn a_wrapper_that_is_no_form_part_fails() {
    struct Nothing;
    impl Component<()> for Nothing {
        fn render(&self, _markup: &Markup, _state: &(), _cx: &mut RenderContext<'_>) -> Result<()> {
            Ok(())
        }
    }
    Probe::Field.assert_forwarded_by(&Nothing, &());
}

/// The methods of `Component` the probe does not check: those that need a request's context, which a test of the
/// wrapper in a page checks, those about its children, of which it has none, and `deaf` and `is_deaf`,
/// which a component that hears its presence answers as the default does, `loadless` and `is_loadless`, which one that
/// loads does, and `handleless` and `is_handleless`, which one that carries a handle does.
const NOT_PROBED: [&str; 19] = [
    "render",
    "loaders",
    "deaf",
    "is_deaf",
    "loadless",
    "is_loadless",
    "handleless",
    "is_handleless",
    "presence",
    "rendering",
    "child",
    "find_children",
    "for_each_child",
    "on_event",
    "on_announcement",
    "on_resource",
    "head",
    "form_part",
    "provide",
];

#[test]
fn every_method_of_a_component_is_probed_or_said_not_to_be() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let read = |file: &str| std::fs::read_to_string(crates.join(file)).unwrap();
    let component = read("bails/src/component.rs");
    let probe = read("bails-test/src/probe.rs");
    let (_, declared) = component.split_once("pub trait Component<S>").unwrap();
    let (declared, _) = declared.split_once("\n}\n").unwrap();
    let methods: Vec<&str> = declared
        .lines()
        .filter_map(|line| line.strip_prefix("    fn "))
        .filter_map(|line| line.split(['(', '<']).next())
        .collect();
    assert!(methods.contains(&"is_visible"), "the methods of the trait are found");
    for method in &methods {
        let probed = probe.contains(&format!("\"Component::{method}\""));
        assert!(
            probed != NOT_PROBED.contains(method),
            "`Component::{method}` is either checked by `Probe::assert_forwarded_by` or in `NOT_PROBED`"
        );
    }
    for method in NOT_PROBED {
        assert!(methods.contains(&method), "`Component` has no `{method}`");
    }
}

//! A form, a field and a button that answer what Bails asks of a form part unlike the traits' defaults, to check that
//! a component that wraps another forwards every answer (#384).

use std::future::ready;

use bails::form::{Field, FormHandler, FormPart, Submitter, ValidationError};
use bails::{BoxFuture, Component, EventContext, Markup, PageContext, RenderContext, Result};

/// A form part whose every answer that needs no state differs from the trait's default: a component that wraps it
/// gives it back, or does not forward some method.
///
/// A component that wraps another one and is a form part of its own, with another state, as [`InState`] is, and the
/// record of Advanced Widgets' CRUD panel, implements [`FormHandler`], [`Field`] and [`Submitter`] by calling the
/// wrapped one's. A method it does not write answers the trait's default, and the form then does not see what the
/// wrapped component is: a file field checked as the user types, or a form inside that is independent processed with
/// the one around it. A test of the wrapper wraps each probe, [`Probe::ALL`], and asks
/// [`assert_forwarded_by`](Self::assert_forwarded_by): it fails on the first answer that is the default.
///
/// Its answers:
///
/// - [`Probe::Form`]: `true` for [`independent`](FormHandler::independent) and
///   [`validates_as_typed`](FormHandler::validates_as_typed);
/// - [`Probe::Field`]: `true` for [`takes_files`](Field::takes_files), and [`Probe::MAX_LENGTH`] for
///   [`max_length`](Field::max_length);
/// - [`Probe::Button`]: `false` for [`validates`](Submitter::validates);
///
/// and each a [`type_name`](Component::type_name) of its own. A method added to one of these traits, with a default,
/// gets an answer here that is not the default, so every wrapper's test checks it. The methods that need a context,
/// as [`update`](Field::update) and [`validated`](FormHandler::validated), cannot be called without a request: a test
/// of the wrapper in a page checks them.
///
/// It renders nothing, takes no input, and its handlers do nothing.
///
/// ```
/// use bails::{InState, Loaded};
/// use bails_test::Probe;
///
/// for probe in Probe::ALL {
///     probe.assert_forwarded_by::<Loaded<(), ()>>(&InState(probe));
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

    /// The most characters each value of [`Probe::Field`] may have.
    pub const MAX_LENGTH: usize = 7;

    /// Checks that `wrapper`, a component that wraps this probe, gives the probe's every answer that needs no state.
    ///
    /// # Panics
    ///
    /// When `wrapper` is not the probe's kind of form part, or one of its answers is not the probe's, naming the
    /// method.
    #[track_caller]
    pub fn assert_forwarded_by<S>(self, wrapper: &dyn Component<S>) {
        match (self, wrapper.form_part()) {
            (Probe::Form, Some(FormPart::Form(form))) => {
                self.check("FormHandler::independent", form.independent(), true);
                self.check("FormHandler::validates_as_typed", form.validates_as_typed(), true);
            }
            (Probe::Field, Some(FormPart::Field(field))) => {
                self.check("Field::takes_files", field.takes_files(), true);
                self.check("Field::max_length", field.max_length(), Some(Self::MAX_LENGTH));
            }
            (Probe::Button, Some(FormPart::Button(button))) => {
                self.check("Submitter::validates", button.validates(), false);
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

impl<S> Component<S> for Probe {
    fn render(&self, _markup: &Markup, _state: &S, _cx: &mut RenderContext<'_>) -> Result<()> {
        Ok(())
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(match self {
            Probe::Form => FormPart::Form(self),
            Probe::Field => FormPart::Field(self),
            Probe::Button => FormPart::Button(self),
        })
    }

    fn type_name(&self) -> &'static str {
        self.name()
    }
}

impl<S> FormHandler<S> for Probe {
    fn validate(&self, _state: &S) -> Vec<ValidationError> {
        Vec::new()
    }

    fn submit(&self, _state: &mut S, _cx: &mut EventContext<'_>) {}

    fn independent(&self) -> bool {
        true
    }

    fn validates_as_typed(&self) -> bool {
        true
    }
}

impl<S> Field<S> for Probe {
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
}

impl<S> Submitter<S> for Probe {
    fn validates(&self) -> bool {
        false
    }

    fn submit(&self, _state: &mut S, _cx: &mut EventContext<'_>) {}
}

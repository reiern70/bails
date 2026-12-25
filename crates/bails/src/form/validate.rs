//! Validation: why a field's input is refused ([`ValidationError`]), the [`Validator`]s of fields and forms, the
//! built-in ones, and their default messages.

use std::borrow::Cow;
use std::sync::{LazyLock, Mutex, PoisonError};

use super::bounds::{TextBounds, on_step};
use super::{Bounds, Dependencies, Rules};
use crate::handle::{self, Address, Handle};
use crate::model::Lens;
use crate::text::Scope;
use crate::{Arg, Args, BoxFuture, ComponentPath, Language, PageContext, Result, Texts, TextsBuilder};

/// The messages of the built-in validators and converters, then those of the file fields (#177), in each language they
/// are written in (#258).
const TEXTS: &[(&str, [&str; 2])] = &[
    (
        "en",
        [
            include_str!("../../texts/form/en.ftl"),
            include_str!("../../texts/files/en.ftl"),
        ],
    ),
    (
        "de",
        [
            include_str!("../../texts/form/de.ftl"),
            include_str!("../../texts/files/de.ftl"),
        ],
    ),
    (
        "es",
        [
            include_str!("../../texts/form/es.ftl"),
            include_str!("../../texts/files/es.ftl"),
        ],
    ),
    (
        "fr",
        [
            include_str!("../../texts/form/fr.ftl"),
            include_str!("../../texts/files/fr.ftl"),
        ],
    ),
];

/// The languages the form messages are written in: `en`, `de`, `es` and `fr`.
pub fn form_text_languages() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|(language, _)| *language)
}

/// Adds Bails' form messages, those of the built-in validators and converters and of the file fields, to an
/// application's texts.
///
/// ```
/// use bails::form::FormTextsExt;
///
/// let texts = bails::Texts::builder()
///     .add("en", "title = Orders")
///     .add("es", "title = Pedidos\nrequired = Escriba { $label }.")
///     .form_texts(&["en", "es"])
///     .default_language("en")
///     .build()
///     .unwrap();
/// texts.check().unwrap();
/// ```
pub trait FormTextsExt {
    /// Adds the form messages in each of `languages` that they are written in ([`form_text_languages`]), as
    /// `["en", "es"]`, under the application's texts in that language: a key the application writes itself wins. It
    /// writes them all in its other languages, which [`Texts::check`] finds lacking.
    fn form_texts(self, languages: &[&str]) -> Self;
}

impl FormTextsExt for TextsBuilder {
    fn form_texts(mut self, languages: &[&str]) -> Self {
        for (language, sources) in TEXTS {
            if languages.contains(language) {
                for ftl in sources {
                    self = self.add_built_in(language, ftl);
                }
            }
        }
        self
    }
}

/// The default messages, in English: what a field shows when the application's texts have no text of the key.
static DEFAULTS: LazyLock<Texts> = LazyLock::new(|| {
    Texts::builder()
        .form_texts(&["en"])
        .build()
        .expect("the default messages are valid Fluent")
});

/// The default message `key` with `args`; `None` when there is no such default message.
pub(crate) fn default_message(key: &str, args: &Args) -> Result<Option<String>> {
    DEFAULTS.try_find(
        &Language::default(),
        &Language::default(),
        &Scope::default(),
        &ComponentPath::root(),
        key,
        Some(args),
    )
}

/// Why the input of a field, or of a form, is refused: the key of the message's text with its arguments, or a text
/// as it is; and, for a form's validator, the component the message is about.
///
/// The message's text is looked up as every text is (#11), for the field: in the application's texts
/// (`form-name-required`, then `required`), else among Bails' default messages, in English. Its arguments always hold
/// `label`, the field's [label](crate::ComponentExt::label) (or its text `label`, or its id), and `input`, what the field was sent.
///
/// ```
/// use bails::form::ValidationError;
///
/// fn even(number: &u32) -> Result<(), ValidationError> {
///     if number % 2 == 0 {
///         Ok(())
///     } else {
///         Err(ValidationError::new("not-even").with("number", *number))
///     }
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationError {
    text: Text,
    args: Args,
    named: Vec<(Cow<'static, str>, Named)>,
    /// Boxed, as few errors name one, so that a `Result` with an error stays small.
    at: Option<Box<Spot>>,
    /// The error [`and`](Self::and) added, with the one added after it.
    more: Option<Box<ValidationError>>,
}

#[derive(Clone, Debug, PartialEq)]
enum Text {
    Key(Cow<'static, str>),
    Literal(String),
}

/// What an argument found in the page's language is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Named {
    /// The text of the key.
    Text(Cow<'static, str>),
    /// The label of a component of the form.
    Label(Spot),
}

/// A component of a form that its validator names. The form finds it when it processes the error, as the validator sees
/// no tree.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Spot {
    /// The one at the path from the form.
    Path(String),
    /// The one that carries the handle (#1375), of several the one nearest to the component at the path `near` from the
    /// form, the form itself when there is none.
    Handle { handle: Handle, near: Option<String> },
    /// The field bound to the place of the state (#1587), else to the nearest place around it, else the form itself.
    Place(String),
}

impl Spot {
    pub(super) fn of(component: impl handle::Named) -> Self {
        match component.address() {
            Address::Path(path) => Self::Path(path),
            Address::Handle(handle) => Self::Handle { handle, near: None },
        }
    }

    /// The same component, of a validator whose paths are from the component at `prefix`, the form itself when empty.
    pub(super) fn within(&mut self, prefix: &str) {
        if prefix.is_empty() {
            return;
        }
        let separator = ComponentPath::SEPARATOR;
        match self {
            Self::Path(path) => *path = format!("{prefix}{separator}{path}"),
            Self::Handle { near: Some(near), .. } => *near = format!("{prefix}{separator}{near}"),
            Self::Handle { near, .. } => *near = Some(prefix.to_owned()),
            Self::Place(_) => {}
        }
    }
}

impl ValidationError {
    /// An error whose message is the text `key`; the module's documentation lists the keys of the built-in
    /// validators and converters.
    pub fn new(key: impl Into<Cow<'static, str>>) -> Self {
        Self {
            text: Text::Key(key.into()),
            args: Args::new(),
            named: Vec::new(),
            at: None,
            more: None,
        }
    }

    /// An error whose message is `text`, as it is: for an application without texts.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Text::Literal(text.into()),
            args: Args::new(),
            named: Vec::new(),
            at: None,
            more: None,
        }
    }

    /// The same error, with the argument `name` of its text set to `value`.
    pub fn with(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Self {
        self.args.set(name, value);
        self
    }

    /// The same error, with the argument `name` of its text set to the text `key` in the page's language, looked up for
    /// the component the error is about.
    pub fn with_text(mut self, name: impl Into<Cow<'static, str>>, key: impl Into<Cow<'static, str>>) -> Self {
        self.named.push((name.into(), Named::Text(key.into())));
        self
    }

    /// The same error, of a form's validator, with the argument `name` of its text set to the label of the component at
    /// `path` from the form, in the page's language: its own [label](crate::ComponentExt::label), else its text `label`,
    /// or its id when it has none. A [`Handle`] in place of the path names the component that carries it (#1375), as for
    /// [`at`](Self::at).
    pub fn with_label(mut self, name: impl Into<Cow<'static, str>>, path: impl handle::Named) -> Self {
        self.named.push((name.into(), Named::Label(Spot::of(path))));
        self
    }

    /// The error, and `other` after it (#1162): a validator that finds several things wrong reports them all, as
    /// Wicket's `IValidatable.error` called more than once. Each has its own message, in this order, and, in a form's
    /// validator, its own [`at`](Self::at). What the other methods set or tell is of the first alone.
    ///
    /// ```
    /// use bails::form::ValidationError;
    ///
    /// let both = ValidationError::new("too-plain").and(ValidationError::new("needs-a-digit"));
    /// ```
    pub fn and(mut self, other: ValidationError) -> Self {
        let mut last = &mut self.more;
        while let Some(error) = last {
            last = &mut error.more;
        }
        *last = Some(Box::new(other));
        self
    }

    /// The same error, with what `write` gives in place of each moment, a `DateTime<Utc>`, among its arguments, and
    /// those of the errors [`and`](Self::and) added (#1543): for a field that shows moments on the clock of a time
    /// zone, which its validators do not know.
    ///
    /// ```
    /// use bails::form::ValidationError;
    /// use chrono::{DateTime, FixedOffset, Utc};
    ///
    /// let opening: DateTime<Utc> = "2026-12-31T14:30:00Z".parse().unwrap();
    /// let zone = FixedOffset::east_opt(3600).unwrap();
    /// let error = ValidationError::new("too-small").with("min", opening);
    /// let shown = error.with_moments(|moment| moment.with_timezone(&zone).naive_local());
    ///
    /// let local = opening.with_timezone(&zone).naive_local();
    /// assert_eq!(shown, ValidationError::new("too-small").with("min", local));
    /// ```
    #[cfg(feature = "chrono")]
    pub fn with_moments<A: Into<Arg>>(mut self, write: impl Fn(chrono::DateTime<chrono::Utc>) -> A) -> Self {
        let write = |moment| write(moment).into();
        let mut next = Some(&mut self);
        while let Some(error) = next {
            error.args.write_moments(&write);
            next = error.more.as_deref_mut();
        }
        self
    }

    /// What a validator that found `errors` gives: `Ok` when there are none, else the first [and](Self::and) the others
    /// (#1162).
    ///
    /// ```
    /// use bails::form::{Length, ValidationError, Validator};
    ///
    /// fn strong(password: &String) -> Result<(), ValidationError> {
    ///     let digit = password.chars().any(|c| c.is_ascii_digit());
    ///     ValidationError::all(
    ///         Length::min(12)
    ///             .validate(password)
    ///             .err()
    ///             .into_iter()
    ///             .chain((!digit).then(|| ValidationError::new("needs-a-digit"))),
    ///     )
    /// }
    /// # assert!(strong(&"short".to_owned()).is_err());
    /// # assert!(strong(&"long enough 1".to_owned()).is_ok());
    /// ```
    pub fn all(errors: impl IntoIterator<Item = ValidationError>) -> Result<(), ValidationError> {
        errors.into_iter().reduce(Self::and).map_or(Ok(()), Err)
    }

    /// The error alone, then each of those [`and`](Self::and) added.
    pub(crate) fn split(mut self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut more = self.more.take();
        errors.push(self);
        while let Some(mut error) = more {
            more = error.more.take();
            errors.push(*error);
        }
        errors
    }

    /// The same error, of a validator whose paths are from the component at `prefix`: those of [`at`](Self::at) and
    /// [`with_label`](Self::with_label) are from the form then, and a handle names the component nearest to `prefix`.
    pub fn within(mut self, prefix: &str) -> Self {
        let labels = self.named.iter_mut().filter_map(|(_, named)| match named {
            Named::Label(spot) => Some(spot),
            Named::Text(_) => None,
        });
        for spot in labels.chain(self.at.as_deref_mut()) {
            spot.within(prefix);
        }
        self.more = self.more.map(|error| Box::new(error.within(prefix)));
        self
    }

    /// The same error, about the component at `path` from the form: what a form's validator, which checks several
    /// fields, says of one of them, `to` or `dates:to`. Without it, a form's error is about the form itself. A field's
    /// own error is always about the field.
    ///
    /// A [`Handle`] in place of the path, `at(&to)`, names the component inside the form that carries it (#1375), wherever
    /// it is: of several, the one nearest to the form the validator is of, where two as near are an error. The form looks
    /// for it when it refuses the input; none inside the form fails the submit with an error of kind
    /// [`Internal`](crate::ErrorKind::Internal).
    pub fn at(mut self, path: impl handle::Named) -> Self {
        self.at = Some(Box::new(Spot::of(path)));
        self
    }

    /// The same error, about the place `place` of the state the validator checks, as [`Lens::place`] calls it,
    /// `address.street` or `lines[0].quantity` (#1587): of a form's validator that knows the data, not the form. It goes
    /// to the first field of the form bound to that place; else to one bound to the nearest place around it, as a
    /// [`FieldPanel`](super::FieldPanel) of the address; else to the form, with the name of the place as its `$label`.
    pub fn at_place(mut self, place: impl Into<String>) -> Self {
        self.at = Some(Box::new(Spot::Place(place.into())));
        self
    }

    /// The key of the message's text; `None` for a [text](Self::text) as it is.
    pub fn key(&self) -> Option<&str> {
        match &self.text {
            Text::Key(key) => Some(key),
            Text::Literal(_) => None,
        }
    }

    /// The arguments of the message's text.
    pub fn args(&self) -> &Args {
        &self.args
    }

    /// The path from the form of the component the error is about, as [`at`](Self::at) set it; `None` for one named by
    /// its [`handle`](Self::handle).
    pub fn path(&self) -> Option<&str> {
        match self.at.as_deref() {
            Some(Spot::Path(path)) => Some(path),
            Some(Spot::Handle { .. } | Spot::Place(_)) | None => None,
        }
    }

    /// The handle of the component the error is about, as [`at`](Self::at) set it (#1375).
    pub fn handle(&self) -> Option<Handle> {
        match self.at.as_deref() {
            Some(Spot::Handle { handle, .. }) => Some(*handle),
            Some(Spot::Path(_) | Spot::Place(_)) | None => None,
        }
    }

    /// The place of the state the error is about, as [`at_place`](Self::at_place) set it (#1587).
    pub fn place(&self) -> Option<&str> {
        match self.at.as_deref() {
            Some(Spot::Place(place)) => Some(place),
            Some(Spot::Path(_) | Spot::Handle { .. }) | None => None,
        }
    }

    /// The component the error is about, when it names one.
    pub(crate) fn spot(&self) -> Option<&Spot> {
        self.at.as_deref()
    }

    /// The same error, whose `$label` is the last name of `place`, unless it has one or is about the whole state.
    pub(crate) fn labelled_by_place(self, place: &str) -> Self {
        let has =
            self.args.iter().any(|(name, _)| name == "label") || self.named.iter().any(|(name, _)| name == "label");
        match place.rsplit(['.', '[', ']']).find(|name| !name.is_empty()) {
            Some(name) if !has => self.with("label", name),
            _ => self,
        }
    }

    /// The arguments found in the page's language.
    pub(crate) fn named(&self) -> &[(Cow<'static, str>, Named)] {
        &self.named
    }

    /// The text `key` of a built-in check.
    pub(crate) fn required() -> Self {
        Self::new("required")
    }

    /// The literal text, when the error has one.
    pub(crate) fn literal(&self) -> Option<&str> {
        match &self.text {
            Text::Key(_) => None,
            Text::Literal(text) => Some(text),
        }
    }
}

/// Checks a value: a field's converted input, or, for a form's validator, the page's state with the form's input
/// written into it.
///
/// Any `Fn(&T) -> Result<(), ValidationError>` is a validator; Bails brings [`Length`], [`Range`], [`Email`], [`Url`],
/// the form's [`Equal`] and, with the `regex` feature, [`Pattern`].
pub trait Validator<T: ?Sized>: Send + Sync {
    /// `Ok` when `value` passes; else why not, for [several](ValidationError::all) reasons at times.
    fn validate(&self, value: &T) -> Result<(), ValidationError>;

    /// As [`validate`](Self::validate), which it calls by default, for a field whose input is being read with `cx`: a
    /// validator that checks against a value the components around the field give reads it with
    /// [`PageContext::given`] (#347). A field calls it for its validators; a form calls `validate` for its own.
    ///
    /// ```
    /// use bails::PageContext;
    /// use bails::form::{Range, ValidationError, Validator};
    ///
    /// /// The most a component lets the numbers inside it be.
    /// struct Limit(u32);
    ///
    /// /// At most the [`Limit`] given around the field; any number without one.
    /// struct WithinLimit;
    ///
    /// impl Validator<u32> for WithinLimit {
    ///     fn validate(&self, _number: &u32) -> Result<(), ValidationError> {
    ///         Ok(())
    ///     }
    ///
    ///     fn validate_in(&self, number: &u32, cx: &PageContext<'_>) -> Result<(), ValidationError> {
    ///         cx.given::<Limit>()
    ///             .map_or(Ok(()), |limit| Range::max(limit.0).validate(number))
    ///     }
    /// }
    /// ```
    fn validate_in(&self, value: &T, cx: &PageContext<'_>) -> Result<(), ValidationError> {
        let _ = cx;
        self.validate(value)
    }

    /// The bounds it keeps the value between, which a [`TextField`](crate::TextField) writes into its element (#1159),
    /// so the browser keeps them too: those of a [`Range`] and a [`StepRange`]; none by default.
    fn bounds(&self) -> Bounds<T>
    where
        T: Sized,
    {
        Bounds::default()
    }

    /// The length and the pattern it keeps a text to, which a text's field writes into its element (#1396), so the
    /// browser keeps them too: those of a [`Length`] and, with the `regex` feature, a [`Pattern`]; none by default.
    fn text_bounds(&self) -> TextBounds {
        TextBounds::default()
    }

    /// For a form's validator, the constraints it checks, which the form's fields write into their elements (#1587):
    /// those of a type that is [`Constrained`](super::Constrained); none by default.
    fn rules(&self, state: &T) -> Option<Rules> {
        let _ = state;
        None
    }

    /// For a form's validator, the fields it reads (#1580): the form asks it once those passed, whatever its other
    /// fields did; see [`Depending`](super::Depending), which names them for any validator. None by default: it is then
    /// asked once every field of the form passed. A field's own validators need none.
    fn depends_on(&self, state: &T) -> Dependencies {
        let _ = state;
        Dependencies::default()
    }
}

impl<T: ?Sized, F> Validator<T> for F
where
    F: Fn(&T) -> Result<(), ValidationError> + Send + Sync,
{
    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        self(value)
    }
}

/// A validator that awaits, as one that asks the database whether a name is taken (#1151). `check` gets the value and
/// the request's context and gives the future that checks: it takes with it what it needs of both, as a clone of the
/// value and of the pool among the request's [extensions](PageContext::extension).
///
/// Every field, and a form, takes one as any validator. The form awaits it once every other validator of the field, or
/// of the form, passed, and in their order; the first of a field that fails gives its error. It runs whenever the
/// others do: on a submit, on [`on_update`](crate::ComponentExt::on_update), and in a
/// [validating](crate::Form::validating) form at every pause in the typing.
///
/// Asked outside a form or a field's Ajax behavior, where nothing would await it, it refuses the value.
///
/// ```
/// use bails::form::{Awaiting, Length, ValidationError};
/// use bails::{PageContext, TextField, lens};
///
/// #[derive(Clone)]
/// struct Users;
///
/// impl Users {
///     async fn has(&self, name: &str) -> bool {
///         name == "root"
///     }
/// }
///
/// struct Signup {
///     name: String,
/// }
///
/// let name = TextField::new(lens!(Signup => name))
///     .validator(Length::min(3))
///     .validator(Awaiting::new(|name: &String, cx: &PageContext<'_>| {
///         let (name, users) = (name.clone(), cx.extension::<Users>().cloned());
///         async move {
///             match users {
///                 Some(users) if !users.has(&name).await => Ok(()),
///                 _ => Err(ValidationError::new("name-taken")),
///             }
///         }
///     }));
/// # fn of<C: bails::Component<Signup>>(_: C) {}
/// # of(name);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Awaiting<F>(F);

impl<F> Awaiting<F> {
    /// The validator whose future `check` gives.
    pub fn new<T, W>(check: F) -> Self
    where
        T: ?Sized,
        F: Fn(&T, &PageContext<'_>) -> W + Send + Sync,
        W: Future<Output = Result<(), ValidationError>> + Send + 'static,
    {
        Self(check)
    }
}

impl<T, F, W> Validator<T> for Awaiting<F>
where
    T: ?Sized,
    F: Fn(&T, &PageContext<'_>) -> W + Send + Sync,
    W: Future<Output = Result<(), ValidationError>> + Send + 'static,
{
    fn validate(&self, _value: &T) -> Result<(), ValidationError> {
        Err(not_awaited())
    }

    fn validate_in(&self, value: &T, cx: &PageContext<'_>) -> Result<(), ValidationError> {
        let later = cx.later().ok_or_else(not_awaited)?;
        later.add(Box::pin((self.0)(value, cx)));
        Ok(())
    }
}

/// Why an [`Awaiting`] validator nothing awaits refuses every value.
fn not_awaited() -> ValidationError {
    tracing::error!("a validator that awaits was asked where nothing awaits it: the value is refused");
    ValidationError::text("This could not be checked.")
}

type Check = BoxFuture<'static, Result<(), ValidationError>>;

/// The checks the [`Awaiting`] validators of a field or a form left, for the form to await.
#[derive(Default)]
pub(crate) struct Later(Mutex<Vec<Check>>);

impl Later {
    fn add(&self, check: Check) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(check);
    }

    pub(super) fn take(&self) -> Vec<Check> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Asks `validator` about `value`, the component its error names [within](ValidationError::within) `prefix`, also when
/// it [awaits](Awaiting): for a form that holds the validators of a part of it, as a wizard's of a step; an empty
/// `prefix` is the form itself. It is `Ok`, and `validator` not asked, while the fields it
/// [depends on](Validator::depends_on), whose paths are from `prefix` too, did not pass (#1580).
pub fn validate_within<T: ?Sized>(
    validator: &dyn Validator<T>,
    value: &T,
    cx: &PageContext<'_>,
    prefix: &str,
) -> Result<(), ValidationError> {
    let within = prefix.to_owned();
    let change = move |error: ValidationError| error.within(&within);
    let Some(checking) = cx.checking() else {
        return validate_changing(validator, value, cx, change);
    };
    let checking = checking.within(prefix);
    if !checking.admits(validator.depends_on(value)) {
        return Ok(());
    }
    validate_changing(validator, value, &cx.with_checking(&checking.inside()), change)
}

/// Asks `validator` about `value`, its error changed by `change`, also when it [awaits](Awaiting) (#1552): for a field
/// that writes what its validators' errors tell in a way of its own, as the moments on the clock of its time zone.
///
/// ```
/// use bails::PageContext;
/// use bails::form::{ValidationError, Validator, validate_changing};
///
/// fn check(validator: &dyn Validator<u32>, seats: u32, cx: &PageContext<'_>) -> Result<(), ValidationError> {
///     validate_changing(validator, &seats, cx, |error| error.with("unit", "seats"))
/// }
/// ```
pub fn validate_changing<T: ?Sized>(
    validator: &dyn Validator<T>,
    value: &T,
    cx: &PageContext<'_>,
    change: impl Fn(ValidationError) -> ValidationError + Clone + Send + 'static,
) -> Result<(), ValidationError> {
    let own = Later::default();
    validator.validate_in(value, &cx.with_later(&own)).map_err(&change)?;
    let checks = own.take();
    if checks.is_empty() {
        return Ok(());
    }
    let later = cx.later().ok_or_else(not_awaited)?;
    for check in checks {
        let change = change.clone();
        later.add(Box::pin(async move { check.await.map_err(change) }));
    }
    Ok(())
}

/// How many characters `text` has, a CRLF counting as one, as a browser's `maxlength` and `minlength` count a line break
/// (#379, #1405).
pub(crate) fn characters(text: &str) -> usize {
    text.chars().count() - text.matches("\r\n").count()
}

/// Checks the length of a text, in characters, a line break sent as CRLF counting as one: `too-short` with `$min`,
/// `too-long` with `$max`, or, between two, `length-out-of-range` with both.
///
/// A [`TextField`](crate::TextField), a [`TextArea`](crate::TextArea) and a [`PasswordField`](crate::PasswordField)
/// write its most as their `maxlength`, and its least as their `minlength` only [when asked for](Self::in_browser)
/// (#1396).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    min: Option<usize>,
    max: Option<usize>,
    in_browser: bool,
}

impl Length {
    /// At least `min` characters.
    pub fn min(min: usize) -> Self {
        Self {
            min: Some(min),
            max: None,
            in_browser: false,
        }
    }

    /// At most `max` characters.
    pub fn max(max: usize) -> Self {
        Self {
            min: None,
            max: Some(max),
            in_browser: false,
        }
    }

    /// From `min` to `max` characters.
    pub fn between(min: usize, max: usize) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
            in_browser: false,
        }
    }

    /// The same length, whose least the element has as its `minlength` too (#1396): the browser refuses the submit of a
    /// shorter text itself, with a message of its own, in its language, before the server's is shown.
    pub fn in_browser(mut self) -> Self {
        self.in_browser = true;
        self
    }

    fn written(self) -> TextBounds {
        TextBounds {
            min_length: self.min.filter(|_| self.in_browser),
            max_length: self.max,
            pattern: None,
        }
    }
}

impl Validator<str> for Length {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        let length = characters(value);
        let short = self.min.is_some_and(|min| length < min);
        let long = self.max.is_some_and(|max| length > max);
        if !short && !long {
            return Ok(());
        }
        Err(match (self.min, self.max) {
            (Some(min), Some(max)) => ValidationError::new("length-out-of-range")
                .with("min", min)
                .with("max", max),
            (Some(min), None) => ValidationError::new("too-short").with("min", min),
            (_, max) => ValidationError::new("too-long").with("max", max.unwrap_or_default()),
        })
    }
}

impl Validator<String> for Length {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl Validator<Option<String>> for Length {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// The validators of a field of choices or a check box, in order (#1148): [`Unchecked`] for none, and a [`Checked`] for
/// each its `validator` adds.
pub trait Checks<T: ?Sized>: Send + Sync {
    /// Why the first validator that refuses `value` does.
    fn check(&self, value: &T, cx: &PageContext<'_>) -> Result<(), ValidationError>;
}

/// No validators: see [`Checks`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Unchecked;

impl<T: ?Sized> Checks<T> for Unchecked {
    fn check(&self, _value: &T, _cx: &PageContext<'_>) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// The validators `W`, then `V`: see [`Checks`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Checked<W, V>(pub(super) W, pub(super) V);

impl<T: ?Sized, W: Checks<T>, V: Validator<T>> Checks<T> for Checked<W, V> {
    fn check(&self, value: &T, cx: &PageContext<'_>) -> Result<(), ValidationError> {
        self.0.check(value, cx)?;
        self.1.validate_in(value, cx)
    }
}

/// Checks how many items a collection holds, as the choices of a
/// [`CheckBoxMultipleChoice`](super::CheckBoxMultipleChoice) (#1148): `too-few` with `$min`, `too-many` with `$max`, or,
/// between two, `count-out-of-range` with both.
///
/// ```
/// use bails::form::Count;
/// use bails::{CheckBoxMultipleChoice, lens};
///
/// struct Talk {
///     topics: Vec<String>,
/// }
///
/// let topics = CheckBoxMultipleChoice::new(lens!(Talk => topics), |_: &Talk| {
///     vec!["Rust".to_owned(), "Forms".to_owned(), "Ajax".to_owned()]
/// })
/// .required()
/// .validator(Count::max(2));
/// # fn of<C: bails::Component<Talk>>(_: C) {}
/// # of(topics);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    min: Option<usize>,
    max: Option<usize>,
}

impl Count {
    /// At least `min` items.
    pub fn min(min: usize) -> Self {
        Self {
            min: Some(min),
            max: None,
        }
    }

    /// At most `max` items.
    pub fn max(max: usize) -> Self {
        Self {
            min: None,
            max: Some(max),
        }
    }

    /// From `min` to `max` items.
    pub fn between(min: usize, max: usize) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
        }
    }
}

impl<C: ?Sized> Validator<C> for Count
where
    for<'c> &'c C: IntoIterator,
{
    fn validate(&self, value: &C) -> Result<(), ValidationError> {
        let count = value.into_iter().count();
        let few = self.min.is_some_and(|min| count < min);
        let many = self.max.is_some_and(|max| count > max);
        if !few && !many {
            return Ok(());
        }
        Err(match (self.min, self.max) {
            (Some(min), Some(max)) => ValidationError::new("count-out-of-range")
                .with("min", min)
                .with("max", max),
            (Some(min), None) => ValidationError::new("too-few").with("min", min),
            (_, max) => ValidationError::new("too-many").with("max", max.unwrap_or_default()),
        })
    }
}

/// Checks that a value lies in a range: `too-small` with `$min`, `too-large` with `$max`, or, between two,
/// `out-of-range` with both; `not-more-than` with `$min` and `not-less-than` with `$max` where the bound itself is
/// refused (#1763). The bounds belong to the range, and are the message's arguments as they are any text's
/// (#244): an integer as it is, a decimal or a date in the request's locale, `0,01` and `31/12/2026` in Spain; a
/// `DateTime<Utc>` in UTC, unless the field has a time zone (#1543). A type of an application's own is a bound once it
/// converts into an [`Arg`].
///
/// A [`TextField`](crate::TextField) writes them as its element's `min` and `max` when the template's `type` is
/// `number`, `range`, `date`, `time` or `datetime-local` (#1159); a stricter one in the template stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range<T> {
    min: Option<T>,
    max: Option<T>,
    /// Whether its bounds are refused too.
    exclusive: bool,
}

impl<T> Range<T> {
    /// At least `min`.
    pub fn min(min: T) -> Self {
        Self {
            min: Some(min),
            max: None,
            exclusive: false,
        }
    }

    /// At most `max`.
    pub fn max(max: T) -> Self {
        Self {
            min: None,
            max: Some(max),
            exclusive: false,
        }
    }

    /// From `min` to `max`, both included.
    pub fn between(min: T, max: T) -> Self {
        Self {
            min: Some(min),
            max: Some(max),
            exclusive: false,
        }
    }

    /// More than `min`, which is refused itself (#1763). The element's `min` is `min` all the same.
    ///
    /// ```
    /// use bails::form::{Range, Validator};
    ///
    /// let price = Range::more_than(0.0);
    /// assert!(price.validate(&0.01).is_ok());
    /// assert!(price.validate(&0.0).is_err());
    /// ```
    pub fn more_than(min: T) -> Self {
        Self {
            exclusive: true,
            ..Self::min(min)
        }
    }

    /// Less than `max`, which is refused itself, as [`more_than`](Self::more_than).
    pub fn less_than(max: T) -> Self {
        Self {
            exclusive: true,
            ..Self::max(max)
        }
    }

    /// The same range, of the values `step` apart alone, counted from its smallest, or from [`Steps::origin`] without
    /// one (#1159): see [`StepRange`].
    ///
    /// ```
    /// use bails::form::{Range, Validator};
    ///
    /// let boxes = Range::between(6, 60).step(6);
    /// assert!(boxes.validate(&12).is_ok());
    /// assert!(boxes.validate(&13).is_err());
    /// ```
    pub fn step(self, step: T::Step) -> StepRange<T>
    where
        T: Steps,
    {
        StepRange { range: self, step }
    }
}

impl<T: PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<T> for Range<T> {
    fn bounds(&self) -> Bounds<T> {
        Bounds {
            min: self.min.clone(),
            max: self.max.clone(),
            step: None,
        }
    }

    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        let edge = |bound: &T| self.exclusive && value == bound;
        let small = self.min.as_ref().is_some_and(|min| value < min || edge(min));
        let large = self.max.as_ref().is_some_and(|max| value > max || edge(max));
        if !small && !large {
            return Ok(());
        }
        if self.exclusive {
            return Err(match (&self.min, &self.max) {
                (Some(min), _) if small => ValidationError::new("not-more-than").with("min", min.clone()),
                (_, Some(max)) => ValidationError::new("not-less-than").with("max", max.clone()),
                _ => ValidationError::new("not-less-than"),
            });
        }
        Err(match (&self.min, &self.max) {
            (Some(min), Some(max)) => ValidationError::new("out-of-range")
                .with("min", min.clone())
                .with("max", max.clone()),
            (Some(min), None) => ValidationError::new("too-small").with("min", min.clone()),
            (None, max) => match max {
                Some(max) => ValidationError::new("too-large").with("max", max.clone()),
                None => ValidationError::new("too-large"),
            },
        })
    }
}

/// An empty optional value is not checked.
impl<T: PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<Option<T>> for Range<T> {
    fn bounds(&self) -> Bounds<Option<T>> {
        let bounds = Validator::<T>::bounds(self);
        Bounds {
            min: bounds.min.map(Some),
            max: bounds.max.map(Some),
            step: bounds.step,
        }
    }

    fn validate(&self, value: &Option<T>) -> Result<(), ValidationError> {
        value
            .as_ref()
            .map_or(Ok(()), |value| Validator::<T>::validate(self, value))
    }
}

/// Checks that a value is one of a list (#1763): `not-one-of` with `$values`, the first twenty of them.
///
/// ```
/// use bails::form::{OneOf, Validator};
///
/// let status = OneOf::new(["open", "closed"]).ignoring_case();
/// assert!(status.validate("Open").is_ok());
/// assert!(status.validate("lost").is_err());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneOf<T> {
    values: Vec<T>,
    ignores_case: bool,
}

/// How many values the message of a [`OneOf`] names.
const VALUES_NAMED: usize = 20;

impl<T> OneOf<T> {
    /// One of `values`.
    pub fn new(values: impl IntoIterator<Item = T>) -> Self {
        Self {
            values: values.into_iter().collect(),
            ignores_case: false,
        }
    }

    fn refusal(&self) -> ValidationError
    where
        T: ToString,
    {
        let named: Vec<String> = self.values.iter().take(VALUES_NAMED).map(ToString::to_string).collect();
        let more = if self.values.len() > VALUES_NAMED { ", …" } else { "" };
        ValidationError::new("not-one-of").with("values", format!("{}{more}", named.join(", ")))
    }
}

impl<T: AsRef<str>> OneOf<T> {
    /// The same list, whose texts may be written in upper or lower case.
    pub fn ignoring_case(mut self) -> Self {
        self.ignores_case = true;
        self
    }
}

impl<T: AsRef<str> + ToString + Send + Sync> Validator<str> for OneOf<T> {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        let found = self
            .values
            .iter()
            .map(AsRef::as_ref)
            .any(|one| one == value || (self.ignores_case && one.to_lowercase() == value.to_lowercase()));
        if found { Ok(()) } else { Err(self.refusal()) }
    }
}

impl<T: AsRef<str> + ToString + Send + Sync> Validator<String> for OneOf<T> {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl<T: AsRef<str> + ToString + Send + Sync> Validator<Option<String>> for OneOf<T> {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

macro_rules! one_of_integers {
    ($($integer:ty),*) => {
        $(
            impl Validator<$integer> for OneOf<$integer> {
                fn validate(&self, value: &$integer) -> Result<(), ValidationError> {
                    if self.values.contains(value) { Ok(()) } else { Err(self.refusal()) }
                }
            }

            /// An empty optional value is not checked.
            impl Validator<Option<$integer>> for OneOf<$integer> {
                fn validate(&self, value: &Option<$integer>) -> Result<(), ValidationError> {
                    value
                        .as_ref()
                        .map_or(Ok(()), |value| Validator::<$integer>::validate(self, value))
                }
            }
        )*
    };
}

one_of_integers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// Checks how many digits a decimal has, as a column `numeric(precision, scale)` of a database takes it (#1763):
/// `too-many-digits` with `$whole` and `$decimals`, the most it has before and after the decimal point. Zeros at
/// either end do not count.
///
/// ```
/// use bails::form::{Digits, Validator};
/// use rust_decimal::Decimal;
///
/// let rate = Digits::new(4, 2);
/// assert!(rate.validate(&Decimal::new(99_99, 2)).is_ok());
/// assert!(rate.validate(&Decimal::new(100, 0)).is_err());
/// assert!(rate.validate(&Decimal::new(4_999, 3)).is_err());
/// ```
#[cfg(feature = "decimal")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digits {
    whole: u32,
    decimals: u32,
}

#[cfg(feature = "decimal")]
impl Digits {
    /// At most `precision` digits, `scale` of them after the decimal point.
    pub fn new(precision: u32, scale: u32) -> Self {
        Self {
            whole: precision.saturating_sub(scale),
            decimals: scale,
        }
    }
}

#[cfg(feature = "decimal")]
impl Validator<rust_decimal::Decimal> for Digits {
    fn validate(&self, value: &rust_decimal::Decimal) -> Result<(), ValidationError> {
        let value = value.normalize();
        let whole = value.trunc().mantissa().unsigned_abs();
        // A decimal has less than 30 digits.
        let long = 10_u128.checked_pow(self.whole).is_some_and(|most| whole >= most);
        if !long && value.scale() <= self.decimals {
            return Ok(());
        }
        Err(ValidationError::new("too-many-digits")
            .with("whole", self.whole)
            .with("decimals", self.decimals))
    }
}

/// An empty optional value is not checked.
#[cfg(feature = "decimal")]
impl Validator<Option<rust_decimal::Decimal>> for Digits {
    fn validate(&self, value: &Option<rust_decimal::Decimal>) -> Result<(), ValidationError> {
        value.as_ref().map_or(Ok(()), |value| self.validate(value))
    }
}

/// A value a [`StepRange`] takes in steps (#1159): the numbers, whose step is a number; a `NaiveDate`, whose step is of
/// days; and a `NaiveTime` and a `NaiveDateTime`, whose step is of seconds.
pub trait Steps: Sized {
    /// How far one value is from the next.
    type Step: Clone + Send + Sync;

    /// Where the steps are counted from without a smallest value, as HTML counts them: `0`, `1970-01-01`, `00:00`.
    fn origin() -> Self;

    /// Whether the value is a whole number of steps from `from`; any is when `step` is not more than nothing.
    fn on_step(&self, from: &Self, step: &Self::Step) -> bool;

    /// The step as HTML writes it, `0.01`.
    fn step_input(step: &Self::Step) -> String;

    /// The step in a message.
    fn step_arg(step: &Self::Step) -> Arg;
}

macro_rules! integer_steps {
    ($($integer:ty),*) => {
        $(
            impl Steps for $integer {
                type Step = $integer;

                fn origin() -> Self {
                    0
                }

                fn on_step(&self, from: &Self, step: &Self) -> bool {
                    *step < 1 || self.rem_euclid(*step) == from.rem_euclid(*step)
                }

                fn step_input(step: &Self) -> String {
                    step.to_string()
                }

                fn step_arg(step: &Self) -> Arg {
                    Arg::from(*step)
                }
            }
        )*
    };
}

integer_steps!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl Steps for f64 {
    type Step = f64;

    fn origin() -> Self {
        0.0
    }

    fn on_step(&self, from: &Self, step: &Self) -> bool {
        // A step that is no number is none.
        step.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || on_step((self - from) / step)
    }

    fn step_input(step: &Self) -> String {
        step.to_string()
    }

    fn step_arg(step: &Self) -> Arg {
        Arg::from(*step)
    }
}

#[cfg(feature = "decimal")]
impl Steps for rust_decimal::Decimal {
    type Step = rust_decimal::Decimal;

    fn origin() -> Self {
        Self::ZERO
    }

    fn on_step(&self, from: &Self, step: &Self) -> bool {
        *step <= Self::ZERO
            || self
                .checked_sub(*from)
                .and_then(|apart| apart.checked_rem(*step))
                .is_some_and(|rest| rest.is_zero())
    }

    fn step_input(step: &Self) -> String {
        step.to_string()
    }

    fn step_arg(step: &Self) -> Arg {
        Arg::from(*step)
    }
}

#[cfg(feature = "chrono")]
impl Steps for chrono::NaiveDate {
    type Step = u32;

    fn origin() -> Self {
        chrono::DateTime::UNIX_EPOCH.date_naive()
    }

    fn on_step(&self, from: &Self, days: &u32) -> bool {
        *days == 0 || (*self - *from).num_days() % i64::from(*days) == 0
    }

    fn step_input(days: &u32) -> String {
        days.to_string()
    }

    fn step_arg(days: &u32) -> Arg {
        Arg::from(*days)
    }
}

/// Whether `apart` is a whole number of steps of `seconds`.
#[cfg(feature = "chrono")]
fn seconds_apart(apart: chrono::TimeDelta, seconds: u32) -> bool {
    seconds == 0 || (apart.subsec_nanos() == 0 && apart.num_seconds() % i64::from(seconds) == 0)
}

/// A step of `seconds` in a message: `00:15`, or the seconds from a day on.
#[cfg(feature = "chrono")]
fn seconds_arg(seconds: u32) -> Arg {
    chrono::NaiveTime::from_num_seconds_from_midnight_opt(seconds, 0).map_or_else(|| Arg::from(seconds), Arg::from)
}

#[cfg(feature = "chrono")]
impl Steps for chrono::NaiveTime {
    type Step = u32;

    fn origin() -> Self {
        Self::MIN
    }

    fn on_step(&self, from: &Self, seconds: &u32) -> bool {
        seconds_apart(*self - *from, *seconds)
    }

    fn step_input(seconds: &u32) -> String {
        seconds.to_string()
    }

    fn step_arg(seconds: &u32) -> Arg {
        seconds_arg(*seconds)
    }
}

#[cfg(feature = "chrono")]
impl Steps for chrono::NaiveDateTime {
    type Step = u32;

    fn origin() -> Self {
        chrono::DateTime::UNIX_EPOCH.naive_utc()
    }

    fn on_step(&self, from: &Self, seconds: &u32) -> bool {
        seconds_apart(*self - *from, *seconds)
    }

    fn step_input(seconds: &u32) -> String {
        seconds.to_string()
    }

    fn step_arg(seconds: &u32) -> Arg {
        seconds_arg(*seconds)
    }
}

/// Checks that a value lies in a [`Range`] and is one of its steps (#1159): what a range gives, or `off-step`, with
/// `$step` and `$min`, where the steps are counted from. A [`TextField`](crate::TextField) writes the step as its
/// element's `step`, where it writes the bounds.
///
/// ```
/// use bails::form::StepRange;
/// use bails::{TextField, lens};
///
/// struct Product {
///     price: f64,
/// }
///
/// let price = TextField::new(lens!(Product => price)).validator(StepRange::new(0.05));
/// # fn of<C: bails::Component<Product>>(_: C) {}
/// # of(price);
/// ```
pub struct StepRange<T: Steps> {
    range: Range<T>,
    step: T::Step,
}

impl<T: Steps> StepRange<T> {
    /// Any value `step` apart from the next, counted from [`Steps::origin`]. [`Range::step`] gives one its bounds.
    pub fn new(step: T::Step) -> Self {
        Self {
            range: Range {
                min: None,
                max: None,
                exclusive: false,
            },
            step,
        }
    }
}

impl<T: Steps + PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<T> for StepRange<T> {
    fn validate(&self, value: &T) -> Result<(), ValidationError> {
        Validator::<T>::validate(&self.range, value)?;
        let from = self.range.min.clone().unwrap_or_else(T::origin);
        if value.on_step(&from, &self.step) {
            return Ok(());
        }
        Err(ValidationError::new("off-step")
            .with("step", T::step_arg(&self.step))
            .with("min", from))
    }

    fn bounds(&self) -> Bounds<T> {
        Bounds {
            step: Some(T::step_input(&self.step)),
            ..Validator::<T>::bounds(&self.range)
        }
    }
}

/// An empty optional value is not checked.
impl<T: Steps + PartialOrd + Clone + Into<Arg> + Send + Sync> Validator<Option<T>> for StepRange<T> {
    fn validate(&self, value: &Option<T>) -> Result<(), ValidationError> {
        value
            .as_ref()
            .map_or(Ok(()), |value| Validator::<T>::validate(self, value))
    }

    fn bounds(&self) -> Bounds<Option<T>> {
        let bounds = Validator::<T>::bounds(self);
        Bounds {
            min: bounds.min.map(Some),
            max: bounds.max.map(Some),
            step: bounds.step,
        }
    }
}

/// Checks that a whole text matches a regular expression: `no-match`, with `$pattern`. Needs the `regex` feature.
///
/// A [`TextField`](crate::TextField) and a [`PasswordField`](crate::PasswordField) write it as their element's `pattern`
/// only when asked for, with [`in_browser`](Self::in_browser) or [`in_browser_as`](Self::in_browser_as) (#1396).
#[cfg(feature = "regex")]
#[derive(Clone, Debug)]
pub struct Pattern {
    pattern: String,
    regex: regex::Regex,
    browser: Option<String>,
}

#[cfg(feature = "regex")]
impl Pattern {
    /// The text must match `pattern` as a whole, as an HTML `pattern` does: `[0-9]{4}` takes `2026`, not `x2026`.
    /// An error when `pattern` is not a regular expression of the `regex` crate.
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            pattern: pattern.to_owned(),
            regex: regex::Regex::new(&format!("^(?:{pattern})$"))?,
            browser: None,
        })
    }

    /// The same pattern, which the element has as its `pattern` too (#1396): the browser refuses the submit of another
    /// text itself, with a message of its own, in its language, before the server's is shown. It checks the text as
    /// typed, with the spaces around it that the field trims.
    ///
    /// The browser's expressions are JavaScript's: one that may mean something else there, as those with flags, names
    /// or `\b`, is not written, and only the server checks it; [`in_browser_as`](Self::in_browser_as) gives the browser
    /// its own.
    ///
    /// ```
    /// # use bails::{TextField, form::Pattern, lens};
    /// # #[derive(Default)] struct Address { postcode: String }
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let postcode = TextField::new(lens!(Address => postcode)).validator(Pattern::new("[0-9]{5}")?.in_browser());
    /// # fn of<C: bails::Component<Address>>(_: C) {}
    /// # of(postcode);
    /// # Ok(())
    /// # }
    /// ```
    pub fn in_browser(mut self) -> Self {
        self.browser = super::browser_pattern::of(&self.pattern);
        self
    }

    /// The same pattern, as [`in_browser`](Self::in_browser), whose element has `pattern`, a regular expression of
    /// JavaScript's.
    pub fn in_browser_as(mut self, pattern: impl Into<String>) -> Self {
        self.browser = Some(pattern.into());
        self
    }

    fn written(&self) -> TextBounds {
        TextBounds {
            pattern: self.browser.clone(),
            ..TextBounds::default()
        }
    }
}

#[cfg(feature = "regex")]
impl Validator<str> for Pattern {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        if self.regex.is_match(value) {
            Ok(())
        } else {
            Err(ValidationError::new("no-match").with("pattern", self.pattern.as_str()))
        }
    }
}

#[cfg(feature = "regex")]
impl Validator<String> for Pattern {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
#[cfg(feature = "regex")]
impl Validator<Option<String>> for Pattern {
    fn text_bounds(&self) -> TextBounds {
        self.written()
    }

    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// Checks that a text is an email address, `name@example.com`: `not-an-email`. A name of letters, digits and
/// ``.!#$%&'*+/=?^_`{|}~-`` (no dot at either end nor two in a row), at most 64 bytes; a domain of at least two labels
/// of letters, digits and inner hyphens, each at most 63 bytes; at most 254 bytes in all. Not quoted names, nor
/// addresses at an IP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Email;

impl Email {
    fn is_email(value: &str) -> bool {
        let Some((name, domain)) = value.rsplit_once('@') else {
            return false;
        };
        let name_char = |c: char| c.is_alphanumeric() || "!#$%&'*+/=?^_`{|}~-".contains(c);
        let name_ok = !name.is_empty()
            && name.len() <= 64
            && name
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(name_char));
        let label_ok = |label: &str| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        };
        let labels: Vec<&str> = domain.split('.').collect();
        value.len() <= 254
            && name_ok
            && labels.len() >= 2
            && labels.iter().all(|label| label_ok(label))
            && !labels.last().is_some_and(|tld| tld.chars().all(|c| c.is_ascii_digit()))
    }
}

impl Validator<str> for Email {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        if Self::is_email(value) {
            Ok(())
        } else {
            Err(ValidationError::new("not-an-email"))
        }
    }
}

impl Validator<String> for Email {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl Validator<Option<String>> for Email {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// Checks that a text is an absolute URL of one of its schemes, `http` and `https` unless told otherwise, with a host:
/// `not-a-url`, with `$schemes`. The text is read as browsers read it (the `url` crate), whole, without spaces around
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    schemes: Vec<Cow<'static, str>>,
}

impl Default for Url {
    fn default() -> Self {
        Self::schemes(["http", "https"])
    }
}

impl Url {
    /// An `http` or `https` URL.
    pub fn new() -> Self {
        Self::default()
    }

    /// A URL of one of `schemes`, in lower case: `["https"]`, `["ftp", "sftp"]`.
    pub fn schemes(schemes: impl IntoIterator<Item = impl Into<Cow<'static, str>>>) -> Self {
        Self {
            schemes: schemes.into_iter().map(Into::into).collect(),
        }
    }

    fn is_url(&self, value: &str) -> bool {
        if value.trim() != value || value.chars().any(char::is_whitespace) {
            return false;
        }
        url::Url::parse(value).is_ok_and(|url| {
            self.schemes.iter().any(|scheme| scheme == url.scheme())
                && url.host_str().is_some_and(|host| !host.is_empty())
        })
    }
}

impl Validator<str> for Url {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        if self.is_url(value) {
            Ok(())
        } else {
            Err(ValidationError::new("not-a-url").with("schemes", self.schemes.join(", ")))
        }
    }
}

impl Validator<String> for Url {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl Validator<Option<String>> for Url {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// A network of payment cards, which a [`CreditCard`] validator may ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CardNetwork {
    /// American Express.
    AmericanExpress,
    /// Diners Club.
    DinersClub,
    /// Discover.
    Discover,
    /// JCB.
    Jcb,
    /// Maestro.
    Maestro,
    /// Mastercard.
    Mastercard,
    /// UnionPay.
    UnionPay,
    /// Visa.
    Visa,
}

impl CardNetwork {
    /// Whether `digits`, at least 12 of them, start and end as a number of the network does.
    fn issues(self, digits: &[u8]) -> bool {
        let start = digits[..4]
            .iter()
            .fold(0, |start, digit| start * 10 + u32::from(*digit));
        let length = digits.len();
        match self {
            Self::AmericanExpress => matches!(start, 3400..=3499 | 3700..=3799) && length == 15,
            Self::DinersClub => {
                matches!(start, 3000..=3059 | 3095 | 3600..=3699 | 3800..=3999) && (14..=19).contains(&length)
            }
            Self::Discover => matches!(start, 6011 | 6440..=6599) && (16..=19).contains(&length),
            Self::Jcb => matches!(start, 3528..=3589) && (16..=19).contains(&length),
            Self::Maestro => matches!(start, 5000..=5099 | 5600..=5899 | 6300..=6399 | 6700..=6799),
            Self::Mastercard => matches!(start, 2221..=2720 | 5100..=5599) && length == 16,
            Self::UnionPay => matches!(start, 6200..=6299) && (16..=19).contains(&length),
            Self::Visa => matches!(start, 4000..=4999) && matches!(length, 13 | 16 | 19),
        }
    }
}

/// Checks that a text is the number of a payment card: `not-a-card-number`. 12 to 19 digits whose last one is the
/// check digit of the others, with at most one space or hyphen between two digits; of any network, unless
/// [`of`](Self::of) names those taken. It does not tell whether the card exists.
///
/// ```
/// use bails::form::{CardNetwork, CreditCard, Validator};
///
/// assert!(CreditCard::new().validate("4111 1111 1111 1111").is_ok());
/// assert!(CreditCard::of([CardNetwork::Mastercard]).validate("4111 1111 1111 1111").is_err());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreditCard {
    networks: Option<Vec<CardNetwork>>,
}

impl CreditCard {
    /// A card of any network.
    pub fn new() -> Self {
        Self::default()
    }

    /// A card of one of `networks`.
    pub fn of(networks: impl IntoIterator<Item = CardNetwork>) -> Self {
        Self {
            networks: Some(networks.into_iter().collect()),
        }
    }

    /// The digits of `value`, when nothing else is there but a space or a hyphen between two of them.
    fn digits(value: &str) -> Option<Vec<u8>> {
        // 19 digits with a separator between every two.
        if value.len() > 37 {
            return None;
        }
        let mut digits = Vec::with_capacity(19);
        let mut after_digit = false;
        for byte in value.bytes() {
            match byte {
                b'0'..=b'9' => digits.push(byte - b'0'),
                b' ' | b'-' if after_digit => {}
                _ => return None,
            }
            after_digit = byte.is_ascii_digit();
        }
        (after_digit && (12..=19).contains(&digits.len())).then_some(digits)
    }

    /// Whether the last digit checks the others, by the Luhn algorithm.
    fn checks_out(digits: &[u8]) -> bool {
        let sum: u32 = digits
            .iter()
            .rev()
            .enumerate()
            .map(|(place, digit)| match (place % 2, u32::from(*digit)) {
                (0, digit) => digit,
                (_, digit) if digit > 4 => digit * 2 - 9,
                (_, digit) => digit * 2,
            })
            .sum();
        sum.is_multiple_of(10)
    }

    fn is_card(&self, value: &str) -> bool {
        Self::digits(value).is_some_and(|digits| {
            Self::checks_out(&digits)
                && self
                    .networks
                    .as_ref()
                    .is_none_or(|networks| networks.iter().any(|network| network.issues(&digits)))
        })
    }
}

impl Validator<str> for CreditCard {
    fn validate(&self, value: &str) -> Result<(), ValidationError> {
        if self.is_card(value) {
            Ok(())
        } else {
            Err(ValidationError::new("not-a-card-number"))
        }
    }
}

impl Validator<String> for CreditCard {
    fn validate(&self, value: &String) -> Result<(), ValidationError> {
        Validator::<str>::validate(self, value)
    }
}

/// An empty optional text is not checked.
impl Validator<Option<String>> for CreditCard {
    fn validate(&self, value: &Option<String>) -> Result<(), ValidationError> {
        value
            .as_deref()
            .map_or(Ok(()), |value| Validator::<str>::validate(self, value))
    }
}

/// A form's validator of two places that must hold the same value, a password or an email typed twice. Its
/// error is about the second field: `not-equal`, with the first one's label as `$other`, when [`other`](Self::other) or
/// [`other_text`](Self::other_text) names it, else `not-the-same`, which does not name it.
///
/// It [depends on](Validator::depends_on) the two fields (#1580): those bound to its places, else the one its error is
/// about and the one [`other`](Self::other) names. A place that no field of the form is bound to is compared as it is.
///
/// ```
/// # use bails::{Form, form::Equal};
/// # struct Signup { email: String, repeat: String }
/// # fn signup<C>(children: C) -> Form<Signup, C> {
/// Form::new(children).validator(
///     Equal::new(bails::lens!(Signup => email), bails::lens!(Signup => repeat), "repeat")
///         .other("email")
///         .ignoring_case(),
/// )
/// # }
/// ```
pub struct Equal<A, B> {
    first: A,
    second: B,
    at: Address,
    other: Option<Named>,
    ignoring_case: bool,
}

impl<A, B> Equal<A, B> {
    /// The value at `second`, of the field at the path `at` or that carries that [`Handle`] (#1375), must equal the value
    /// at `first`.
    pub fn new(first: A, second: B, at: impl handle::Named) -> Self {
        Self {
            first,
            second,
            at: at.address(),
            other: None,
            ignoring_case: false,
        }
    }

    /// `$other` of the message is the label of the first field, at `path` from the form or that carries that [`Handle`]
    /// (#1375), in the page's language.
    pub fn other(mut self, path: impl handle::Named) -> Self {
        self.other = Some(Named::Label(Spot::of(path)));
        self
    }

    /// `$other` of the message is the text `key` in the page's language.
    pub fn other_text(mut self, key: impl Into<Cow<'static, str>>) -> Self {
        self.other = Some(Named::Text(key.into()));
        self
    }

    /// Texts that differ only by the case of their ASCII letters are equal: two emails.
    pub fn ignoring_case(mut self) -> Self {
        self.ignoring_case = true;
        self
    }
}

impl<S, A, B, T> Validator<S> for Equal<A, B>
where
    A: Lens<S, Target = T>,
    B: Lens<S, Target = T>,
    T: EqualValue + ?Sized,
{
    fn validate(&self, state: &S) -> Result<(), ValidationError> {
        let equal = match (self.first.get(state), self.second.get(state)) {
            (Some(first), Some(second)) => first.equals(second, self.ignoring_case),
            (None, None) => true,
            _ => false,
        };
        if equal {
            return Ok(());
        }
        let error = match &self.other {
            Some(other) => {
                let mut error = ValidationError::new("not-equal");
                error.named.push((Cow::Borrowed("other"), other.clone()));
                error
            }
            None => ValidationError::new("not-the-same"),
        };
        Err(error.at(self.at.clone()))
    }

    fn depends_on(&self, state: &S) -> Dependencies {
        let mut first: Vec<Spot> = self.first.place(state).map(Spot::Place).into_iter().collect();
        if let Some(Named::Label(other)) = &self.other {
            first.push(other.clone());
        }
        let mut second: Vec<Spot> = self.second.place(state).map(Spot::Place).into_iter().collect();
        second.push(Spot::of(self.at.clone()));
        Dependencies::new().found_by(first).found_by(second)
    }
}

/// A value two fields compare with [`Equal`]: any `PartialEq` value, a text with the case of its letters ignored too.
pub trait EqualValue: Send + Sync {
    /// Whether `self` and `other` are equal, `ignoring_case` of text.
    fn equals(&self, other: &Self, ignoring_case: bool) -> bool;
}

impl EqualValue for str {
    fn equals(&self, other: &Self, ignoring_case: bool) -> bool {
        if ignoring_case {
            self.eq_ignore_ascii_case(other)
        } else {
            self == other
        }
    }
}

impl EqualValue for String {
    fn equals(&self, other: &Self, ignoring_case: bool) -> bool {
        self.as_str().equals(other, ignoring_case)
    }
}

impl<T: EqualValue> EqualValue for Option<T> {
    fn equals(&self, other: &Self, ignoring_case: bool) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.equals(b, ignoring_case),
            (None, None) => true,
            _ => false,
        }
    }
}

macro_rules! equal_as_partial_eq {
    ($($type:ty),*) => {
        $(impl EqualValue for $type {
            fn equals(&self, other: &Self, _: bool) -> bool {
                self == other
            }
        })*
    };
}

equal_as_partial_eq!(
    bool, char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64
);

#[cfg(test)]
mod tests {
    use super::*;

    fn message(error: &ValidationError) -> String {
        let args = error.args().clone().with("label", "Name");
        default_message(error.key().unwrap(), &args).unwrap().unwrap()
    }

    #[test]
    fn lengths_count_characters() {
        assert_eq!(Validator::<str>::validate(&Length::max(3), "ñño"), Ok(()));
        assert_eq!(
            message(&Length::min(2).validate("a").unwrap_err()),
            "Name must be at least 2 characters long."
        );
        assert_eq!(
            message(&Length::min(1).validate("").unwrap_err()),
            "Name must be at least 1 character long."
        );
        assert_eq!(
            message(&Length::max(1).validate("ab").unwrap_err()),
            "Name must be at most 1 character long."
        );
        assert_eq!(
            message(&Length::between(2, 4).validate("abcde").unwrap_err()),
            "Name must be between 2 and 4 characters long."
        );
        assert_eq!(Length::min(3).validate(&None::<String>), Ok(()));
    }

    #[test]
    fn lengths_count_a_crlf_as_one_character() {
        assert_eq!(Validator::<str>::validate(&Length::max(5), "a\r\nb\r\nc"), Ok(()));
        assert!(Validator::<str>::validate(&Length::max(5), "a\r\nb\r\ncd").is_err());
        assert_eq!(Validator::<str>::validate(&Length::min(3), "a\r\nb"), Ok(()));
        assert!(Validator::<str>::validate(&Length::min(4), "a\r\nb").is_err());
        assert!(Validator::<str>::validate(&Length::max(3), "a\n\rb").is_err());
    }

    #[test]
    fn a_range_may_leave_its_bound_out() {
        assert_eq!(
            Range::more_than(0).validate(&0),
            Err(ValidationError::new("not-more-than").with("min", 0))
        );
        assert_eq!(Range::more_than(0).validate(&Some(1)), Ok(()));
        assert_eq!(
            Range::less_than(9).validate(&9),
            Err(ValidationError::new("not-less-than").with("max", 9))
        );
        assert_eq!(Range::less_than(9).validate(&None::<i32>), Ok(()));
    }

    #[test]
    fn a_value_of_a_list_is_one_of_it() {
        assert_eq!(OneOf::new([10, 20]).validate(&Some(20)), Ok(()));
        assert_eq!(
            OneOf::new([10, 20]).validate(&Some(30)),
            Err(ValidationError::new("not-one-of").with("values", "10, 20"))
        );
        let texts = OneOf::new(["a", "b"]);
        assert_eq!(texts.validate(&Some("b".to_owned())), Ok(()));
        assert_eq!(texts.validate(&None::<String>), Ok(()));
        assert!(texts.validate("B").is_err());
        assert_eq!(texts.ignoring_case().validate("B"), Ok(()));
    }

    #[cfg(feature = "decimal")]
    #[test]
    fn a_decimal_has_the_digits_of_its_column() {
        let digits = Digits::new(4, 2);
        for (value, fits) in [
            ("99.99", true),
            ("-99.99", true),
            ("0099.9900", true),
            ("0", true),
            ("100", false),
            ("-100.5", false),
            ("1.234", false),
        ] {
            let value: rust_decimal::Decimal = value.parse().unwrap();
            assert_eq!(digits.validate(&value).is_ok(), fits, "{value}");
        }
        assert!(Digits::new(2, 2).validate(&rust_decimal::Decimal::ONE).is_err());
        assert!(Digits::new(65, 0).validate(&rust_decimal::Decimal::MAX).is_ok());
    }

    #[test]
    fn ranges_include_their_bounds() {
        assert_eq!(Range::between(1, 3).validate(&3), Ok(()));
        assert_eq!(
            message(&Range::min(18).validate(&17).unwrap_err()),
            "Name must be at least 18."
        );
        assert_eq!(
            message(&Range::max(9).validate(&10).unwrap_err()),
            "Name must be at most 9."
        );
        assert_eq!(
            message(&Range::between(1, 3).validate(&0).unwrap_err()),
            "Name must be between 1 and 3."
        );
        assert_eq!(Range::min(1).validate(&None::<i32>), Ok(()));
    }

    #[cfg(feature = "regex")]
    #[test]
    fn a_pattern_matches_the_whole_text() {
        let year = Pattern::new("[0-9]{4}").unwrap();

        assert_eq!(year.validate("2026"), Ok(()));
        assert_eq!(
            message(&year.validate("x2026").unwrap_err()),
            "Name is not in the expected form."
        );
        assert_eq!(year.validate(&None::<String>), Ok(()));
        assert!(Pattern::new("(").is_err());
    }

    #[test]
    fn emails_need_a_name_and_a_domain_of_two_labels() {
        for good in [
            "a@b.co",
            "first.last+tag@example.com",
            "ñandú@correo.es",
            "x@sub-1.example.org",
        ] {
            assert_eq!(Email.validate(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "a",
            "a@",
            "@b.co",
            "a@b",
            "a..b@c.de",
            ".a@c.de",
            "a.@c.de",
            "a@-b.co",
            "a@b-.co",
            "a@b..co",
            "a b@c.de",
            "a@b.c o",
            "a@1.2.3.4",
            "a@b@c.de",
            " a@b.co",
        ] {
            assert_eq!(
                message(&Email.validate(bad).unwrap_err()),
                "Name must be an email address, such as name@example.com.",
                "{bad}"
            );
        }
        assert!(Email.validate(&format!("{}@b.co", "a".repeat(65))).is_err());
        assert_eq!(Email.validate(&None::<String>), Ok(()));
    }

    #[test]
    fn card_numbers_need_their_length_their_check_digit_and_their_network() {
        use CardNetwork::{
            AmericanExpress, DinersClub, Discover, Jcb, Maestro, Mastercard, UnionPay, Visa as VisaCard,
        };
        for (network, number) in [
            (VisaCard, "4111 1111 1111 1111"),
            (VisaCard, "4222222222222"),
            (Mastercard, "5555-5555-5555-4444"),
            (Mastercard, "2223003122003222"),
            (AmericanExpress, "3782 822463 10005"),
            (DinersClub, "30569309025904"),
            (Discover, "6011111111111117"),
            (Jcb, "3530111333300000"),
            (Maestro, "6759649826438453"),
            (UnionPay, "6200000000000005"),
        ] {
            assert_eq!(CreditCard::new().validate(number), Ok(()), "{number}");
            assert_eq!(CreditCard::of([network]).validate(number), Ok(()), "{number}");
            let other = if network == VisaCard { Mastercard } else { VisaCard };
            assert!(CreditCard::of([other]).validate(number).is_err(), "{number}");
        }
        for number in [
            "",
            "4111 1111 1111 1112",
            "4111  1111 1111 1111",
            " 4111111111111111",
            "4111111111111111-",
            "4111.1111.1111.1111",
            "٤111111111111111",
            "0000 0000 000",
            "00000000000000000000",
        ] {
            assert_eq!(
                CreditCard::new().validate(number),
                Err(ValidationError::new("not-a-card-number")),
                "{number}"
            );
        }
        assert!(CreditCard::of([]).validate("4111111111111111").is_err());
        assert_eq!(CreditCard::new().validate(&None::<String>), Ok(()));
    }

    #[test]
    fn urls_need_one_of_their_schemes_and_a_host() {
        let web = Url::new();
        for good in [
            "https://example.com",
            "http://example.com:8080/a?b=c#d",
            "https://ñ.es/",
        ] {
            assert_eq!(web.validate(good), Ok(()), "{good}");
        }
        for bad in [
            "",
            "example.com",
            "ftp://example.com",
            "https://",
            "javascript:alert(1)",
            " https://a.es",
            "https://a.es/b c",
        ] {
            let error = web.validate(bad).unwrap_err();
            assert_eq!(
                message(&error),
                "Name must be a web address, such as https://example.com.",
                "{bad}"
            );
        }
        assert_eq!(Url::schemes(["ftp"]).validate("ftp://example.com/f"), Ok(()));
        assert!(Url::schemes(["ftp"]).validate("https://example.com").is_err());
        assert_eq!(web.validate(&None::<String>), Ok(()));
    }

    #[test]
    fn two_places_must_hold_the_same_value() {
        #[derive(Default)]
        struct Signup {
            email: String,
            repeat: String,
            pin: Option<u32>,
            again: Option<u32>,
        }
        let state = Signup {
            email: "Ann@example.com".into(),
            repeat: "ann@example.com".into(),
            pin: Some(1),
            again: Some(2),
        };

        let exact = Equal::new(crate::lens!(Signup => email), crate::lens!(Signup => repeat), "repeat");
        let error = exact.validate(&state).unwrap_err();
        assert_eq!(error.path(), Some("repeat"));
        assert_eq!(message(&error), "Name must match the field it repeats.");
        let error = Equal::new(crate::lens!(Signup => email), crate::lens!(Signup => repeat), "repeat")
            .other("email")
            .validate(&state)
            .unwrap_err()
            .within("fields");
        assert_eq!(error.key(), Some("not-equal"));
        assert_eq!(error.path(), Some("fields:repeat"));
        let email = Spot::Path("fields:email".into());
        assert_eq!(error.named(), [("other".into(), Named::Label(email))]);

        // By handles, which are looked for within the prefix.
        let (email, repeat) = (Handle::new(), Handle::new());
        let error = Equal::new(crate::lens!(Signup => email), crate::lens!(Signup => repeat), &repeat)
            .other(&email)
            .validate(&state)
            .unwrap_err()
            .within("trip")
            .within("fields");
        assert_eq!((error.path(), error.handle()), (None, Some(repeat)));
        let near = |handle| Spot::Handle {
            handle,
            near: Some("fields:trip".into()),
        };
        assert_eq!(error.spot(), Some(&near(repeat)));
        assert_eq!(error.named(), [("other".into(), Named::Label(near(email)))]);
        let ignoring =
            Equal::new(crate::lens!(Signup => email), crate::lens!(Signup => repeat), "repeat").ignoring_case();
        assert_eq!(ignoring.validate(&state), Ok(()));
        let pins = Equal::new(crate::lens!(Signup => pin), crate::lens!(Signup => again), "again");
        assert!(pins.validate(&state).is_err());
        assert_eq!(pins.validate(&Signup::default()), Ok(()));
    }

    #[test]
    fn closures_are_validators_and_errors_carry_their_arguments() {
        let even = |n: &u32| {
            if n.is_multiple_of(2) {
                Ok(())
            } else {
                Err(ValidationError::new("odd").with("n", *n).at("count"))
            }
        };

        let error = even.validate(&3).unwrap_err();

        assert_eq!(error.key(), Some("odd"));
        assert_eq!(error.path(), Some("count"));
        assert_eq!(error.args().iter().map(|(name, _)| name).collect::<Vec<_>>(), ["n"]);
        assert_eq!(ValidationError::text("No.").key(), None);
    }

    /// The keys of the form messages in `language`, in order.
    fn keys(language: &str) -> Vec<&'static str> {
        let (_, sources) = TEXTS.iter().find(|(known, _)| *known == language).unwrap();
        sources
            .iter()
            .flat_map(|ftl| ftl.lines())
            .filter_map(|line| line.split_once(" = ").map(|(key, _)| key))
            .collect()
    }

    /// The text `key` of `texts` with `args`, in `language`.
    fn text(texts: &Texts, language: &str, key: &str, args: &Args) -> String {
        let language = Language::parse(language).unwrap();
        texts
            .try_find(
                &language,
                &language,
                &Scope::default(),
                &ComponentPath::root(),
                key,
                Some(args),
            )
            .unwrap()
            .unwrap_or_else(|| panic!("{language}: {key}"))
    }

    #[test]
    fn the_form_messages_are_the_same_in_each_language_and_take_the_same_arguments() {
        let languages: Vec<&str> = form_text_languages().collect();
        assert_eq!(languages, ["en", "de", "es", "fr"]);
        let texts = Texts::builder()
            .form_texts(&languages)
            .default_language("en")
            .build()
            .unwrap();
        texts.check().unwrap();
        // Bounds of 1 and 2 so that both plural forms are written.
        for bound in [1, 2] {
            for language in &languages {
                assert_eq!(keys(language), keys("en"), "{language}");
                for key in keys("en") {
                    let args = Args::new().with("label", "X1").with("input", "y");
                    let args = match key {
                        "too-short" | "too-small" | "too-few" | "not-more-than" => args.with("min", bound),
                        "too-long" | "too-large" | "too-many" | "not-less-than" => args.with("max", bound),
                        "length-out-of-range" | "out-of-range" | "count-out-of-range" => {
                            args.with("min", bound).with("max", 9)
                        }
                        "not-json" => args.with("line", "2").with("column", "8"),
                        "not-in-mask" => args.with("example", "##-##"),
                        "not-equal" => args.with("other", "Email"),
                        "not-one-of" => args.with("values", "a, b"),
                        "too-many-digits" => args.with("whole", bound).with("decimals", bound),
                        "off-step" => args.with("step", bound).with("min", bound),
                        "file-too-large" => args.with("file", "a.png").with("size", "2 MB"),
                        "files-too-large" | "form-too-large" | "form-files-too-large" => args.with("size", "2 MB"),
                        "too-many-files" | "form-too-many-files" => args.with("count", bound),
                        "file-wrong-type" => args.with("file", "a.png"),
                        _ => args,
                    };
                    let text = text(&texts, language, key, &args);
                    assert!(
                        text.contains("X1")
                            || matches!(key, "already-sent" | "empty-choice")
                            || key.starts_with("form-"),
                        "{language}: {key}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_form_messages_are_worded_in_each_language() {
        let languages: Vec<&str> = form_text_languages().collect();
        let texts = Texts::builder()
            .form_texts(&languages)
            .default_language("en")
            .build()
            .unwrap();
        let args = Args::new().with("label", "Nota").with("max", 1);
        for (language, required, too_long) in [
            ("en", "Nota is required.", "Nota must be at most 1 character long."),
            (
                "de",
                "„Nota“ ist ein Pflichtfeld.",
                "„Nota“ darf höchstens 1 Zeichen lang sein.",
            ),
            ("es", "Falta «Nota».", "«Nota» debe tener como máximo 1 carácter."),
            (
                "fr",
                "«\u{a0}Nota\u{a0}» est obligatoire.",
                "«\u{a0}Nota\u{a0}» doit comporter au plus 1 caractère.",
            ),
        ] {
            assert_eq!(text(&texts, language, "required", &args), required);
            assert_eq!(text(&texts, language, "too-long", &args), too_long);
        }
    }

    #[test]
    fn the_application_s_own_message_wins_over_the_built_in_one_before_or_after_it() {
        let args = Args::new().with("label", "Nota");
        let own = "required = Escriba { $label }.";
        for texts in [
            Texts::builder().add("es", own).form_texts(&["es"]),
            Texts::builder().form_texts(&["es"]).add("es", own),
        ] {
            let texts = texts.build().unwrap();
            assert_eq!(text(&texts, "es", "required", &args), "Escriba Nota.");
            assert_eq!(text(&texts, "es", "not-a-number", &args), "«Nota» debe ser un número.");
        }
    }

    #[test]
    fn the_check_names_the_form_messages_a_language_bails_lacks_has_not() {
        let texts = Texts::builder()
            .add("en", "title = Orders")
            .add("it", "title = Ordini\nrequired = Manca { $label }.")
            .form_texts(&["en", "it"])
            .default_language("en")
            .build()
            .unwrap();

        let error = texts.check().unwrap_err();

        assert!(error.message().contains("it lacks"), "{error}");
        assert!(error.message().contains("`too-long`"), "{error}");
        assert!(error.message().contains("`file-too-large`"), "{error}");
        assert!(!error.message().contains("`required`"), "{error}");
    }

    #[test]
    fn every_default_message_formats_with_its_arguments() {
        let args = Args::new()
            .with("label", "Name")
            .with("min", 1)
            .with("max", 2)
            .with("pattern", "x")
            .with("example", "##-##")
            .with("size", "2 MB")
            .with("file", "a.png")
            .with("count", 3)
            .with("schemes", "http")
            .with("other", "Email")
            .with("line", "2")
            .with("column", "8")
            .with("step", 5)
            .with("values", "a, b")
            .with("whole", 2)
            .with("decimals", 2);
        for key in keys("en") {
            let text = default_message(key, &args).unwrap().unwrap();
            // The one message of a form, which names no field, and the one that is no message.
            let start = match key {
                "already-sent" | "form-too-large" | "form-files-too-large" | "form-too-many-files" => "This form ",
                "empty-choice" => "Choose one",
                _ => "Name ",
            };
            assert!(text.starts_with(start), "{key}: {text}");
        }
        assert_eq!(default_message("unknown", &args).unwrap(), None);
    }
}

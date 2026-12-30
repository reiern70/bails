//! Forms (#9): a [`Form`], its fields bound through lenses into the page's state ([`TextField`], [`TextArea`],
//! [`CheckBox`], [`DropDownChoice`], [`RadioChoice`], [`CheckBoxMultipleChoice`], [`ListChoice`],
//! [`ListMultipleChoice`], [`RadioGroup`], [`CheckGroup`], [`FieldPanel`], [`FileField`], [`FilesField`]), its [`Button`]s, the conversion and validation of their
//! input, and the [`FeedbackPanel`] that shows the messages.
//!
//! ```
//! use bails::form::{Length, Range};
//! use bails::{Button, CheckBox, Component, FeedbackPanel, Form, Page, PageContext, Result, TextField, lens, template};
//! use serde::{Deserialize, Serialize};
//!
//! // <div bails:id="feedback"></div>
//! // <form bails:id="form">
//! //   <input type="text" bails:id="name"> <input type="number" bails:id="age">
//! //   <input type="checkbox" bails:id="terms">
//! //   <button bails:id="save">Save</button> <button bails:id="cancel">Cancel</button>
//! // </form>
//! #[template("tests/templates/signup.html")]
//! struct SignupView;
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Signup {
//!     name: String,
//!     age: Option<u8>,
//!     terms: bool,
//! }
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
//!     fn build(_state: &Signup) -> Box<dyn Component<Signup>> {
//!         Box::new(SignupView {
//!             feedback: FeedbackPanel::new(),
//!             form: Form::new(signup_view::Form {
//!                 name: TextField::new(lens!(Signup => name)).required().validator(Length::max(40)),
//!                 age: TextField::new(lens!(Signup => age)).validator(Range::min(18)),
//!                 terms: CheckBox::new(lens!(Signup => terms)).required(),
//!                 save: Button::new(|_: &mut Signup, cx| cx.success("Welcome!")),
//!                 cancel: Button::new(|signup: &mut Signup, _| *signup = Signup::default()).skip_validation(),
//!             }),
//!         })
//!     }
//! }
//! ```
//!
//! # A submit
//!
//! A form sends the event `submit` with its fields, as the browser collects them, and the name of the button that
//! submitted it (`docs/ajax-protocol.md`). Bails processes it in Wicket's order, against the page as it was rendered:
//!
//! 1. It finds the form's visible and enabled fields and buttons, with those of the visible and enabled forms inside
//!    it, at any depth, unless one is [independent](Form::independent) (#163), and the button the request names, one
//!    of the form's own.
//! 2. A button that [skips validation](Button::skip_validation), such as Cancel, runs its handler, and that is all:
//!    the fields' input is not read. One that [keeps the input](Button::keep_input), such as «Add a line», runs it
//!    too, and the fields show again what they were sent.
//! 3. Otherwise each field reads its input from the request's form body ([`Event::form`](crate::Event::form)),
//!    checks that it is no longer than the field takes ([Input size](#input-size)), that it is there when it is
//!    required, converts it ([`Convert`]), runs its validators ([`Validator`]), and
//!    writes the value into the state through its lens. A field of its own may read the request as it converts
//!    ([`Field::update`]), as an auto-complete finds the value its key names in the database (#64). What the fields
//!    write goes into the page's state alone, which is why putting the state back (step 5) undoes it all.
//! 4. Each form's own validators ([`Form::validator`]), the innermost form's first, check the state with the input
//!    written into it, so one can compare several fields: once every field of the form, and of the forms inside it,
//!    passed, or, for one that names the fields it reads ([`Depending`]), once those passed (#1580).
//! 5. When something failed, the state goes back to what it was before the event, each failure becomes an error
//!    message of its field, or of its form, and the fields keep the input they were sent, which they show again in
//!    place of their values, as much of it as the page's state takes ([Input size](#input-size)). Only the [`on_error`](Form::on_error) handlers run: those of the forms that hold a
//!    failure, in them or in a form inside them, the innermost first, the submitted form's last.
//! 6. Otherwise the button's handler runs, then the [`on_submit`](Form::on_submit) handlers of the forms inside, the
//!    innermost first, then the form's own, then the form's Ajax behavior for `submit`, when it has one
//!    ([`ComponentExt::on`](crate::ComponentExt::on)), which adds the components the Ajax answer updates (#10); the
//!    Ajax behaviors of the forms inside it do not run.
//!
//! What the event leaves, its messages and a refused input, is kept with the version of the page's state it made: the
//! page shows it next, and shows it again when that version is reloaded; the next event starts without it. A field
//! with an error message gets `aria-invalid="true"` and the class `bails-invalid`.
//!
//! The handlers are those of [`Link`](crate::Link): they change the state and may add messages
//! ([`EventContext::success`] and its kin), or send the browser to another page. While a button's handler runs, the
//! context acts for the button: its [`path`](EventContext::path) is the button's, and so are its texts; while a form's
//! handler runs, for that form.
//!
//! The JavaScript client sends a submit by Ajax, and it goes through the same steps. When no handler adds components
//! to update, the browser loads the page's new version whole, as it does without JavaScript: after a refused input
//! too, unless the form's [`on_error`](Form::on_error) handler adds the components that show it, such as the form and
//! its feedback panel (#63).
//!
//! # Files
//!
//! A [`FileField`] takes one file and a [`FilesField`] several, as Wicket's `FileUploadField` and
//! `MultiFileUploadField` (#177): their value in the state is an [`UploadedFile`], which a handler reads or
//! [persists](UploadedFile::persist), as a photo kept where the application keeps its files.
//!
//! ```
//! use bails::form::{FileField, FileType, FilesField, UploadedFile};
//! use bails::{Button, lens};
//!
//! #[derive(Default, serde::Serialize, serde::Deserialize)]
//! struct Claim {
//!     photo: Option<UploadedFile>,
//!     attachments: Vec<UploadedFile>,
//! }
//!
//! let photo = FileField::new(lens!(Claim => photo))
//!     .required()
//!     .max_size(5 * 1024 * 1024)
//!     .types(&[FileType::Jpeg, FileType::Png]);
//! let attachments = FilesField::new(lens!(Claim => attachments))
//!     .max_files(5)
//!     .max_total(20 * 1024 * 1024);
//! let save = Button::new(|claim: &mut Claim, _| {
//!     if let Some(photo) = claim.photo.take() {
//!         photo.persist("/srv/claims/42.jpg").expect("the photo is kept");
//!     }
//! });
//! # fn of<C: bails::Component<Claim>>(_: C) {}
//! # of(photo);
//! # of(attachments);
//! # of(save);
//! ```
//!
//! A submit whose form holds a file goes as `multipart/form-data` (#66): the JavaScript client sends it so, and a
//! browser without it as the form's `enctype` says, which the form sets to `multipart/form-data` when a control in it
//! takes files, as it renders them (#124); a component that writes its file input itself, not with
//! [`RenderContext::open_tag`], tells it with [`RenderContext::takes_files`]. Bails reads the body as it comes: its text
//! parts are the fields, as in any submit, and each file goes on once the request token before it proved where the
//! request comes from:
//!
//! - The control of a file field is named with the field's grant, `photo~<grant>`: its limits and kinds, signed for
//!   the session and the page. Bails keeps its files itself, as their bytes come, in memory while they are small and
//!   else in a private temporary directory ([`upload_dir`](crate::AppBuilder::upload_dir)), and refuses one as soon
//!   as it passes the field's limits or its first bytes show a kind the field does not take, without keeping the rest.
//!   The field reads the id Bails gave each file ([`PageContext::uploaded_file`](crate::PageContext::uploaded_file)),
//!   a random one, so an id the browser makes up names none. Whatever the handler does not persist is deleted when the
//!   request ends, however it ends: answered, refused, panicked, or dropped as its body came.
//! - Any other file goes to the application's [`FileParts`] ([`AppBuilder::file_parts`](crate::AppBuilder::file_parts)),
//!   which keeps its bytes as they come and gives the text the field reads as its input in place of the file, such as
//!   the id it keeps the file under, as the resumable upload field of a widgets crate does. A field tells the values
//!   made for it by its path ([`PageContext::field_path`](crate::PageContext::field_path)).
//!
//! A file refused, by its field's limits or by the application, is its field's error (step 3). A file is kept only
//! when the whole body came, within the application's limits: the [fields'](crate::AppBuilder::body_limit), the
//! [files'](crate::AppBuilder::file_limit) and their [number](crate::AppBuilder::file_count_limit).
//!
//! A form can have limits of its own, larger or smaller than the application's (#1584): [`Form::body_limit`],
//! [`Form::file_limit`] and [`Form::file_count_limit`]. The URLs of its events carry them, signed for the session, the
//! page and the form, so the server knows them before it reads the body, and no request raises them. A submit past one
//! of them is refused with an error of the form, and nothing of it is taken; one past both the form's and the
//! application's is cut off and answered with 413.
//!
//! While an Ajax submit sends its files, an [`UploadProgress`] in the form, on a `<progress>`, shows how much of them
//! went, as Wicket's `UploadProgressBar`; the page's veil waits for the last byte, so that it covers no bar. The page's
//! scripts hear the same as the topic `/ajax/call/progress` and the `progress` of their Ajax call listeners.
//!
//! These fields send their files whole, with the form. For large files over a slow or broken connection, the resumable
//! upload field of a widgets crate sends them in pieces before the form is submitted, which pause, resume and go on
//! where they stopped; it needs the widgets' scripts and a store of its pieces. A photo or a few
//! documents of a few megabytes are this module's fields' to take; a video, or files that must survive a train
//! going into a tunnel, the uploader's.
//!
//! # A field's change
//!
//! A field can take its input on its own, before the form is submitted, when the page shows its value elsewhere at
//! once: [`ComponentExt::on_update`](crate::ComponentExt::on_update) sends an event of the field, such as `change`, by
//! Ajax with its input, which the field converts, checks and writes into the state as on a submit, before the
//! behavior's handler runs, as Wicket's `AjaxFormComponentUpdatingBehavior` (#64). When the field refuses it, the
//! field gets its error message and keeps the input, and the handler of
//! [`on_update_error`](crate::ComponentExt::on_update_error) runs instead.
//! [`ComponentExt::on_change`](crate::ComponentExt::on_change) does so at each change of its value, as Wicket's
//! `OnChangeAjaxBehavior`, once the user stopped typing into a control one types into (#186). An Ajax behavior of a
//! [`RadioChoice`] or a [`CheckBoxMultipleChoice`] takes every box of the group that is checked (#211).
//!
//! A [validating](Form::validating) form checks all its input as the user types, as Wicket's
//! `AjaxFormValidatingBehavior`, and takes none of it: each field it refuses gets its message, every field keeps what
//! was typed, and the form's handler adds what shows them (#186).
//!
//! # Forms inside forms
//!
//! A form inside another renders as a `<div>` (#142), as in Wicket, and its fields go with the outer form's when the
//! browser posts it: they are named after their paths from the outermost form ([Names](#names)), so the two forms'
//! fields keep apart.
//!
//! A submit processes the form around the button that submitted it, and with it, as Wicket does, every form inside
//! it, at any depth, as one (#163): a panel with a form of its own, an address, inside a person's form is saved by the
//! person's «Save». Every field of them all is read, checked and written first, then each form's own validators run
//! (steps 3 and 4 above); a failure in any of them refuses the whole submit, and its message shows beside its field.
//! Only when nothing failed do the handlers run: the button's, then the [`on_submit`](Form::on_submit) handlers of
//! the forms inside, the innermost first, then the submitted form's. A refused submit runs the
//! [`on_error`](Form::on_error) handlers of the forms that hold a failure, in them or in a form inside them, the
//! innermost first, then the submitted form's. Each runs with the context acting for its form, so a form inside
//! another adds its own parts to the Ajax answer, as the wizard of a widgets crate does, which renders them with their
//! names from the outermost form and the input they were sent. A form inside that is hidden or disabled is left out,
//! with its fields, as a hidden or disabled field is; and so is an [independent](Form::independent) one, with the
//! forms inside it: only its own buttons submit it.
//!
//! A form inside another is submitted by its own buttons, and then processes only itself, with the forms inside it,
//! not the form around it. With the JavaScript client, the submit goes to the form around the button that submitted
//! it, and Enter in a field of the inner form submits the inner form, with its first button, as a browser does a form
//! of its own.
//!
//! A form that [takes the submits of the forms inside it](Form::takes_inner_submits) is processed in their place
//! (#1609): a submit of one of them, at any depth, by its button or Enter, is a submit of the outermost form around it
//! that does, with all its fields, so a panel with a form and a button of its own saves the whole page it is in. The
//! handlers run as when that form is submitted, after the inner button's. An [independent](Form::independent) form
//! wins: it, and the forms inside it, submit none of the forms around it.
//!
//! Without the client, the inner form's buttons post the outer `<form>` to the inner form's `submit`, with
//! their `formaction`; Enter in a field is the browser's: it submits the outer `<form>` with its first button, so the
//! form that button belongs to processes it, or the outer form when it has none.
//!
//! # Names
//!
//! A field's form control, and a button, get the name of their path from the form: `name` for `form:name`,
//! `address:street` for `form:address:street`, `rows:7:quantity` for a row's field; from the outermost form in a form
//! inside another, `inner:note` for `form:inner:note`, as in Wicket. So a field must not be the form's child
//! `bails-state` or `bails-token`, the names of the page's tokens.
//!
//! # Messages
//!
//! The messages of conversion and validation are texts (#11): looked up for the field, as `form-name-required` then
//! `required` in its templates' bundles, then `required` in the application's, in the page's language; else Bails'
//! default message, in English. Each gets the argument `$label`, the field's
//! [label](crate::ComponentExt::label), else its text `label` (`form-name-label`), else the `<bails:label>` of its label in the
//! template (#1583), or its id when it has none, and `$input`, what it was sent: its first 256 characters, and `…` when it was sent more. The
//! keys, with their own arguments:
//!
//! | Key | Arguments | Default message |
//! |---|---|---|
//! | `required` | | Name is required. |
//! | `not-an-integer` | `$example` | Name must be a whole number. |
//! | `not-a-number` | `$example` | Name must be a number. |
//! | `not-a-boolean` | `$example` | Name must be true or false. |
//! | `not-a-character` | `$example` | Name must be a single character. |
//! | `not-a-date` | `$example` | Name must be a date, such as 2026-12-31. |
//! | `not-a-time` | `$example` | Name must be a time, such as 14:30. |
//! | `not-a-date-time` | `$example` | Name must be a date and a time, such as 2026-12-31T14:30. |
//! | `not-a-uuid` | `$example` | Name must be a UUID, such as 67e55044-10b1-426f-9247-bb680e5fe0c8. |
//! | `not-in-mask` | `$example` | Name must be written as (###) ###-####. |
//! | `not-json` | `$line`, `$column` | Name must be JSON, which it stops being at line 2, column 8. |
//! | `not-a-choice` | | Name must be one of the choices. |
//! | `empty-choice` | | Choose one: no message, but the label of an [`OptionalChoice`]'s empty option. |
//! | `too-short`, `too-long` | `$min`, `$max` | Name must be at least 2 characters long. |
//! | `already-sent` | | This form was already sent. Check it before you send it again. |
//! | `form-too-large` | `$size` | This form takes at most 2 MB of text: shorten it. |
//! | `form-files-too-large` | `$size` | This form takes at most 20 MB of files together. |
//! | `form-too-many-files` | `$count` | This form takes at most 5 files. |
//! | `input-not-kept` | | Name could not be kept, as the form held too much: type it again. |
//! | `length-out-of-range` | `$min`, `$max` | Name must be between 2 and 40 characters long. |
//! | `too-few`, `too-many` | `$min`, `$max` | Topics takes at least 2 choices. |
//! | `count-out-of-range` | `$min`, `$max` | Topics takes between 2 and 4 choices. |
//! | `too-small`, `too-large` | `$min`, `$max` | Name must be at least 18. |
//! | `out-of-range` | `$min`, `$max` | Name must be between 1 and 9. |
//! | `not-more-than`, `not-less-than` | `$min`, `$max` | Name must be more than 0. |
//! | `off-step` | `$step`, `$min` | Name must go in steps of 5 from 1. |
//! | `not-one-of` | `$values` | Name must be one of these: open, closed. |
//! | `too-many-digits` | `$whole`, `$decimals` | Name takes at most 2 digits before the decimal point and 2 after it. |
//! | `no-match` | `$pattern` | Name is not in the expected form. |
//! | `not-an-email` | | Name must be an email address, such as `name@example.com`. |
//! | `not-a-url` | `$schemes` | Name must be a web address, such as `https://example.com`. |
//! | `not-a-card-number` | | Name must be a valid card number. |
//! | `not-equal` | `$other` | Repeat must be the same as Email. |
//! | `not-the-same` | | Repeat must match the field it repeats. |
//! | `file-too-large` | `$file`, `$size` | Photo takes files of at most 2 MB: beach.png is larger. |
//! | `files-too-large` | `$size` | Attachments takes at most 20 MB of files together. |
//! | `too-many-files` | `$count` | Attachments takes at most 5 files. |
//! | `file-wrong-type` | `$file` | Photo does not take files of the kind of notes.txt. |
//! | `file-grant` | | Photo cannot take the file from this page: reload the page and choose the file again. |
//! | `file-no-room` | | Photo cannot take the file now: the server has no room for it. Try again later. |
//!
//! The `$example` of a conversion's key is what Bails' converters take, as the field reads it: `1234.56`, `2026-12-31`,
//! or, in a [localized](crate::TextField::localized) field, `1234,56` and `31/12/2026` in Spain (#244). A converter
//! of an application's own gives it only if it says so, so a text that shows it is one of Bails' types' fields.
//! A range's `$min` and `$max` are its bounds as a text writes them: an integer as it is, a decimal or a date in the
//! request's locale.
//!
//! An integer too large or too small for its type gives `too-large` or `too-small` with the type's bounds. The
//! application's own validators name their own keys, or give a text as it is ([`ValidationError::text`]).
//!
//! All of them are written in English, German, Spanish and French ([`form_text_languages`]), which an application adds
//! under its own texts with [`FormTextsExt::form_texts`]: its own keys win, and [`Texts::check`](crate::Texts::check)
//! names those it lacks in any other language. [`FileTextsExt::file_texts`] adds the file fields' alone.
//!
//! # Input size
//!
//! A field may say how many characters each of its values takes at most ([`Field::max_length`]): a [`TextField`]
//! takes [`TEXT_FIELD_MAX_LENGTH`], 4 096, and a [`TextArea`] [`TEXT_AREA_MAX_LENGTH`], 16 384, unless their
//! `max_length` says another number (#379). Longer input is refused with `too-long` and `$max` before it is converted,
//! whatever the field's type, and is not kept: the field shows empty, with its message. Both write the number as the
//! element's `maxlength`, where the element takes one, so the browser stops the user first; a line break, which a
//! browser sends as CRLF, counts as one character, as the browser counts it. That is a guard of what the server takes;
//! a rule of the application on a text's length is a [`Length`] validator.
//!
//! A refused form keeps the input of all its fields, so they show what the user typed. What it keeps goes with the
//! version of the page's state, whose size has a limit ([`AppBuilder::state_limit`](crate::AppBuilder::state_limit),
//! 64 KiB by default), so a form keeps its fields' input, with its messages, only within the room the state leaves,
//! less 2 KiB for the messages its [`on_error`](Form::on_error) handlers add. When the input takes more, fields drop
//! theirs, and show empty, until the rest fits: first those with an error, which have their message, then the others,
//! which get the message `input-not-kept`; in each, the field sent the most bytes first, and of those sent as many,
//! the last in the form first, so the form keeps its first fields, and the same submit always keeps the same. Should
//! the handlers' messages still not leave room for the input, it is dropped whole. So a form answers with its
//! messages, by Ajax and without JavaScript, whatever it was sent: only a page whose state, without the input, takes
//! more than the limit is an error.

mod bounds;
#[cfg(feature = "regex")]
mod browser_pattern;
mod choice_attributes;
mod choices;
#[cfg(feature = "validator")]
mod constraints;
mod convert;
mod dependents;
mod disabled;
mod editable;
mod feedback;
mod fields;
mod file_fields;
mod file_type;
mod files;
mod groups;
mod limits;
mod lists;
mod mask;
#[cfg(feature = "formats")]
mod names;
mod option_groups;
mod optional_choice;
mod outside;
mod panel;
mod process;
pub(crate) mod room;
mod rules;
mod sorted_choices;
mod text_choices;
mod unshown;
mod uploaded;
mod validate;

use std::future::ready;

use crate::ajax::{
    AjaxAttributes, EVENT_ATTRIBUTE_PREFIX, SENT_TWICE_ATTRIBUTE, STATE_FIELD, TOKEN_FIELD, TYPING_DEBOUNCE,
    VALIDATE_EVENT,
};
use crate::asset::Asset;
use crate::component::{child_ids_of, child_of, for_each_child_of, no_such_event, warn_once};
use crate::handle::{Address, Handle, Named};
use crate::handler::{Awaited, EventHandler};
use crate::{
    BoxFuture, Child, Children, Component, Event, EventContext, Given, Head, Markup, Mode, PageContext, RenderContext,
    Result, WithChildren,
};

pub use crate::tag_attributes::TagAttributes;
pub use bounds::{Bounds, TextBounds};
pub use choice_attributes::{WithAttributes, WithLabelAttributes};
pub use choices::{CHOICE_CLASS, CheckBoxMultipleChoice, LabelPosition, RadioChoice};
#[cfg(feature = "validator")]
pub use constraints::Constraints;
pub use convert::{Convert, Converter, TypeConverter};
pub(crate) use dependents::{Checking, Outcome, Outcomes};
pub use dependents::{Dependencies, Depending};
#[doc(hidden)]
pub use disabled::DisabledValues;
pub use disabled::{DisabledWhen, NeverDisabled};
pub use editable::{EDITABLE_LABEL_CLASS, EDITABLE_LABEL_EMPTY_CLASS, EditableLabel};
pub use feedback::{EventMessages, Feedback, FeedbackItem, FeedbackPanel, Level, Message, MessageFilter, MessageText};
pub(crate) use feedback::{
    MessagesOf, NEXT_PAGE_MESSAGES, Naming, PagePanels, Panels, PlainFeedback, TextFeedback, has_messages,
    no_panel_shows,
};
pub use fields::{
    CheckBox, ChoiceRenderer, DisplayChoices, DropDownChoice, PasswordField, TEXT_AREA_MAX_LENGTH,
    TEXT_FIELD_MAX_LENGTH, TextArea, TextField,
};
pub use file_fields::{
    FileControl, FileField, FileTextsExt, FilesField, LimitsOf, UploadProgress, file_text_languages,
};
pub use file_type::FileType;
pub use files::{FilePart, FileParts, FileSink};
pub use groups::{Check, CheckGroup, CheckGroupSelector, Radio, RadioGroup};
pub use limits::FormLimits;
pub use lists::{ListChoice, ListMultipleChoice};
pub use mask::{Mask, MaskError};
#[cfg(feature = "formats")]
pub use names::{CountryNames, LanguageNames};
pub use option_groups::{ChoiceGroup, ChoiceGroups, Ungrouped};
pub(crate) use optional_choice::EmptyText;
pub use optional_choice::OptionalChoice;
pub(crate) use outside::{Outside, find as outside_button, path as outside_path, write_submits};
pub use panel::FieldPanel;
pub(crate) use panel::{AroundParts, Reading};
pub use rules::{Constrained, Constraint, FormRules, Rules};
pub use sorted_choices::{LabelOrder, SortedByLabel, arranged};
pub use text_choices::{ChoiceKey, TextChoices};
pub(crate) use unshown::{Told, note_shown, warn_kept, warn_unshown};
pub use uploaded::UploadedFile;
#[cfg(feature = "decimal")]
pub use validate::Digits;
pub(crate) use validate::Later;
#[cfg(feature = "regex")]
pub use validate::Pattern;
pub use validate::{
    Awaiting, CardNetwork, Checked, Checks, Count, CreditCard, Email, Equal, EqualValue, FormTextsExt, Length, OneOf,
    Range, StepRange, Steps, Unchecked, Url, ValidationError, Validator, form_text_languages, validate_changing,
    validate_within,
};

pub(crate) use file_fields::GRANT_SEPARATOR;
pub(crate) use limits::Brought;
pub use process::update_field;
pub(crate) use process::{Sent, submit, validate};
pub(crate) use uploaded::{
    FileLimits, Spool, Stop, TempStore, UploadedFiles, human_size as uploaded_human_size, keys as file_keys,
};
use validate::default_message;

/// The class a field with an error message gets, besides `aria-invalid="true"`.
pub const INVALID_CLASS: &str = "bails-invalid";

/// The class of the label of a field that must be filled (#1158), one with a `bails:for` that names it.
pub const REQUIRED_CLASS: &str = "bails-required";

/// The class of the label of a disabled field (#1158), one with a `bails:for` that names it.
pub const DISABLED_CLASS: &str = "bails-disabled";

/// The class of the hidden button Enter presses in a form with a [default button](Form::default_button).
pub const DEFAULT_BUTTON_CLASS: &str = "bails-default-button";

/// What hides the [`DEFAULT_BUTTON_CLASS`]: off sight but rendered, as a browser may pass over one that is not; and
/// what makes an [`EditableLabel`] look as the text around it.
pub(crate) static STYLE: Asset = Asset::new(
    "form.css",
    "text/css; charset=utf-8",
    include_bytes!("../../assets/form.css"),
)
.minified_already();

/// What a component is to a form; see [`Component::form_part`].
///
/// A component that wraps another one and is a form part of its own, with another state, as
/// [`InState`](crate::InState) is, implements every method of [`FormHandler`], [`Field`] and [`Submitter`] by calling
/// the wrapped one's. A method it leaves to the trait's default hides what the wrapped one is: a file field is then
/// read by a check as the user types, or an independent form is processed with the form around it (#384).
/// `bails_test::Probe` checks a wrapper for this, and a method added to these traits gets an answer there that is not
/// its default.
pub enum FormPart<'a, S> {
    /// A form, whose `submit` Bails processes.
    Form(&'a dyn FormHandler<S>),
    /// A field, whose input the form reads.
    Field(&'a dyn Field<S>),
    /// A button that submits the form.
    Button(&'a dyn Submitter<S>),
}

/// What becomes of a form's submit sent again before the page showed what the first one made (#1043), as by a double
/// click, or again from the same render: [`Form::sent_twice`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SentTwice {
    /// It runs nothing, and is answered as the first was: the user is told nothing.
    #[default]
    Answered,
    /// It runs nothing, and the form gets the error `already-sent`, as one that refuses its input; or, when the page
    /// shows errors already, it keeps them.
    Refused,
    /// It runs as the first did, on the page the first left: a double click does the work twice.
    Runs,
}

/// What Bails asks of a form when it is submitted, besides its children: its own checks and its handler.
pub trait FormHandler<S>: Send + Sync {
    /// The form's own checks, of the state with every field's input written into it: one error for each that fails.
    /// They read the values the components around the form give, its own included, with [`PageContext::given`], as the
    /// submit came (#1085).
    fn validate(&self, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError>;

    /// The checks of a submit by the form's own button at the path `button` from it, `None` for any other submit (#1205):
    /// those of [`validate`](Self::validate) by default.
    fn validate_for(&self, button: Option<&str>, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError> {
        let _ = button;
        self.validate(state, cx)
    }

    /// Whether its checks leave out by themselves the validators that depend on a field that did not pass, as those
    /// asked with [`validate_within`] are (#1580): the form is then asked for them when some of its fields are refused
    /// too, where [`PageContext::fields_passed`] is `false`. `false` by default: it is asked once every field passed.
    fn checks_dependents(&self) -> bool {
        false
    }

    /// Runs when the input passed every check, after the handler of the button that submitted the form.
    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()>;

    /// Runs when the form refused the input, once its messages were added, with the state as the fields left it;
    /// what it changes in the state is dropped with the input (#63). Nothing by default.
    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        let _ = (state, cx);
        Box::pin(ready(()))
    }

    /// Whether a submit of a form around it leaves it out, with the forms inside it: it is then processed only when
    /// it is submitted itself (#163); see [Forms inside forms](self#forms-inside-forms). `false` by default.
    fn independent(&self) -> bool {
        false
    }

    /// Whether a submit of a form inside it is a submit of this one (#1609); see [`Form::takes_inner_submits`]. `false`
    /// by default.
    fn takes_inner_submits(&self) -> bool {
        false
    }

    /// What becomes of a submit of it sent twice (#1043); see [`Form::sent_twice`].
    fn sent_twice(&self) -> SentTwice {
        SentTwice::default()
    }

    /// The limits of what a submit of it brings (#1584); see [`Form::body_limit`]. The application's by default. A form
    /// that renders with a [`Form`] of its own gives that one's.
    fn limits(&self) -> FormLimits {
        FormLimits::default()
    }

    /// Whether the form checks its input as the user types, without taking it (#186): its event
    /// [`VALIDATE_EVENT`] is then processed; see [`Form::validating`]. `false` by
    /// default.
    fn validates_as_typed(&self) -> bool {
        false
    }

    /// Runs once the form checked its input as the user typed, without taking it, the messages of what it refused
    /// added (#186); see [`Form::validating`]. What it changes in the state is dropped. Nothing by default.
    fn validated<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        let _ = (state, cx);
        Box::pin(ready(()))
    }
}

/// A field: a component whose form control the browser sends, which the form reads on a submit.
pub trait Field<S>: Send + Sync {
    /// Converts and checks `input`, the values the browser sent under the field's name (none for a check box left
    /// unchecked), and writes the value into `state`; why not, when it does not pass. A field whose place in the
    /// state is not there, as behind an `Option` that is `None`, writes nothing.
    ///
    /// It may read what the request brings, with `cx`: a field whose value the browser names by its key, as an
    /// auto-complete's chosen customer, finds the value by it in the database whose pool the application put into the
    /// request's extensions, and refuses a key that names none, or one the user may not see (#64). The form awaits
    /// its fields one after the other, in the order of the markup.
    ///
    /// It reads the values the components around the field give with [`PageContext::given`] (#347).
    ///
    /// It runs at a submit, at a field's own Ajax behavior, and, in a [validating](Form::validating) form, at every pause
    /// in the user's typing, whose writes are dropped: it does nothing besides writing the state, no database writes and
    /// no sends, and a lookup it makes runs as often.
    fn update<'a>(
        &'a self,
        input: &'a [String],
        state: &'a mut S,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, std::result::Result<(), ValidationError>>;

    /// Whether the field takes files, which only a submit sends: a form that [validates](Form::validating) as the
    /// user types leaves it out (#186). `false` by default.
    fn takes_files(&self) -> bool {
        false
    }

    /// The most characters each of the field's values may have, a line break sent as CRLF counting as one; `None`,
    /// by default, for no limit (#379). Longer input is refused with `too-long` before [`update`](Self::update) sees
    /// it, and is not kept: the field shows empty. See [Input size](self#input-size).
    fn max_length(&self) -> Option<usize> {
        None
    }

    /// Whether the field always refuses to be left empty, as its `required()` says: the label a `bails:for` points at
    /// it with gets the class [`REQUIRED_CLASS`] (#1158). `false` by default; a rule of the state is
    /// [`Component::is_required`].
    fn always_required(&self) -> bool {
        false
    }

    /// The [place](crate::Lens::place) of the state the field writes, when its lens knows it (#1587): a form's error
    /// [at that place](ValidationError::at_place) is then the field's. `None` by default.
    fn bound_to(&self, state: &S) -> Option<String> {
        let _ = state;
        None
    }

    /// Whether the form keeps what the field was sent when it refuses the submit, so the field shows it again, and
    /// gives it to its message as `$input`; `true` by default, `false` for a [`PasswordField`] (#495).
    fn keeps_input(&self) -> bool {
        true
    }
}

/// A button that submits a form, with a handler of its own.
pub trait Submitter<S>: Send + Sync {
    /// Whether the form reads, checks and writes its input before the handler runs; `false` for a Cancel button.
    fn validates(&self) -> bool {
        true
    }

    /// For a button that does not [validate](Self::validates), whether the fields keep what they were sent, and the
    /// paths of the fields the form takes into the state before the handler runs (#1383): see [`Button::keep_input`]
    /// and [`Button::take_input`]. `None`, the default, when the fields lose it.
    fn kept_input(&self) -> Option<Vec<String>> {
        None
    }

    /// Runs when the button submitted the form: when the input passed every check, or at once when the button does
    /// not [validate](Self::validates).
    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()>;

    /// The path of the form the button submits from outside it (#1153): see [`Button::submits`]. `None`, the default,
    /// for the form around it.
    fn form(&self) -> Option<String> {
        None
    }

    /// The handle of the form the button submits from outside it, when it names it so in place of its path (#1375): see
    /// [`Button::submits`]. `None` by default. A component that wraps a button gives what the button gives.
    fn form_handle(&self) -> Option<Handle> {
        None
    }

    /// Runs when the form the button submitted refused the input, once its messages were added and before the forms'
    /// own [`refuse`](FormHandler::refuse), with the state as the fields left it; what it changes in the state is
    /// dropped with the input (#1152). Nothing by default.
    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        let _ = (state, cx);
        Box::pin(ready(()))
    }
}

/// What an event of a component submits a form with (#1154): see
/// [`Component::form_submitter`].
pub struct FormSubmitter<'a, S: 'a>(Box<dyn Submitter<S> + 'a>);

impl<'a, S: 'a> FormSubmitter<'a, S> {
    /// One that does what `submitter` does.
    pub fn new(submitter: impl Submitter<S> + 'a) -> Self {
        Self(Box::new(submitter))
    }
}

impl<'a, S: 'a> std::ops::Deref for FormSubmitter<'a, S> {
    type Target = dyn Submitter<S> + 'a;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

/// A handler of a form or a button.
type Handler<S> = Box<dyn EventHandler<S>>;

/// A form: a `<form>` whose fields and buttons are its children, and which processes a submit as the
/// [module](self) says.
///
/// It sets its element's `data-bails-on-submit`, its `action` to the same URL, and `method="post"`, and writes the
/// page's tokens as its first, hidden fields, for a browser without the JavaScript client, whose post brings them
/// (#131). Disabled, it has none of them, and its fields and buttons are disabled too. When it holds a control that
/// takes files, an enabled `<input type="file">`, in a form inside it too, it gets `enctype="multipart/form-data"`,
/// unless its element has an `enctype` of its own, as Wicket's `Form.isMultiPart` (#124); see [Files](self#files).
///
/// A form inside another one renders as a `<div>`, as in Wicket, with its `id`, its `data-bails-on-submit` and its
/// other attributes, but without `action`, `method`, `enctype` and the tokens, which only the outer `<form>`, the one
/// the browser posts, has (#142): HTML has no form inside a form. Its template still writes it as a `<form>`, so a
/// panel can hold a form, whether it is used in a form or alone. See [Forms inside forms](self#forms-inside-forms).
pub struct Form<S, C = ()> {
    children: C,
    on_submit: Option<Handler<S>>,
    on_error: Option<Handler<S>>,
    validating: Option<Handler<S>>,
    validators: Vec<Box<dyn Validator<S>>>,
    independent: bool,
    takes_inner_submits: bool,
    sent_twice: SentTwice,
    limits: FormLimits,
    default_button: Option<Address>,
}

impl<S, C> Form<S, C> {
    /// A form of `children`: the struct the `#[template]` macro wrote for the `<form>` element.
    pub fn new(children: C) -> Self {
        Self {
            children,
            on_submit: None,
            on_error: None,
            validating: None,
            validators: Vec::new(),
            independent: false,
            takes_inner_submits: false,
            sent_twice: SentTwice::default(),
            limits: FormLimits::default(),
            default_button: None,
        }
    }

    /// The same form, where Enter in a field presses the button at `button`, its path from the form, `save` or
    /// `actions:save`, wherever the markup has it, as Wicket's `Form#setDefaultButton` (#947); without one, the
    /// browser presses the form's first button, which may be Cancel.
    ///
    /// The form writes a button off sight, which neither the Tab key nor a screen reader reaches, before its other
    /// controls, with the name, the value and the other attributes of the submit of the named one: Enter presses it
    /// without JavaScript too, and the submit is the named button's. A form inside another has its own.
    ///
    /// Rendering fails when the form has no such button, or it is hidden, disabled, or a button of a form inside it.
    ///
    /// A [`Handle`] in place of the path names the button that carries it (#1375), so moving the button inside the form
    /// breaks nothing; two that carry it in the form are an error.
    ///
    /// ```
    /// # use bails::{Form, Handle};
    /// # struct Person;
    /// # fn person<C>(children: C) -> Form<Person, C> {
    /// let save = Handle::new();
    /// // Among the children: save: Button::new(…).handle(save)
    /// Form::new(children).default_button(&save)
    /// # }
    /// ```
    pub fn default_button(mut self, button: impl Named) -> Self {
        self.default_button = Some(button.address());
        self
    }

    /// The same form, independent of the forms around it: a submit of one of them neither reads, checks nor writes
    /// its fields, nor those of the forms inside it, and runs none of its handlers; only its own buttons, or Enter in
    /// its fields with the JavaScript client, submit it (#163). A form inside another is processed with it by
    /// default; see [Forms inside forms](self#forms-inside-forms).
    ///
    /// ```
    /// # use bails::Form;
    /// # struct Person;
    /// # fn search<C>(children: C) -> Form<Person, C> {
    /// // A search box in the person's form: «Save» leaves it alone.
    /// Form::new(children).independent()
    /// # }
    /// ```
    pub fn independent(mut self) -> Self {
        self.independent = true;
        self
    }

    /// The same form, which a submit of a form inside it, at any depth, submits (#1609): by a button of the inner form,
    /// or Enter in its fields. The outermost form around it that says so is processed, with every form inside it: all
    /// their fields are converted and checked first, and nothing is written when one is refused; then the inner button's
    /// handler runs, and those of the forms, the innermost first. By default the inner form is processed alone.
    ///
    /// An [independent](Self::independent) form inside wins: a submit of it, or of a form inside it, goes no further out
    /// than it. A button that [skips validation](Button::skip_validation) runs its handler alone, as in any form, and
    /// what becomes of a submit [sent twice](Self::sent_twice) is for the inner form, the one sent, to say. A check
    /// [as the user types](Self::validating) is no submit: it stays with its own form.
    ///
    /// ```
    /// # use bails::Form;
    /// # struct Person;
    /// # fn person<C>(children: C) -> Form<Person, C> {
    /// // The «Save» of the address panel inside saves the person.
    /// Form::new(children).takes_inner_submits()
    /// # }
    /// ```
    pub fn takes_inner_submits(mut self) -> Self {
        self.takes_inner_submits = true;
        self
    }

    /// The same form, whose submit sent twice is `sent_twice` (#1043): answered as the first by default, refused with
    /// the message `already-sent`, or run too. A form inside another says it for its own submits alone.
    ///
    /// A submit sent twice goes where the first sent the browser, when it did. One with files that the browser sends
    /// twice without the JavaScript client is answered as the first was, whatever the form says.
    ///
    /// ```
    /// # use bails::{Form, form::SentTwice};
    /// # struct Invoice;
    /// # fn invoice<C>(children: C) -> Form<Invoice, C> {
    /// Form::new(children).sent_twice(SentTwice::Refused)
    /// # }
    /// ```
    pub fn sent_twice(mut self, sent_twice: SentTwice) -> Self {
        self.sent_twice = sent_twice;
        self
    }

    /// The same form, whose fields may be `bytes` together, more or less than the application's
    /// [body limit](crate::AppBuilder::body_limit), as Wicket's `Form#setMaxSize` (#1584): a page that takes a long text
    /// raises the limit of that form alone. Its other limits are [`file_limit`](Self::file_limit) and
    /// [`file_count_limit`](Self::file_count_limit); each one not given is the application's.
    ///
    /// A submit with more is refused with the form's error `form-too-large`, with `$size`, and runs its
    /// [`on_error`](Self::on_error); past the application's limit too, it is answered with 413. A button that
    /// [skips validation](Button::skip_validation) runs its handler alone, as in any form.
    ///
    /// The browser sends all the fields of the outermost form, so a form inside another counts those around it, and may
    /// bring what the form around it may; its own limit holds for its own submits.
    ///
    /// ```
    /// # use bails::Form;
    /// # struct Album;
    /// # fn album<C>(children: C) -> Form<Album, C> {
    /// Form::new(children)
    ///     .body_limit(4 * 1024 * 1024)
    ///     .file_limit(2 * 1024 * 1024 * 1024)
    ///     .file_count_limit(500)
    /// # }
    /// ```
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.limits.body = Some(bytes);
        self
    }

    /// The same form, whose files may be `bytes` together, more or less than the application's
    /// [file limit](crate::AppBuilder::file_limit), as [`body_limit`](Self::body_limit) says (#1584): past it the form
    /// gets the error `form-files-too-large`, with `$size`. The limits of its file fields hold as well.
    pub fn file_limit(mut self, bytes: u64) -> Self {
        self.limits.files = Some(bytes);
        self
    }

    /// The same form, which takes `count` files, more or less than the application's
    /// [number](crate::AppBuilder::file_count_limit), as [`body_limit`](Self::body_limit) says (#1584): past it the form
    /// gets the error `form-too-many-files`, with `$count`.
    pub fn file_count_limit(mut self, count: usize) -> Self {
        self.limits.file_count = Some(count);
        self
    }

    /// Runs `handler` when the input passed every check, after the handler of the button that submitted the form;
    /// the only handler when no button did, as when the user pressed Enter in a form without buttons.
    pub fn on_submit(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_submit = Some(Box::new(handler));
        self
    }

    /// [`on_submit`](Self::on_submit) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_submit_async(
        mut self,
        handler: impl for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    ) -> Self {
        self.on_submit = Some(Box::new(Awaited(handler)));
        self
    }

    /// Runs `handler` when the form refused the input, once the messages of what it refused were added, as Wicket's
    /// `onError` (#63). With the JavaScript client, a handler that adds components keeps the page: the Ajax answer
    /// updates them with the messages and the input the fields were sent, as the form in an open dialog, its fields
    /// and its feedback panel, and the rest of the page stays as it is. Without it, or when it adds nothing, the
    /// browser loads the page's new version whole, as it does without JavaScript.
    ///
    /// The handler sees the state as the fields left it; what it changes is dropped with the input.
    ///
    /// ```
    /// # use bails::Form;
    /// # struct Person { name: String }
    /// # fn person<C>(children: C) -> Form<Person, C> {
    /// Form::new(children).on_error(|_person: &mut Person, cx| {
    ///     cx.add_self();
    /// })
    /// # }
    /// ```
    pub fn on_error(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.on_error = Some(Box::new(handler));
        self
    }

    /// [`on_error`](Self::on_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_error_async(
        mut self,
        handler: impl for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    ) -> Self {
        self.on_error = Some(Box::new(Awaited(handler)));
        self
    }

    /// Checks the input as the user types, as Wicket's `AjaxFormValidatingBehavior` (#186): the `input` of each of
    /// its fields goes by Ajax once the user stopped typing for [`TYPING_DEBOUNCE`], with
    /// every field of the form, and the form converts and checks them as on a submit, its fields', those of the forms
    /// inside it and its own [validators](Self::validator), but takes nothing: it writes nothing into the state, and
    /// runs no button's or form's handler. Each field it refused gets its error message, and every field keeps the input
    /// it was sent, which it shows again; then `handler` runs, which adds the components that show them, as the form's
    /// feedback panel, or the form itself, whose fields keep the focus and what the user typed since. What it changes
    /// in the state is dropped with the rest, as the fields' writes are: it only adds components. The answer updates the
    /// page; it is not loaded again, whatever the handler adds.
    ///
    /// ```
    /// # use bails::{Form, Handle};
    /// # struct Signup { name: String }
    /// # fn signup<C>(children: C) -> Form<Signup, C> {
    /// let feedback = Handle::new(); // Given to the feedback panel.
    /// Form::new(children).validating(move |_: &mut Signup, cx| {
    ///     cx.add_self();
    ///     cx.add(&feedback);
    /// })
    /// # }
    /// ```
    ///
    /// The form's element gets `data-bails-on-input` with the URL of its event
    /// [`VALIDATE_EVENT`], and its calls the attributes of a debounce and of
    /// [form fields](crate::ajax::AjaxAttributes::form_fields), which its own
    /// [`ajax_attributes`](crate::ComponentExt::ajax_attributes) for `input` replace. A field with an `input` behavior
    /// of its own ([`on_update`](crate::ComponentExt::on_update)) sends its own event instead. File fields are left
    /// out: their files go with a submit. Every check is made at each call, so a field the user has not reached yet
    /// may be refused as missing; a handler that adds only the fields it wants shown leaves the others as they were.
    /// Without JavaScript nothing is sent: the form checks its input when it is submitted.
    ///
    /// Each field's [`update`](Field::update) and each validator then runs at every pause in the typing, not only at a
    /// submit: they must do nothing but convert, check and write into the state, never write to a database or send
    /// anything, and a check that looks something up, as whether a name is taken, runs that often. What limits an
    /// application's requests, as the examples' site's limit per address (#204), limits these too; and such a check
    /// tells whoever types what exists, as it would at a submit, only faster.
    pub fn validating(mut self, handler: impl Fn(&mut S, &mut EventContext<'_>) + Send + Sync + 'static) -> Self {
        self.validating = Some(Box::new(handler));
        self
    }

    /// [`validating`](Self::validating) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn validating_async(
        mut self,
        handler: impl for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync + 'static,
    ) -> Self {
        self.validating = Some(Box::new(Awaited(handler)));
        self
    }

    /// Checks the state with every field's input written into it, once every field passed its own checks: for rules
    /// across several fields. One that names the fields it reads, a [`Depending`], runs once those passed, whatever the
    /// others did (#1580). Its error is about the form, or about the field its [`at`](ValidationError::at) names, by
    /// a [`Handle`] (#1375) or by its path from the form, `at("to")`.
    ///
    /// ```
    /// # use bails::{Form, Handle, form::ValidationError};
    /// # struct Trip { from: u32, to: u32 }
    /// # fn dates<C>(children: C) -> Form<Trip, C> {
    /// let to = Handle::new();
    /// // Among the children: to: TextField::new(lens!(Trip => to)).handle(to)
    /// Form::new(children).validator(move |trip: &Trip| {
    ///     if trip.to < trip.from {
    ///         Err(ValidationError::new("before-the-start").at(&to))
    ///     } else {
    ///         Ok(())
    ///     }
    /// })
    /// # }
    /// ```
    pub fn validator(mut self, validator: impl Validator<S> + 'static) -> Self {
        self.validators.push(Box::new(validator));
        self
    }
}

impl<S, C> WithChildren for Form<S, C> {
    type Children = C;
}

impl<S, C: Children<S>> Component<S> for Form<S, C> {
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::are_deaf(&self.children)
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        fields::expect_element(markup, &["form"], "a Form")?;
        let enabled = cx.is_enabled();
        let limits_around = cx.enter_limits(self.limits);
        if enabled {
            let url = cx.event_url("submit");
            cx.set_bails_attribute("action", &url);
            cx.set_bails_attribute("method", "post");
            cx.set_bails_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}submit"), &url);
            match self.sent_twice {
                SentTwice::Answered => {}
                SentTwice::Refused => cx.set_bails_attribute(SENT_TWICE_ATTRIBUTE, "refuse"),
                SentTwice::Runs => cx.set_bails_attribute(SENT_TWICE_ATTRIBUTE, "run"),
            }
            if self.validating.is_some() {
                let url = cx.event_url(VALIDATE_EVENT);
                cx.set_bails_attribute(format!("{EVENT_ATTRIBUTE_PREFIX}input"), &url);
                cx.default_ajax_attributes("input", AjaxAttributes::new().debounce(TYPING_DEBOUNCE).form_fields());
            }
        }
        let around = cx.open_form(markup);
        if enabled && !around.is_some() {
            write_tokens(cx);
        }
        let default = self.default_button.as_ref().filter(|_| enabled);
        if let Some(button) = default {
            cx.await_default_button(button, markup)?;
        }
        let mut result = cx.render_body(markup, &self.children, state);
        if default.is_some() {
            let written = cx.write_default_button(markup);
            result = result.and(written);
        }
        cx.close_form(markup, around);
        cx.leave_limits(limits_around);
        result
    }

    fn head(&self, _state: &S, head: &mut Head<'_>) -> Result<()> {
        if self.default_button.is_some() {
            head.style(STYLE.url());
        }
        Ok(())
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    /// A `submit` comes here after Bails processed it and its handlers ran: there is nothing left to do.
    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        _state: &'a mut S,
        _cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        let result = if event.name() == "submit" {
            Ok(())
        } else {
            Err(no_such_event(event))
        };
        Box::pin(std::future::ready(result))
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Form(self))
    }

    fn provide(&self, state: &S, given: &mut Given<'_>) {
        FormRules::give(&self.validators, state, given);
    }
}

impl<S, C: Children<S>> FormHandler<S> for Form<S, C> {
    fn validate(&self, state: &S, cx: &PageContext<'_>) -> Vec<ValidationError> {
        self.validators
            .iter()
            .filter_map(|validator| validate_within(validator.as_ref(), state, cx, "").err())
            .collect()
    }

    fn checks_dependents(&self) -> bool {
        true
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match &self.on_submit {
            Some(handler) => handler.handle(state, cx),
            None => Box::pin(ready(())),
        }
    }

    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match &self.on_error {
            Some(handler) => handler.handle(state, cx),
            None => Box::pin(ready(())),
        }
    }

    fn independent(&self) -> bool {
        self.independent
    }

    fn takes_inner_submits(&self) -> bool {
        self.takes_inner_submits
    }

    fn sent_twice(&self) -> SentTwice {
        self.sent_twice
    }

    fn limits(&self) -> FormLimits {
        self.limits
    }

    fn validates_as_typed(&self) -> bool {
        self.validating.is_some()
    }

    fn validated<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        match &self.validating {
            Some(handler) => handler.handle(state, cx),
            None => Box::pin(ready(())),
        }
    }
}

/// A button that submits its form and runs a handler: a `<button>`, or an `<input type="submit">`.
///
/// It gets its name, which the browser sends when it submits the form, and `disabled` when it is disabled. Its body
/// may hold other components, with [`with_children`](Self::with_children).
///
/// Without a form around it, nor one named with [`submits`](Self::submits), it has nothing to submit: a click sends no
/// event, its handler never runs, and development logs a warning (#1849). There, a [`Link`](crate::Link) on the
/// `<button>` runs a handler.
pub struct Button<F, C = (), E = NoRefusal> {
    handler: F,
    refused: E,
    validates: bool,
    kept: Option<Vec<String>>,
    whole_page: bool,
    form: Option<Address>,
    children: C,
}

impl<F> Button<F> {
    /// A button that runs `handler` with the page state and the event's context once its form's input passed every
    /// check.
    pub fn new<S>(handler: F) -> Self
    where
        F: Fn(&mut S, &mut EventContext<'_>) + Send + Sync,
    {
        Self {
            handler,
            refused: NoRefusal,
            validates: true,
            kept: None,
            whole_page: false,
            form: None,
            children: (),
        }
    }
}

impl<F> Button<Awaited<F>> {
    /// [`new`](Button::new) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn new_async<S>(handler: F) -> Self
    where
        F: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync,
    {
        Self {
            handler: Awaited(handler),
            refused: NoRefusal,
            validates: true,
            kept: None,
            whole_page: false,
            form: None,
            children: (),
        }
    }
}

/// What a button does when its form refuses the input: see [`Button::on_error`].
pub trait OnRefusal<S>: Send + Sync {
    /// Runs when the form the button submitted refused the input.
    fn refused<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()>;
}

/// The [`OnRefusal`] of a button without [`Button::on_error`]: nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoRefusal;

impl<S> OnRefusal<S> for NoRefusal {
    fn refused<'a>(&'a self, _state: &'a mut S, _cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        Box::pin(ready(()))
    }
}

/// The [`OnRefusal`] of a button with [`Button::on_error`]: its handler.
#[derive(Clone, Copy, Debug)]
pub struct Refusal<H>(H);

impl<S, H> OnRefusal<S> for Refusal<H>
where
    H: EventHandler<S>,
{
    fn refused<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.0.handle(state, cx)
    }
}

impl<F, C, E> Button<F, C, E> {
    /// The same button, which runs `handler` when the form it submitted refused the input, before the forms'
    /// [`on_error`](Form::on_error), as Wicket's `AjaxButton#onError` (#1152): two buttons of a form may each react in
    /// their own way. The context acts for the button, and a handler that adds components keeps the page, as a form's
    /// does. What it changes in the state is dropped with the input.
    ///
    /// ```
    /// # use bails::{Button, Handle};
    /// # struct Person { name: String }
    /// let feedback = Handle::new(); // Given to the feedback panel.
    /// let save = Button::new(|_: &mut Person, _| {}).on_error(move |_: &mut Person, cx| {
    ///     cx.warning("Nothing was saved.");
    ///     cx.add(&feedback);
    /// });
    /// # fn of<C: bails::Component<Person>>(_: C) {}
    /// # of(save);
    /// ```
    pub fn on_error<S, H>(self, handler: H) -> Button<F, C, Refusal<H>>
    where
        H: Fn(&mut S, &mut EventContext<'_>) + Send + Sync,
    {
        Button {
            handler: self.handler,
            refused: Refusal(handler),
            validates: self.validates,
            kept: self.kept,
            whole_page: self.whole_page,
            form: self.form,
            children: self.children,
        }
    }

    /// [`on_error`](Self::on_error) with a handler that gives a future (#1150): see [`handler`](crate::handler).
    pub fn on_error_async<S, H>(self, handler: H) -> Button<F, C, Refusal<Awaited<H>>>
    where
        H: for<'a> Fn(&'a mut S, &'a mut EventContext<'_>) -> BoxFuture<'a, ()> + Send + Sync,
    {
        Button {
            handler: self.handler,
            refused: Refusal(Awaited(handler)),
            validates: self.validates,
            kept: self.kept,
            whole_page: self.whole_page,
            form: self.form,
            children: self.children,
        }
    }

    /// The same button, which runs its handler at once, without reading, checking or writing the form's input: a
    /// Cancel button. The fields lose what the user typed; with [`keep_input`](Self::keep_input), they keep it.
    pub fn skip_validation(mut self) -> Self {
        self.validates = false;
        self
    }

    /// The same button, which [skips validation](Self::skip_validation) and keeps the input, as Wicket's
    /// `setDefaultFormProcessing(false)` (#1383): «Add a line» in a form half filled. Nothing is checked or written to
    /// the state, the handler runs, and the fields show again what they were sent, as after a refused submit: a
    /// password field stays empty, and input longer than its field takes, or than the page's state has room for, is
    /// dropped with a message.
    ///
    /// The handler reads a field's input with [`EventContext::input`], and drops it with
    /// [`EventContext::clear_input`], as that of a field whose value it writes, which else shows its input still.
    ///
    /// ```
    /// # use bails::Button;
    /// # struct Order { lines: Vec<String> }
    /// let add = Button::new(|order: &mut Order, _| order.lines.push(String::new())).keep_input();
    /// # fn of<C: bails::Component<Order>>(_: C) {}
    /// # of(add);
    /// ```
    pub fn keep_input(mut self) -> Self {
        self.validates = false;
        self.kept.get_or_insert_default();
        self
    }

    /// The same button, which [keeps the input](Self::keep_input), but has the form take the field at `path` into the
    /// state before the handler runs, with its conversion and its validators, as Wicket's `processInput` (#1383); for
    /// several fields, called for each, or with the path of a component that holds them. A field of a
    /// [`FieldPanel`] is taken with its panel. The path is looked up as [`EventContext::input`]'s.
    ///
    /// When one of them is refused, it gets its error message, nothing is taken, and [`on_error`](Self::on_error)'s
    /// handler runs in place of the button's. The event fails when the form has no such field, visible and enabled.
    ///
    /// ```
    /// # use bails::Button;
    /// # struct Person { zip: String, city: String }
    /// let look_up = Button::new(|person: &mut Person, cx| {
    ///     person.city = format!("The city of {}", person.zip);
    ///     cx.clear_input("city");
    /// })
    /// .take_input("zip");
    /// # fn of<C: bails::Component<Person>>(_: C) {}
    /// # of(look_up);
    /// ```
    pub fn take_input(mut self, path: impl Into<String>) -> Self {
        self.validates = false;
        self.kept.get_or_insert_default().push(path.into());
        self
    }

    /// The same button, which posts the page whole while the JavaScript client runs (#471), as Wicket's `Button` beside
    /// an `AjaxButton`: the client leaves its submit to the browser, which posts the form as it does without the client,
    /// and loads the page the answer gives. The other buttons of the form still submit it by Ajax. It writes
    /// [`PAGE_SUBMIT_ATTRIBUTE`](crate::ajax::PAGE_SUBMIT_ATTRIBUTE).
    pub fn posts_page(mut self) -> Self {
        self.whole_page = true;
        self
    }

    /// The same button, which submits the form at `form`, a path from the page's root, from outside it (#1153): a «Save»
    /// in a page's toolbar, or in a dialog's footer. The form is processed as with a button of its own, and its element
    /// gets HTML's `form` attribute, so it works without the JavaScript client.
    ///
    /// The server refuses it while it is hidden or disabled, or for another form.
    ///
    /// A [`Handle`] in place of the path names the form that carries it (#1375), wherever it is: of several, as in a
    /// panel used twice, the one nearest to the button. Rendering fails when none does, or two are as near.
    ///
    /// ```
    /// # use bails::{Button, Handle};
    /// # struct Person { name: String }
    /// // Given to the form with `.handle(form)`.
    /// let form = Handle::new();
    /// let save = Button::new(|_: &mut Person, _| {}).submits(&form);
    /// # fn of<C: bails::Component<Person>>(_: C) {}
    /// # of(save);
    /// ```
    pub fn submits(mut self, form: impl Named) -> Self {
        self.form = Some(form.address());
        self
    }

    /// The same button, with `children` for the nested ids of its element.
    pub fn with_children<D>(self, children: D) -> Button<F, D, E> {
        Button {
            handler: self.handler,
            refused: self.refused,
            validates: self.validates,
            kept: self.kept,
            whole_page: self.whole_page,
            form: self.form,
            children,
        }
    }
}

impl<F, C, E> WithChildren for Button<F, C, E> {
    type Children = C;
}

impl<S, F, C, E> Component<S> for Button<F, C, E>
where
    F: EventHandler<S>,
    E: OnRefusal<S>,
    C: Children<S>,
{
    fn deaf() -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn is_deaf(&self) -> bool {
        <C as Children<S>>::all_deaf()
    }

    fn loadless() -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn is_loadless(&self) -> bool {
        <C as Children<S>>::all_loadless()
    }

    fn handleless() -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn is_handleless(&self) -> bool {
        <C as Children<S>>::all_handleless()
    }

    fn render(&self, markup: &Markup, state: &S, cx: &mut RenderContext<'_>) -> Result<()> {
        fields::expect_element(markup, &["button", "input"], "a Button")?;
        match &self.form {
            Some(form) => outside::write(form, markup, cx)?,
            None => {
                if !cx.within_form() && crate::current::mode() == Some(Mode::Development) {
                    warn_once("button without a form", markup.location(), || {
                        format!(
                            "{}: the Button `{}` has no form around it to submit, so its handler never runs; put it in \
                             a Form, name its form with `submits`, or use a Link",
                            markup.location(),
                            cx.path()
                        )
                    });
                }
                let name = fields::control_name(cx, markup)?;
                cx.set_bails_attribute("name", &name);
            }
        }
        if !cx.is_enabled() {
            cx.set_flag("disabled");
        }
        if self.whole_page {
            cx.set_bails_attribute(crate::ajax::PAGE_SUBMIT_ATTRIBUTE, "");
        }
        cx.render_element(markup, &self.children, state)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _state: &S, id: &str) -> Option<Child<'a, S>> {
        child_of(markup, &self.children, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _state: &S,
        visit: &mut dyn FnMut(&str, Child<'_, S>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.children, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn form_part(&self) -> Option<FormPart<'_, S>> {
        Some(FormPart::Button(self))
    }
}

impl<S, F, C, E> Submitter<S> for Button<F, C, E>
where
    F: EventHandler<S>,
    E: OnRefusal<S>,
    C: Children<S>,
{
    fn validates(&self) -> bool {
        self.validates
    }

    fn kept_input(&self) -> Option<Vec<String>> {
        self.kept.clone()
    }

    fn form(&self) -> Option<String> {
        self.form.as_ref()?.path().map(str::to_owned)
    }

    fn form_handle(&self) -> Option<Handle> {
        self.form.as_ref()?.handle()
    }

    fn submit<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.handler.handle(state, cx)
    }

    fn refuse<'a>(&'a self, state: &'a mut S, cx: &'a mut EventContext<'_>) -> BoxFuture<'a, ()> {
        self.refused.refused(state, cx)
    }
}

/// The names of the page's tokens in the request's body, which no field may take.
const RESERVED_NAMES: [&str; 2] = [STATE_FIELD, TOKEN_FIELD];

/// Writes the state token of the render's events (#176) and the session's request token as the first fields of a form, hidden, so a browser
/// without the JavaScript client posts them as the client does (#131): first, before any file of a
/// `multipart/form-data` post, which the server takes only after the request token. Only the outermost form writes
/// them, the one the browser submits, and only in a page, which has the tokens; one that takes events without a session
/// (#1611) has no request token.
fn write_tokens(cx: &mut RenderContext<'_>) {
    let Some(state) = cx.event_state_token().map(str::to_owned) else {
        return;
    };
    let token = cx.request_token().map(str::to_owned);
    let fields = [(STATE_FIELD, Some(state)), (TOKEN_FIELD, token)];
    for (name, value) in fields
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
    {
        let out = cx.out();
        out.markup("<input type=\"hidden\"");
        out.attribute("name", name);
        out.attribute("value", &value);
        out.markup(">");
    }
}

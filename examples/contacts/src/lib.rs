//! The contacts: an address book whose contacts are added in a dialog of Advanced Widgets, with notifications (#63).
//!
//! «New contact» opens the dialog, a panel of the page whose state, open or closed, is kept in the page's: loaded
//! again, the page shows it as it was. Its form refuses a contact without a name, or with an email that is not one,
//! by Ajax: the form alone is written again, with its errors, and the dialog stays open; without the client the page
//! loads whole, with the dialog open. Saved, the dialog closes and a notification says so. A name already in the book
//! opens a second dialog over the first, asking whether to add another; each closes by itself, with Escape, its
//! close button, «Cancel» or «Back», and the server follows. Closing the first without saving tells that nobody was
//! added.
//!
//! The notifications show what the handlers send, `cx.notify`, kept across a redirect, and the page's feedback messages
//! about the list, such as a contact removed, which the server renders and which show without JavaScript too (#229).
//!
//! «Show», next to a contact with an email, shows the email under the list, with its caption and a link that hides it
//! again, in an enclosure (#158): the paragraph shows while its child, the email's link, is visible. The handlers
//! update the email's link alone, and the paragraph comes and goes with it.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own: the page's, its form's
//! labels and messages, and what the handlers say, looked up in the request's language, chosen by the browser's
//! `Accept-Language`.
//!
//! `main.rs` serves the application on Axum, and `tests/contacts.rs` drives it with the tester.

use antilia_widgets::{
    Dialog, DialogClose, DialogSize, DialogState, Notifications, NotifyExt, WidgetTextsExt, WidgetsExt,
};
use bails::asset::Asset;
use bails::component::{child_ids_of, child_of, for_each_child_of};
use bails::form::{FeedbackPanel, FormTextsExt, Level, ValidationError};
use bails::{
    App, AppBuilder, Args, Button, Child, Children, Component, ComponentExt, Container, EventContext, Form, Handle,
    Head, Label, Link, ListView, Markup, Mode, Page, PageContext, RenderContext, Result, TextField, Texts,
    WithChildren, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

const TWICE: Handle = Handle::new();
const EDIT: Handle = Handle::new();
const PEOPLE: Handle = Handle::new();
const CHOSEN: Handle = Handle::new();
const NOTIFICATIONS: Handle = Handle::new();
const FORM: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

/// A contact.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Contact {
    /// The name.
    pub name: String,
    /// The email, if any.
    pub email: String,
}

/// What the page keeps between requests.
#[derive(Default, Serialize, Deserialize)]
pub struct Contacts {
    /// The contacts, in the order they came.
    pub people: Vec<Contact>,
    /// The contact the dialog edits.
    pub draft: Contact,
    /// The dialog that adds a contact.
    pub edit: DialogState,
    /// The dialog over it, which asks whether to add a name the book has.
    pub twice: DialogState,
    /// The contact whose email the page shows under the list, if any.
    pub chosen: Option<usize>,
}

impl Contacts {
    /// Adds the draft, closes the dialogs and says so.
    fn add(&mut self, cx: &mut EventContext<'_>) {
        let contact = std::mem::take(&mut self.draft);
        let added = said(cx, "added", &contact.name);
        cx.notify(Level::Success, added);
        self.people.push(contact);
        // Inside the other dialog, which shows nothing it holds once closed, so closing that one updates both.
        self.twice = DialogState::default();
        self.edit.close(cx, &EDIT);
        cx.add(&PEOPLE);
    }
}

/// The page, at `/`.
pub struct ContactsPage;

impl Page for ContactsPage {
    type Params = ();
    type State = Contacts;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Contacts> {
        Ok(Contacts {
            people: vec![Contact {
                name: "Ada Lovelace".into(),
                email: "ada@example.com".into(),
            }],
            ..Contacts::default()
        })
    }

    fn build(_contacts: &Contacts) -> Box<dyn Component<Contacts>> {
        Box::new(PageView {
            page: Body(page_view::Page {
                site_bar: SiteBar::new(),
                notifications: Notifications::new().feedback_within(&PEOPLE).handle(NOTIFICATIONS),
                people: Container::new(page_view::page::People {
                    empty: Container::empty().visible_when(|contacts: &Contacts| contacts.people.is_empty()),
                    rows: ListView::new(
                        |contacts: &Contacts| (0..contacts.people.len()).collect::<Vec<_>>(),
                        |index: usize| page_view::page::people::Rows {
                            name: Label::new(move |contacts: &Contacts| contacts.people[index].name.clone()),
                            email: Label::new(move |contacts: &Contacts| contacts.people[index].email.clone()),
                            show: Link::new(move |contacts: &mut Contacts, cx| {
                                contacts.chosen = Some(index);
                                // The email's link alone: its enclosure, the paragraph, shows with it.
                                cx.add(&CHOSEN);
                            })
                            .visible_when(move |contacts: &Contacts| !contacts.people[index].email.is_empty()),
                            remove: Link::new(move |contacts: &mut Contacts, cx| {
                                if index < contacts.people.len() {
                                    let removed = contacts.people.remove(index);
                                    let said = said(cx, "removed", &removed.name);
                                    cx.success(said);
                                    contacts.chosen = match contacts.chosen {
                                        Some(chosen) if chosen == index => None,
                                        Some(chosen) if chosen > index => Some(chosen - 1),
                                        chosen => chosen,
                                    };
                                }
                                cx.add(&PEOPLE);
                                cx.add(&CHOSEN);
                                cx.add(&NOTIFICATIONS);
                            }),
                        },
                    ),
                })
                .handle(PEOPLE),
                whose: Label::new(|contacts: &Contacts| {
                    chosen(contacts).map(|contact| contact.name.clone()).unwrap_or_default()
                }),
                chosen: Label::new(|contacts: &Contacts| {
                    chosen(contacts)
                        .map(|contact| contact.email.clone())
                        .unwrap_or_default()
                })
                .set_attribute("href", |contacts: &Contacts| {
                    format!(
                        "mailto:{}",
                        chosen(contacts)
                            .map(|contact| contact.email.as_str())
                            .unwrap_or_default()
                    )
                })
                .visible_when(|contacts: &Contacts| chosen(contacts).is_some())
                .handle(CHOSEN),
                hide: Link::new(|contacts: &mut Contacts, cx| {
                    contacts.chosen = None;
                    cx.add(&CHOSEN);
                }),
                add: Link::new(|contacts: &mut Contacts, cx| contacts.edit.open(cx, &EDIT)),
                edit: Dialog::new(lens!(Contacts => edit))
                    .size(DialogSize::Medium)
                    .on_close(|contacts: &mut Contacts, cx| {
                        contacts.draft = Contact::default();
                        contacts.twice = DialogState::default();
                        let nobody = cx.text("nobody-added").unwrap_or_else(|_| "nobody-added".into());
                        cx.notify(Level::Info, nobody);
                    })
                    .with_children(page_view::page::Edit {
                        close: DialogClose::new(),
                        form: Form::new(page_view::page::edit::Form {
                            messages: FeedbackPanel::within_parent(),
                            name: TextField::new(lens!(Contacts => draft.name)).required(),
                            email: TextField::new(lens!(Contacts => draft.email))
                                .validator(|value: &String| email(value)),
                            save: Button::new(|contacts: &mut Contacts, cx| {
                                let name = contacts.draft.name.trim();
                                if contacts.people.iter().any(|contact| contact.name.trim() == name) {
                                    contacts.twice.open(cx, &TWICE);
                                    // Accepted, the form no longer shows the errors of a refused input.
                                    cx.add(&FORM);
                                } else {
                                    contacts.add(cx);
                                }
                            }),
                        })
                        // A refused input is shown in the dialog, which stays open: only the form is written again.
                        .on_error(|_: &mut Contacts, cx| cx.add(&FORM))
                        .handle(FORM),
                        twice: Dialog::new(lens!(Contacts => twice))
                            .size(DialogSize::Small)
                            .with_children(page_view::page::edit::Twice {
                                close: DialogClose::new(),
                                name: Label::new(|contacts: &Contacts| contacts.draft.name.clone()),
                                yes: Link::new(|contacts: &mut Contacts, cx| contacts.add(cx)),
                            })
                            .handle(TWICE),
                    })
                    .handle(EDIT),
            })
            .with_markup_id(),
        })
    }
}

/// What a handler says of the contact `name`: the page's text `key`, in the request's language.
fn said(cx: &EventContext<'_>, key: &str, name: &str) -> String {
    cx.text_with(key, &Args::new().with("name", name))
        .unwrap_or_else(|_| format!("{key}: {name}"))
}

/// The contact whose email the page shows, when it has one.
fn chosen(contacts: &Contacts) -> Option<&Contact> {
    contacts
        .chosen
        .and_then(|index| contacts.people.get(index))
        .filter(|contact| !contact.email.is_empty())
}

/// The page's `<body>`, which asks for the page's style sheet.
struct Body<C>(C);

impl<C> WithChildren for Body<C> {
    type Children = C;
}

impl<C: Children<Contacts>> Component<Contacts> for Body<C> {
    fn render(&self, markup: &Markup, contacts: &Contacts, cx: &mut RenderContext<'_>) -> Result<()> {
        cx.render_element(markup, &self.0, contacts)
    }

    fn child<'a>(&'a self, markup: &'a Markup, _contacts: &Contacts, id: &str) -> Option<Child<'a, Contacts>> {
        child_of(markup, &self.0, id)
    }

    fn for_each_child(
        &self,
        markup: &Markup,
        _contacts: &Contacts,
        visit: &mut dyn FnMut(&str, Child<'_, Contacts>) -> Result<()>,
    ) -> Result<()> {
        for_each_child_of(markup, &self.0, visit)
    }

    fn child_ids(&self, markup: &Markup) -> Option<Vec<&'static str>> {
        child_ids_of(markup)
    }

    fn head(&self, _contacts: &Contacts, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// Whether an email, if there is one, looks like one: a name, `@`, and a domain with a dot.
fn email(value: &str) -> std::result::Result<(), ValidationError> {
    let value = value.trim();
    let looks_like_one = value
        .split_once('@')
        .is_some_and(|(name, domain)| !name.is_empty() && domain.contains('.') && !domain.ends_with('.'));
    if value.is_empty() || looks_like_one {
        Ok(())
    } else {
        Err(ValidationError::new("not-an-email"))
    }
}

/// The application's texts, in English, Spanish, French and German, English being the default: the page's, and the
/// widgets'.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the contacts' texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<ContactsPage>("/")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode)
        .texts(texts())
}

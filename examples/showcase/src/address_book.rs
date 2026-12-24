//! The Address Book, `/address-book`: Advanced Widgets' 2,500 contacts searched by facets, each category of the filters
//! a collapsible panel, the contacts on the data table of templates.

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState, DELETE_ACTION, EDIT_ACTION, NEW_ACTION, SearchLook};
use antilia_widgets::font_awesome::{
    ADDRESS_CARD, DOWNLOAD, ERASER, FILTER_CIRCLE_XMARK, PEN, TRASH_CAN, USER_PLUS, XMARK,
};
use antilia_widgets::table::{BodyHeight, Column, Export, Place, Reading, Resizing, Selection, TableData};
use antilia_widgets::{
    Autocomplete, Button, ButtonOptions, ButtonSize, ButtonVariant, ChoiceProvider, CollapsibleActions,
    CollapsiblePanel, DatePicker, Dialog, DialogSize, DialogState, Dropdown, Scrollbar, ScrollbarAxis, SplitPanel,
    SplitSize, SplitState, fields,
};
use bails::form::{Email, ValidationError};
use bails::{
    Answer, Args, BoxFuture, CheckBox, Component, ComponentExt, ComponentPath, Container, DataPage, Download,
    DownloadMode, EventContext, Form, Handle, InState, Label, Lens, Link, ListView, Loaded, PageContext, Result,
    TextField, TrustedHtml, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::catalog::Demo;
use crate::contacts::{
    self, Contact, ContactChanges, ContactFilter, Contacts, Facet, FacetValue, MAX_EMAIL, MAX_NAME, MAX_PHONE, MOST,
    PROFESSIONS, SORTABLE,
};
use crate::frame::{Frame, Framed, demo, text, text_with, today};
use crate::names::{self, COUNTRIES};
use crate::users::exported_day;

const CARD_DIALOG: Handle = Handle::new();

#[template("address_book.html")]
struct AddressBookView;

#[template("contact_facet.html")]
struct ContactFacet;

/// The rows a page of the table shows.
const PER_PAGE: u64 = 25;

/// The row of a value a find bar suggests, with how many contacts have it.
const SUGGESTION_ROW: &str = "<span class=\"contacts-facet__suggestion\">{{@label}}\
                              <span class=\"contacts-facet__count\">{{count}}</span></span>";

/// The choices of how many rows a page shows.
const ROWS_PER_PAGE: [u64; 3] = [25, 50, 100];

/// The height of the table's body.
const BODY_HEIGHT: BodyHeight = BodyHeight::Pixels(560);

/// The filters' width at first, the least and the most the divider leaves them, and the least it leaves the contacts.
const FILTERS: SplitSize = SplitSize::Pixels(300);
const FILTERS_MIN: SplitSize = SplitSize::Pixels(220);
const FILTERS_MAX: SplitSize = SplitSize::Percent(50.0);
const CONTACTS_MIN: SplitSize = SplitSize::Pixels(420);

/// The width under which the filters are above the contacts.
const STACK_BELOW: u32 = 760;

/// What an event renders again.
const FILTERS_PART: Handle = Handle::new();
const SUMMARY_PART: Handle = Handle::new();
const CONTACTS_PART: Handle = Handle::new();

/// The actions of a row, by their texts.
const CARD: &str = "contacts-card";
const VCARD: &str = "contacts-vcard";

/// How many values of a category are listed besides those chosen.
const LISTED: usize = 6;

/// The most values the find bar of a category offers.
const MAX_FOUND: usize = 10;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AddressBook {
    pub frame: Frame,
    pub split: SplitState,
    pub contacts: CrudState<Contact, ContactFilter>,
    pub country: FacetState,
    pub birth_year: FacetState,
    pub profession: FacetState,
    /// The contact the card shows.
    pub card: Option<u32>,
    pub card_dialog: DialogState,
}

/// A category of the filters as the page shows it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FacetState {
    pub expanded: bool,
    /// What its find bar picked, which becomes a value chosen at once.
    pub find: Option<FacetValue>,
    /// Its values listed with a check box: those chosen, then the most common others.
    pub listed: Vec<Listed>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Listed {
    pub id: String,
    pub chosen: bool,
}

#[derive(Default)]
pub struct Shown {
    pub contacts: TableData<Contact>,
    /// How many contacts there are, whatever the filter.
    pub total: usize,
    /// The contact the card shows, if any.
    pub card: Option<Contact>,
    /// The values of each category, in the order of [`Facet::ALL`].
    pub values: [Vec<FacetValue>; 3],
}

type View = Loaded<AddressBook, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

fn index(facet: Facet) -> usize {
    Facet::ALL.iter().position(|other| *other == facet).unwrap_or_default()
}

impl AddressBook {
    fn facet(&self, facet: Facet) -> &FacetState {
        match facet {
            Facet::Country => &self.country,
            Facet::BirthYear => &self.birth_year,
            Facet::Profession => &self.profession,
        }
    }

    fn facet_mut(&mut self, facet: Facet) -> &mut FacetState {
        match facet {
            Facet::Country => &mut self.country,
            Facet::BirthYear => &mut self.birth_year,
            Facet::Profession => &mut self.profession,
        }
    }

    fn filter(&self) -> &ContactFilter {
        self.contacts.table().filter()
    }

    /// Lists again the values of each category for the filter: those chosen, then the most common others.
    fn list(&mut self, contacts: &ContactChanges) {
        let filter = self.filter().clone();
        for facet in Facet::ALL {
            let values = facet.values(&filter, contacts);
            let (chosen, others): (Vec<&FacetValue>, Vec<&FacetValue>) =
                values.iter().partition(|value| filter.is_chosen(facet, &value.id));
            self.facet_mut(facet).listed = chosen
                .into_iter()
                .chain(others.into_iter().take(LISTED))
                .map(|value| Listed {
                    id: value.id.clone(),
                    chosen: filter.is_chosen(facet, &value.id),
                })
                .collect();
        }
    }

    /// Counts the filters again, and the contacts they keep.
    fn counted(&mut self, cx: &mut EventContext<'_>) {
        self.list(&ContactChanges::of(cx.session()));
        cx.add(&FILTERS_PART);
        cx.add(&SUMMARY_PART);
    }

    fn change(&mut self, change: impl FnOnce(&mut ContactFilter), cx: &mut EventContext<'_>) {
        let mut filter = self.filter().clone();
        change(&mut filter);
        let table = self.contacts.table_mut();
        table.set_filter(filter);
        table.set_page(0);
        self.counted(cx);
        cx.add(&CONTACTS_PART);
    }

    /// Takes the check boxes of `facet` as they were left.
    fn ticked(&mut self, facet: Facet, cx: &mut EventContext<'_>) {
        let listed = self.facet(facet).listed.clone();
        self.change(
            |filter| {
                for value in listed {
                    filter.choose(facet, &value.id, value.chosen);
                }
            },
            cx,
        );
    }

    /// Chooses the value the find bar of `facet` picked, and empties the bar.
    fn picked(&mut self, facet: Facet, cx: &mut EventContext<'_>) {
        if let Some(value) = self.facet_mut(facet).find.take() {
            self.change(|filter| filter.choose(facet, &value.id, true), cx);
        }
    }

    fn show_card(&mut self, contact: &Contact, cx: &mut EventContext<'_>) {
        self.card = Some(contact.id);
        self.card_dialog.open(cx, &CARD_DIALOG);
    }
}

/// What `value` gives of the contact the card shows.
fn of_card(value: impl Fn(&Contact) -> String + Send + Sync + 'static) -> Label<impl Fn(&View) -> String> {
    Label::new(move |page: &View| page.data().card.as_ref().map(&value).unwrap_or_default())
}

/// How many contacts the session of the request answered holds.
fn held() -> usize {
    bails::current::request()
        .and_then(|request| request.session::<Kept>().ok().map(|kept| kept.contacts.count()))
        .unwrap_or_default()
}

/// Checks a contact: what it holds, then whether the session has room for a new one.
fn checked(contact: &Contact) -> std::result::Result<(), ValidationError> {
    contact.check()?;
    if contact.id == 0 && held() >= MOST {
        return Err(ValidationError::new("contacts-full").with("max", MOST));
    }
    Ok(())
}

/// The codes `codes`, in the order of their names.
fn named(codes: &[&'static str], name: fn(&str) -> String) -> Vec<String> {
    names::by_name(codes.iter().copied(), name)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The choices `all`, after none at all while `chosen` is none: a new contact's is chosen by the user.
fn or_none(chosen: &str, mut all: Vec<String>) -> Vec<String> {
    if chosen.is_empty() {
        all.insert(0, String::new());
    }
    all
}

/// The label of the choice `key`, empty for none, where the drop-down shows its placeholder.
fn chosen(key: &str, label: fn(&str) -> String) -> String {
    if key.is_empty() { String::new() } else { label(key) }
}

/// The title of the category `facet`, with how many of its values are chosen.
fn title(facet: Facet, page: &View) -> String {
    let name = text(&format!("contacts-facet-{}", facet.key()));
    match page.filter().chosen(facet).len() {
        0 => name,
        chosen => format!("{name} ({chosen})"),
    }
}

/// The Address Book's page.
pub struct AddressBookPage;

impl DataPage for AddressBookPage {
    type Params = ();
    type State = AddressBook;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<AddressBook> {
        let mut contacts = CrudState::new();
        contacts.table_mut().sort_by("name");
        let expanded = FacetState {
            expanded: true,
            ..FacetState::default()
        };
        let mut book = AddressBook {
            frame: Frame::of(cx),
            contacts,
            country: expanded.clone(),
            birth_year: expanded.clone(),
            profession: expanded,
            ..AddressBook::default()
        };
        book.list(&ContactChanges::of(cx.session()));
        Ok(book)
    }

    async fn load(book: &AddressBook, cx: &PageContext<'_>) -> Result<Shown> {
        let filter = book.filter();
        let changes = ContactChanges::of(cx.session());
        Ok(Shown {
            contacts: Reading::new()
                .per_page(PER_PAGE)
                .sortable(SORTABLE)
                .load(&Contacts, book.contacts.table(), cx)
                .await?,
            values: Facet::ALL.map(|facet| facet.values(filter, &changes)),
            total: changes.count(),
            card: book
                .card
                .and_then(|id| changes.get(id))
                .map(|(_, contact)| contact.shown()),
        })
    }

    async fn load_for_event(book: &AddressBook, target: &ComponentPath, cx: &PageContext<'_>) -> Result<Option<Shown>> {
        let contacts = book
            .contacts
            .rows_for_event(&Contacts, PER_PAGE, "split:second:contacts", target, cx)
            .await?;
        Ok(contacts.map(|contacts| Shown {
            contacts,
            ..Shown::default()
        }))
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(AddressBookView {
            layout: demo(page.frame.notifications, Demo::shown_by("address_book.rs")),
            split: SplitPanel::new(InState(lens!(AddressBook => split)))
                .position(FILTERS)
                .min(FILTERS_MIN)
                .max(FILTERS_MAX)
                .min_second(CONTACTS_MIN)
                .collapsible(true)
                .stack_below(STACK_BELOW)
                .with_children(address_book_view::Split {
                    first: Container::new(address_book_view::split::First {
                        filters: Container::new(address_book_view::split::first::Filters {
                            clear_all: Button::new(|_: &View| {
                                ButtonOptions::new(text("contacts-clear-all"))
                                    .icon(FILTER_CIRCLE_XMARK)
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Small)
                            })
                            .visible_when(|page: &View| !page.filter().is_empty())
                            .on("click", |page: &mut View, cx| page.change(ContactFilter::clear_all, cx)),
                            facets: Form::new(address_book_view::split::first::filters::Facets {
                                country: facet(Facet::Country),
                                birth_year: facet(Facet::BirthYear),
                                profession: facet(Facet::Profession),
                            }),
                        })
                        .handle(FILTERS_PART),
                    }),
                    second: Container::new(address_book_view::split::Second {
                        summary: Container::new(address_book_view::split::second::Summary {
                            count: Label::new(|page: &View| {
                                let data = page.data();
                                text_with(
                                    "contacts-count",
                                    &Args::new()
                                        .with("count", data.contacts.count())
                                        .with("total", data.total),
                                )
                            }),
                            chips: ListView::new(chips, |key: String| {
                                let (facet, value) = chip(&key);
                                let label = facet.label(&value);
                                let shown = label.clone();
                                address_book_view::split::second::summary::Chips {
                                    facet: Label::new(move |_: &View| text(&format!("contacts-facet-{}", facet.key()))),
                                    value: Label::new(move |_: &View| shown.clone()),
                                    remove: Link::new(move |page: &mut View, cx| {
                                        page.change(|filter| filter.choose(facet, &value, false), cx);
                                    })
                                    .set_attribute(
                                        "aria-label",
                                        move |_: &View| {
                                            text_with("contacts-chip-remove", &Args::new().with("value", label.clone()))
                                        },
                                    ),
                                }
                            }),
                        })
                        .handle(SUMMARY_PART)
                        // What the panel wrote: the filters count it too.
                        .on_announce(|_: &Changed<Contact>, page: &mut View, cx| page.counted(cx)),
                        contacts: Crud::new(Contacts, InState(lens!(AddressBook => contacts)), |page: &View| {
                            &page.data().contacts
                        })
                        .rows_per_page(PER_PAGE)
                        .with_children(address_book_view::split::second::Contacts {
                            columns: Columns::new(address_book_view::split::second::contacts::Columns {
                                number: Column::new(fields!(Contact: id))
                                    .header("grid-number")
                                    .fixed_width()
                                    .not_exported()
                                    .proportion(0.45)
                                    .min_width(40),
                                name: arranged(
                                    Column::new(fields!(Contact: initials, first_name, last_name)),
                                    1.7,
                                    130,
                                )
                                .header("contacts-name")
                                .sortable("name")
                                .export(Contact::name),
                                email: arranged(Column::new(fields!(Contact: email)), 2.2, 160)
                                    .header("contacts-email")
                                    .sortable("email"),
                                phone: arranged(Column::new(fields!(Contact: phone, tel)), 1.3, 110)
                                    .header("contacts-phone")
                                    .export(|contact: &Contact| contact.phone.clone()),
                                profession: arranged(Column::new(fields!(Contact: profession_name)), 1.3, 100)
                                    .header("contacts-profession")
                                    .sortable("profession"),
                                country: arranged(Column::new(fields!(Contact: country_name, city)), 1.5, 110)
                                    .header("contacts-country")
                                    .sortable("country")
                                    .export(|contact: &Contact| contact.country_name.clone()),
                                born: arranged(Column::new(fields!(Contact: born_on, age)), 1.5, 110)
                                    .header("contacts-born")
                                    .sortable("born")
                                    .export(|contact: &Contact| contact.born.map(exported_day)),
                                city: arranged(Column::new(fields!(Contact: city)), 1.0, 100)
                                    .header("contacts-city")
                                    .hidden(),
                            }),
                            form: Container::new(address_book_view::split::second::contacts::Form {
                                first_name: TextField::new(lens!(Contact => first_name))
                                    .required()
                                    .max_length(MAX_NAME),
                                last_name: TextField::new(lens!(Contact => last_name))
                                    .required()
                                    .max_length(MAX_NAME),
                                email: TextField::new(lens!(Contact => email))
                                    .required()
                                    .max_length(MAX_EMAIL)
                                    .validator(Email),
                                phone: TextField::new(lens!(Contact => phone)).required().max_length(MAX_PHONE),
                                country: Dropdown::new(lens!(Contact => country), |contact: &Contact| {
                                    or_none(&contact.country, named(&COUNTRIES, names::country))
                                })
                                .renderer((
                                    |code: &String| code.clone(),
                                    |code: &String| chosen(code, names::country),
                                ))
                                .required(),
                                city: TextField::new(lens!(Contact => city)).required().max_length(MAX_NAME),
                                born: DatePicker::new(lens!(Contact => born))
                                    .required()
                                    .min(contacts::first_birth_date())
                                    .max(today()),
                                profession: Dropdown::new(lens!(Contact => profession), |contact: &Contact| {
                                    or_none(&contact.profession, PROFESSIONS.map(str::to_owned).to_vec())
                                })
                                .renderer((
                                    |key: &String| key.clone(),
                                    |key: &String| chosen(key, contacts::profession),
                                ))
                                .required(),
                            }),
                        })
                        .in_navigation()
                        .search_look(
                            SearchLook::new()
                                .label("contacts-search")
                                .placeholder("contacts-search-placeholder")
                                .without_button(),
                        )
                        .table(|table| {
                            table
                                .selection(Selection::Many)
                                .selection_count()
                                .navigation(Place::Top)
                                .rows_per_page(ROWS_PER_PAGE)
                                .body_height(Some(BODY_HEIGHT))
                                .full_width(true)
                                .resizable_columns(Some(Resizing::Stretch))
                                .movable_columns()
                                .column_chooser()
                                .export(Export::csv(Contacts).file_name("contacts.csv"))
                        })
                        .dialog_size(DialogSize::Medium)
                        .own_actions_last()
                        .actions_after("number")
                        .row_action(CARD, ADDRESS_CARD, |page: &mut View, contact: &Contact, cx| {
                            page.show_card(contact, cx);
                        })
                        .row_action(VCARD, DOWNLOAD, |_: &mut View, contact: &Contact, cx| {
                            let download = Download::resource(&CONTACTS_PART, "vcard")
                                .param("id", contact.id.to_string())
                                .mode(DownloadMode::SameWindow);
                            if cx.download(download).is_err() {
                                cx.keep_page();
                            }
                        })
                        .action_icon(NEW_ACTION, USER_PLUS)
                        .action_icon(EDIT_ACTION, PEN)
                        .action_icon(DELETE_ACTION, TRASH_CAN)
                        .describe(Contact::name)
                        .validator(checked)
                        .on_search(|page: &mut View, cx| page.counted(cx))
                        .with_resource("vcard", |params, page: &mut View, cx| {
                            let contacts = ContactChanges::of(cx.session());
                            let contact = params
                                .get("id")
                                .and_then(|id| id.parse().ok())
                                .and_then(|id| contacts.get(id))
                                .map(|(_, contact)| contact)
                                .filter(|contact| page.filter().matches(contact, None))
                                .ok_or_else(|| bails::Error::new(bails::ErrorKind::NotFound, "no such contact"))?;
                            Ok(Answer::bytes("text/vcard", contact.vcard().into_bytes())
                                .download(&format!("contact-{}.vcf", contact.id)))
                        })
                        .handle(CONTACTS_PART),
                    }),
                }),
            card_dialog: Dialog::new(InState(lens!(AddressBook => card_dialog)))
                .size(DialogSize::Medium)
                .labelled_by("card-dialog-title")
                .with_children(address_book_view::CardDialog {
                    card_title: of_card(Contact::name),
                    initials: of_card(|contact| contact.initials.clone()),
                    name: of_card(Contact::name),
                    profession: of_card(|contact| contact.profession_name.clone()),
                    email: of_card(|contact| contact.email.clone()).set_attribute("href", |page: &View| {
                        page.data()
                            .card
                            .as_ref()
                            .map(|contact| format!("mailto:{}", contact.email))
                    }),
                    phone: of_card(|contact| contact.phone.clone()).set_attribute("href", |page: &View| {
                        page.data().card.as_ref().map(|contact| format!("tel:{}", contact.tel))
                    }),
                    lives: of_card(|contact| format!("{}, {}", contact.city, contact.country_name)),
                    born: of_card(|contact| contact.born_on.clone()),
                    age: of_card(|contact| contact.age.clone()),
                    close_icon: XMARK,
                })
                .handle(CARD_DIALOG),
        })
    }
}

/// A column the user hides and moves, whose share of the table's width is `share` and whose least width `min`.
fn arranged(column: Column<Contact>, share: f64, min: u16) -> Column<Contact> {
    column.hideable().movable().proportion(share).min_width(min)
}

/// The keys of the chips of the values chosen: `<category's place>-<value>`.
fn chips(page: &View) -> Vec<String> {
    Facet::ALL
        .into_iter()
        .flat_map(|facet| {
            page.filter()
                .chosen(facet)
                .iter()
                .map(move |value| format!("{}-{value}", index(facet)))
        })
        .collect()
}

/// The category and the value of the chip `key`.
fn chip(key: &str) -> (Facet, String) {
    let (place, value) = key.split_once('-').unwrap_or_default();
    let facet = place
        .parse::<usize>()
        .ok()
        .and_then(|place| Facet::ALL.get(place).copied())
        .unwrap_or(Facet::Country);
    (facet, value.to_owned())
}

/// A category of the filters: a collapsible panel whose eraser clears it, with a find bar and the values listed.
fn facet(facet: Facet) -> impl Component<View> {
    ContactFacet {
        collapsible: CollapsiblePanel::new(InState(Expanded(facet)), move |page: &View| title(facet, page))
            .remember()
            .with_children(contact_facet::Collapsible {
                actions: CollapsibleActions::new(contact_facet::collapsible::Actions {
                    clear: Button::new(move |_: &View| {
                        let name = text(&format!("contacts-facet-{}", facet.key()));
                        ButtonOptions::new(text_with("contacts-facet-clear", &Args::new().with("facet", name)))
                            .icon(ERASER)
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Small)
                            .icon_only()
                    })
                    .visible_when(move |page: &View| !page.filter().chosen(facet).is_empty())
                    .on("click", move |page: &mut View, cx| {
                        page.change(|filter| filter.clear(facet), cx)
                    }),
                }),
                find: Autocomplete::new(InState(Find(facet)), FacetChoices(facet))
                    .max_choices(MAX_FOUND)
                    .row(TrustedHtml::trust(SUGGESTION_ROW))
                    .configure(move |options| {
                        options.placeholder = Some(text(&format!("contacts-facet-{}-find", facet.key())));
                        options.min_length = Some(0);
                    })
                    .on_update("change", move |page: &mut View, cx| page.picked(facet, cx)),
                list: Scrollbar::new(Container::new(contact_facet::collapsible::List {
                    values: ListView::new(
                        move |page: &View| page.facet(facet).listed.iter().map(|value| value.id.clone()).collect(),
                        move |id: String| {
                            let counted = id.clone();
                            contact_facet::collapsible::list::Values {
                                chosen: CheckBox::new(InState(Chosen(facet, id.clone())))
                                    .on_update("change", move |page: &mut View, cx| page.ticked(facet, cx)),
                                label: Label::new(move |_: &View| facet.label(&id)),
                                count: Label::new(move |page: &View| {
                                    page.data().values[index(facet)]
                                        .iter()
                                        .find(|value| value.id == counted)
                                        .map_or(0, |value| value.count)
                                        .to_string()
                                }),
                            }
                        },
                    ),
                    more: Label::new(move |page: &View| {
                        text_with("contacts-facet-more", &Args::new().with("count", unlisted(facet, page)))
                    })
                    .visible_when(move |page: &View| unlisted(facet, page) > 0),
                }))
                .axis(ScrollbarAxis::Y),
            }),
    }
}

/// How many values of `facet` are not listed.
fn unlisted(facet: Facet, page: &View) -> usize {
    page.data().values[index(facet)]
        .len()
        .saturating_sub(page.facet(facet).listed.len())
}

/// Whether the category's panel is expanded.
struct Expanded(Facet);

impl Lens<AddressBook> for Expanded {
    type Target = bool;

    fn get<'s>(&self, book: &'s AddressBook) -> Option<&'s bool> {
        Some(&book.facet(self.0).expanded)
    }

    fn get_mut<'s>(&self, book: &'s mut AddressBook) -> Option<&'s mut bool> {
        Some(&mut book.facet_mut(self.0).expanded)
    }
}

/// What the category's find bar picked.
struct Find(Facet);

impl Lens<AddressBook> for Find {
    type Target = Option<FacetValue>;

    fn get<'s>(&self, book: &'s AddressBook) -> Option<&'s Option<FacetValue>> {
        Some(&book.facet(self.0).find)
    }

    fn get_mut<'s>(&self, book: &'s mut AddressBook) -> Option<&'s mut Option<FacetValue>> {
        Some(&mut book.facet_mut(self.0).find)
    }
}

/// Whether the value listed of the category is chosen.
struct Chosen(Facet, String);

impl Lens<AddressBook> for Chosen {
    type Target = bool;

    fn get<'s>(&self, book: &'s AddressBook) -> Option<&'s bool> {
        book.facet(self.0)
            .listed
            .iter()
            .find(|value| value.id == self.1)
            .map(|value| &value.chosen)
    }

    fn get_mut<'s>(&self, book: &'s mut AddressBook) -> Option<&'s mut bool> {
        book.facet_mut(self.0)
            .listed
            .iter_mut()
            .find(|value| value.id == self.1)
            .map(|value| &mut value.chosen)
    }
}

/// The values of a category not chosen yet whose names hold what was typed, those starting with it first, each with
/// how many contacts have it.
struct FacetChoices(Facet);

impl FacetChoices {
    fn found(&self, term: &str, page: &View, contacts: &ContactChanges) -> Vec<FacetValue> {
        let typed = names::fold(term);
        let filter = page.filter();
        let (mut starting, containing): (Vec<FacetValue>, Vec<FacetValue>) = self
            .0
            .values(filter, contacts)
            .into_iter()
            .filter(|value| !filter.is_chosen(self.0, &value.id) && names::fold(&value.label).contains(&typed))
            .partition(|value| names::fold(&value.label).starts_with(&typed));
        starting.extend(containing);
        starting
    }
}

impl ChoiceProvider<View> for FacetChoices {
    type Choice = FacetValue;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        page: &'a View,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<FacetValue>>> {
        Box::pin(async move {
            let mut found = self.found(term, page, &ContactChanges::of(cx.session()));
            found.truncate(max);
            Ok(found)
        })
    }

    fn key(&self, value: &FacetValue) -> String {
        value.id.clone()
    }

    fn label(&self, value: &FacetValue) -> String {
        value.label.clone()
    }

    fn choice<'a>(
        &'a self,
        key: &'a str,
        page: &'a View,
        cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Option<FacetValue>> {
        Box::pin(async move {
            self.found("", page, &ContactChanges::of(cx.session()))
                .into_iter()
                .find(|value| value.id == key)
        })
    }

    fn field(&self, value: &FacetValue, name: &str) -> Option<String> {
        (name == "count").then(|| value.count.to_string())
    }
}

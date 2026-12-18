//! The Address Book, `/address-book`: Advanced Widgets' 2,500 contacts searched by facets, each category of the filters
//! a collapsible panel, the contacts on the data table of templates.

use antilia_widgets::font_awesome::{ERASER, FILTER_CIRCLE_XMARK};
use antilia_widgets::table::{
    AntiliaTable, BodyHeight, Column, Export, Place, Reading, Selection, TableData, TableState,
};
use antilia_widgets::{
    Autocomplete, Button, ButtonOptions, ButtonSize, ButtonVariant, ChoiceProvider, CollapsibleActions,
    CollapsiblePanel, Dialog, DialogSize, DialogState, fields,
};
use bails::{
    Answer, Args, BoxFuture, CheckBox, Component, ComponentExt, Container, DataPage, Download, DownloadMode,
    EventContext, Form, InState, Label, Lens, Link, ListView, Loaded, PageContext, Result, TextField, lens, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::contacts::{self, ContactFilter, ContactRow, Contacts, Facet, FacetValue, MAX_SEARCH, SIZE, SORTABLE};
use crate::frame::{Frame, Framed, demo, text, text_with};
use crate::names;
use crate::users::exported_day;

#[template("address_book.html")]
struct AddressBookView;

#[template("contact_facet.html")]
struct ContactFacet;

/// The rows a page of the table shows.
const PER_PAGE: u64 = 25;

/// The choices of how many rows a page shows.
const ROWS_PER_PAGE: [u64; 3] = [25, 50, 100];

/// The height of the table's body.
const BODY_HEIGHT: BodyHeight = BodyHeight::Pixels(560);

/// How many values of a category are listed besides those chosen.
const LISTED: usize = 6;

/// The most values the find bar of a category offers.
const MAX_FOUND: usize = 10;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AddressBook {
    pub frame: Frame,
    pub contacts: TableState<ContactFilter>,
    pub search: String,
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
    pub find: Option<String>,
    /// Its values listed with a check box: those chosen, then the most common others.
    pub listed: Vec<Listed>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Listed {
    pub id: String,
    pub chosen: bool,
}

pub struct Shown {
    pub contacts: TableData<ContactRow>,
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
        self.contacts.filter()
    }

    /// Lists again the values of each category for the filter: those chosen, then the most common others.
    fn list(&mut self) {
        let filter = self.filter().clone();
        for facet in Facet::ALL {
            let values = facet.values(&filter);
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

    /// Shows the first page of the contacts the filter now keeps, and the filters again.
    fn filtered(&mut self, cx: &mut EventContext<'_>) {
        self.list();
        self.contacts.set_page(0);
        cx.add("filters");
        cx.add("summary");
        cx.add("table");
    }

    fn change(&mut self, change: impl FnOnce(&mut ContactFilter), cx: &mut EventContext<'_>) {
        let mut filter = self.filter().clone();
        change(&mut filter);
        self.contacts.set_filter(filter);
        self.filtered(cx);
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
            self.change(|filter| filter.choose(facet, &value, true), cx);
        }
    }

    fn searched(&mut self, cx: &mut EventContext<'_>) {
        let text: String = self.search.trim().chars().take(MAX_SEARCH).collect();
        self.change(|filter| filter.text = text, cx);
    }

    fn show_card(&mut self, contact: &ContactRow, cx: &mut EventContext<'_>) {
        self.card = Some(contact.id);
        self.card_dialog.open(cx, "card_dialog");
    }
}

/// The contact the card shows, if any.
fn carded(page: &View) -> Option<&'static contacts::Contact> {
    page.card.and_then(contacts::get)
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
        let mut contacts = TableState::new(ContactFilter::default());
        contacts.sort_by("name");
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
        book.list();
        Ok(book)
    }

    async fn load(book: &AddressBook, cx: &PageContext<'_>) -> Result<Shown> {
        let filter = book.filter();
        Ok(Shown {
            contacts: Reading::new()
                .per_page(PER_PAGE)
                .sortable(SORTABLE)
                .load(&Contacts, &book.contacts, cx)
                .await?,
            values: Facet::ALL.map(|facet| facet.values(filter)),
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(AddressBookView {
            layout: demo(page.frame.notifications, Demo::shown_by("address_book.rs")),
            filters: Container::new(address_book_view::Filters {
                clear_all: Button::new(|_: &View| {
                    ButtonOptions::new(text("contacts-clear-all"))
                        .icon(FILTER_CIRCLE_XMARK)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Small)
                })
                .visible_when(|page: &View| !page.filter().is_empty())
                .on("click", |page: &mut View, cx| page.change(ContactFilter::clear_all, cx)),
                facets: Form::new(address_book_view::filters::Facets {
                    country: facet(Facet::Country),
                    birth_year: facet(Facet::BirthYear),
                    profession: facet(Facet::Profession),
                }),
            })
            .with_markup_id(),
            summary: Container::new(address_book_view::Summary {
                count: Label::new(|page: &View| {
                    text_with(
                        "contacts-count",
                        &Args::new()
                            .with("count", page.data().contacts.count())
                            .with("total", SIZE),
                    )
                }),
                chips: ListView::new(chips, |key: String| {
                    let (facet, value) = chip(&key);
                    let label = facet.label(&value);
                    let shown = label.clone();
                    address_book_view::summary::Chips {
                        facet: Label::new(move |_: &View| text(&format!("contacts-facet-{}", facet.key()))),
                        value: Label::new(move |_: &View| shown.clone()),
                        remove: Link::new(move |page: &mut View, cx| {
                            page.change(|filter| filter.choose(facet, &value, false), cx);
                        })
                        .set_attribute("aria-label", move |_: &View| {
                            text_with("contacts-chip-remove", &Args::new().with("value", label.clone()))
                        }),
                    }
                }),
            })
            .with_markup_id(),
            search: Form::new(address_book_view::Search {
                text: TextField::new(InState(lens!(AddressBook => search)))
                    .max_length(MAX_SEARCH)
                    .on_change(|page: &mut View, cx| page.searched(cx)),
            }),
            table: AntiliaTable::new(InState(lens!(AddressBook => contacts)), |page: &View| {
                &page.data().contacts
            })
            .selection(Selection::Many)
            .selection_count()
            .navigation(Place::Top)
            .rows_per_page(ROWS_PER_PAGE)
            .body_height(Some(BODY_HEIGHT))
            .full_width(true)
            .movable_columns()
            .column_chooser()
            .columns(address_book_view::Table {
                number: Column::new(fields!(ContactRow: id))
                    .header("grid-number")
                    .fixed_width()
                    .not_exported()
                    .proportion(0.45)
                    .min_width(40),
                actions: Column::new(fields!(ContactRow: card, vcard))
                    .header("contacts-actions")
                    .fixed_width()
                    .not_exported()
                    .proportion(1.25)
                    .min_width(124),
                name: Column::new(fields!(ContactRow: initials, first_name, last_name))
                    .header("contacts-name")
                    .hideable()
                    .movable()
                    .proportion(1.7)
                    .min_width(130)
                    .sortable("name")
                    .export(|contact: &ContactRow| format!("{} {}", contact.first_name, contact.last_name)),
                email: Column::new(fields!(ContactRow: email))
                    .header("contacts-email")
                    .hideable()
                    .movable()
                    .proportion(2.2)
                    .min_width(160)
                    .sortable("email"),
                phone: Column::new(fields!(ContactRow: phone, tel))
                    .header("contacts-phone")
                    .hideable()
                    .movable()
                    .proportion(1.3)
                    .min_width(110)
                    .export(|contact: &ContactRow| contact.phone.clone()),
                profession: Column::new(fields!(ContactRow: profession_name))
                    .header("contacts-profession")
                    .hideable()
                    .movable()
                    .proportion(1.3)
                    .min_width(100)
                    .sortable("profession"),
                country: Column::new(fields!(ContactRow: country_name, city))
                    .header("contacts-country")
                    .hideable()
                    .movable()
                    .proportion(1.5)
                    .min_width(110)
                    .sortable("country"),
                born: Column::new(fields!(ContactRow: born, age))
                    .header("contacts-born")
                    .hideable()
                    .movable()
                    .proportion(1.5)
                    .min_width(110)
                    .sortable("born")
                    .export(|contact: &ContactRow| exported_day(contact.born_on)),
                city: Column::new(fields!(ContactRow: city))
                    .header("contacts-city")
                    .hideable()
                    .hidden()
                    .movable()
                    .proportion(1.0)
                    .min_width(100),
            })
            .export(Export::csv(Contacts).file_name("contacts.csv"))
            .action("card", |page: &mut View, contact: &ContactRow, cx| {
                page.show_card(contact, cx)
            })
            .action("vcard", |_: &mut View, contact: &ContactRow, cx| {
                let download = Download::resource("table", "vcard")
                    .param("id", contact.id.to_string())
                    .mode(DownloadMode::SameWindow);
                if cx.download(download).is_err() {
                    cx.keep_page();
                }
            })
            .with_resource("vcard", |params, page: &mut View, _cx| {
                let contact = params
                    .get("id")
                    .and_then(|id| id.parse().ok())
                    .and_then(contacts::get)
                    .filter(|contact| page.filter().matches(contact, None))
                    .ok_or_else(|| bails::Error::new(bails::ErrorKind::NotFound, "no such contact"))?;
                Ok(Answer::bytes("text/vcard", contact.vcard().into_bytes())
                    .download(&format!("contact-{}.vcf", contact.id)))
            }),
            card_dialog: Dialog::new(InState(lens!(AddressBook => card_dialog)))
                .size(DialogSize::Medium)
                .labelled_by("card-dialog-title")
                .with_children(address_book_view::CardDialog {
                    card_title: Label::new(|page: &View| carded(page).map(contacts::Contact::name).unwrap_or_default()),
                    initials: Label::new(|page: &View| {
                        carded(page).map(contacts::Contact::initials).unwrap_or_default()
                    }),
                    name: Label::new(|page: &View| carded(page).map(contacts::Contact::name).unwrap_or_default()),
                    profession: Label::new(|page: &View| {
                        carded(page).map(contacts::Contact::profession_name).unwrap_or_default()
                    }),
                    email: Label::new(|page: &View| {
                        carded(page).map(|contact| contact.email.clone()).unwrap_or_default()
                    })
                    .set_attribute("href", |page: &View| {
                        carded(page).map(|contact| format!("mailto:{}", contact.email))
                    }),
                    phone: Label::new(|page: &View| {
                        carded(page).map(|contact| contact.phone.clone()).unwrap_or_default()
                    })
                    .set_attribute("href", |page: &View| {
                        carded(page).map(|contact| format!("tel:{}", contact.tel()))
                    }),
                    lives: Label::new(|page: &View| {
                        carded(page)
                            .map(|contact| format!("{}, {}", contact.city, names::country(contact.country)))
                            .unwrap_or_default()
                    }),
                    born: Label::new(|page: &View| {
                        carded(page)
                            .map(|contact| contacts::born(contact.born))
                            .unwrap_or_default()
                    }),
                    age: Label::new(|page: &View| {
                        carded(page)
                            .map(|contact| contact.age().to_string())
                            .unwrap_or_default()
                    }),
                }),
        })
    }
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
                    .configure(move |options| {
                        options.placeholder = Some(text(&format!("contacts-facet-{}-find", facet.key())));
                        options.min_length = Some(0);
                    })
                    .on_update("change", move |page: &mut View, cx| page.picked(facet, cx)),
                values: ListView::new(
                    move |page: &View| page.facet(facet).listed.iter().map(|value| value.id.clone()).collect(),
                    move |id: String| {
                        let counted = id.clone();
                        contact_facet::collapsible::Values {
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
    type Target = Option<String>;

    fn get<'s>(&self, book: &'s AddressBook) -> Option<&'s Option<String>> {
        Some(&book.facet(self.0).find)
    }

    fn get_mut<'s>(&self, book: &'s mut AddressBook) -> Option<&'s mut Option<String>> {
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
    fn found(&self, term: &str, page: &View) -> Vec<FacetValue> {
        let typed = names::fold(term);
        let filter = page.filter();
        let (mut starting, containing): (Vec<FacetValue>, Vec<FacetValue>) = self
            .0
            .values(filter)
            .into_iter()
            .filter(|value| !filter.is_chosen(self.0, &value.id) && names::fold(&value.label).contains(&typed))
            .partition(|value| names::fold(&value.label).starts_with(&typed));
        starting.extend(containing);
        starting
    }
}

impl ChoiceProvider<View> for FacetChoices {
    type Choice = String;

    fn search<'a>(
        &'a self,
        term: &'a str,
        max: usize,
        page: &'a View,
        _cx: &'a PageContext<'_>,
    ) -> BoxFuture<'a, Result<Vec<String>>> {
        Box::pin(async move {
            Ok(self
                .found(term, page)
                .into_iter()
                .take(max)
                .map(|value| value.id)
                .collect())
        })
    }

    fn key(&self, value: &String) -> String {
        value.clone()
    }

    fn label(&self, value: &String) -> String {
        self.0.label(value)
    }

    fn choice<'a>(&'a self, key: &'a str, page: &'a View, _cx: &'a PageContext<'_>) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move { (self.0.holds(key) && !page.filter().is_chosen(self.0, key)).then(|| key.to_owned()) })
    }
}

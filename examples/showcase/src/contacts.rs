//! The contacts of the address book: the same 2,500 as Advanced Widgets' demo, drawn from the same seed;
//! a session keeps what its user changed of them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use bails::data::{
    CrudProvider, DataProvider, Identifiable, Query, Saved, Searched, Sort, SortOrder, Versioned, Written,
};
use bails::form::ValidationError;
use bails::session::SessionGuard;
use bails::{Args, Error, ErrorKind, PageContext, Result};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::Kept;
use crate::frame::{text, text_with, today};
use crate::names::{self, COUNTRIES};

/// How many contacts there are.
pub const SIZE: usize = 2500;

/// The most contacts a session holds.
pub const MOST: usize = 3000;

/// The longest name or city, e-mail address and phone number.
pub const MAX_NAME: usize = 60;
pub const MAX_EMAIL: usize = 100;
pub const MAX_PHONE: usize = 25;

/// The most values of a category the filter keeps, and the longest search.
pub const MOST_CHOSEN: usize = 60;
pub const MAX_SEARCH: usize = 60;

/// The keys the table sorts by.
pub const SORTABLE: [&str; 5] = ["name", "email", "profession", "country", "born"];

const FIRST_NAMES: [&str; 40] = [
    "Alba",
    "Ana",
    "Bruno",
    "Carla",
    "Chloé",
    "Dario",
    "Elena",
    "Emma",
    "Felix",
    "Greta",
    "Hannah",
    "Hugo",
    "Ines",
    "Javier",
    "Jonas",
    "Karin",
    "Kenji",
    "Laura",
    "Lucas",
    "Lucía",
    "Marta",
    "Mateo",
    "Mia",
    "Nils",
    "Noah",
    "Olga",
    "Oliver",
    "Pablo",
    "Paula",
    "Rosa",
    "Sara",
    "Sofía",
    "Sven",
    "Tania",
    "Thomas",
    "Valentina",
    "Vera",
    "Walter",
    "Yuki",
    "Zoe",
];

const LAST_NAMES: [&str; 39] = [
    "Alvarez",
    "Becker",
    "Bianchi",
    "Costa",
    "Dubois",
    "Dumont",
    "Eriksen",
    "Fernández",
    "Fontana",
    "García",
    "Hansen",
    "Hoffmann",
    "Ivanova",
    "Jansen",
    "Kowalski",
    "Lindqvist",
    "López",
    "Martin",
    "Moreau",
    "Müller",
    "Novak",
    "Okafor",
    "Pereira",
    "Petrov",
    "Quintero",
    "Ricci",
    "Rossi",
    "Sánchez",
    "Schmidt",
    "Silva",
    "Smith",
    "Suzuki",
    "Tanaka",
    "Taylor",
    "Vargas",
    "Weber",
    "Wilson",
    "Yilmaz",
    "Zimmermann",
];

/// The countries, the first with more people, each with its cities.
const CITIES: [(&str, &[&str]); 18] = [
    ("US", &["Austin", "Boston", "Denver", "Seattle"]),
    ("DE", &["Berlin", "Hamburg", "Leipzig", "Munich"]),
    ("ES", &["Barcelona", "Bilbao", "Madrid", "Valencia"]),
    ("GB", &["Bristol", "Edinburgh", "London", "Manchester"]),
    ("FR", &["Lyon", "Nantes", "Paris", "Toulouse"]),
    ("IT", &["Bologna", "Milan", "Rome", "Turin"]),
    ("BR", &["Curitiba", "Recife", "São Paulo"]),
    ("AR", &["Buenos Aires", "Córdoba", "Rosario"]),
    ("CA", &["Halifax", "Montreal", "Toronto"]),
    ("JP", &["Osaka", "Sendai", "Tokyo"]),
    ("NL", &["Amsterdam", "Rotterdam", "Utrecht"]),
    ("MX", &["Guadalajara", "Mexico City", "Monterrey"]),
    ("PT", &["Lisbon", "Porto"]),
    ("SE", &["Gothenburg", "Stockholm"]),
    ("NO", &["Bergen", "Oslo"]),
    ("CH", &["Basel", "Geneva", "Zurich"]),
    ("AU", &["Melbourne", "Sydney"]),
    ("UY", &["Montevideo", "Salto"]),
];

const DOMAINS: [&str; 3] = ["example.com", "example.org", "example.net"];

/// The professions, by key: `profession-<key>` in the texts.
pub const PROFESSIONS: [&str; 18] = [
    "ACCOUNTANT",
    "ARCHITECT",
    "CHEF",
    "DESIGNER",
    "ELECTRICIAN",
    "ENGINEER",
    "JOURNALIST",
    "LAWYER",
    "MARKETING_SPECIALIST",
    "NURSE",
    "PHARMACIST",
    "PHOTOGRAPHER",
    "PHYSICIAN",
    "PILOT",
    "RESEARCHER",
    "SALES_MANAGER",
    "SOFTWARE_DEVELOPER",
    "TEACHER",
];

/// A contact, with what the table's templates write of it, which [`Contact::shown`] fills.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    /// 0 for one not saved yet.
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub city: String,
    pub country: String,
    pub born: Option<NaiveDate>,
    pub profession: String,
    #[serde(default)]
    pub initials: String,
    #[serde(default)]
    pub tel: String,
    #[serde(default)]
    pub country_name: String,
    #[serde(default)]
    pub profession_name: String,
    #[serde(default)]
    pub born_on: String,
    #[serde(default)]
    pub age: String,
}

impl Identifiable for Contact {
    type Id = u32;

    fn id(&self) -> Option<u32> {
        (self.id != 0).then_some(self.id)
    }
}

impl Contact {
    pub fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    /// The contact with what the templates write, in the page's language.
    pub fn shown(&self) -> Self {
        let first = |name: &str| name.chars().next().map(String::from).unwrap_or_default();
        Self {
            initials: first(&self.first_name) + &first(&self.last_name),
            tel: self.phone.replace(' ', "-"),
            country_name: names::country(&self.country),
            profession_name: profession(&self.profession),
            born_on: self.born.map(born).unwrap_or_default(),
            age: self
                .born
                .and_then(|born| today().years_since(born))
                .map(|age| age.to_string())
                .unwrap_or_default(),
            ..self.clone()
        }
    }

    /// The contact without what [`shown`](Self::shown) fills, as a session keeps it.
    fn kept(&self) -> Self {
        Self {
            id: self.id,
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            email: self.email.clone(),
            phone: self.phone.clone(),
            city: self.city.clone(),
            country: self.country.clone(),
            born: self.born,
            profession: self.profession.clone(),
            ..Self::default()
        }
    }

    /// Checks what the form's fields do not: the phone number, the day of birth and the codes.
    pub fn check(&self) -> std::result::Result<(), ValidationError> {
        let long = [
            ("first_name", &self.first_name, MAX_NAME),
            ("last_name", &self.last_name, MAX_NAME),
            ("city", &self.city, MAX_NAME),
            ("email", &self.email, MAX_EMAIL),
            ("phone", &self.phone, MAX_PHONE),
        ];
        if let Some((field, ..)) = long.iter().find(|(_, text, most)| text.chars().count() > *most) {
            return Err(ValidationError::new("grid-too-long").at(*field));
        }
        if !is_phone(&self.phone) {
            return Err(ValidationError::new("contacts-phone-wrong").at("phone"));
        }
        if !self
            .born
            .is_some_and(|born| born >= first_birth_date() && born <= today())
        {
            return Err(ValidationError::new("contacts-born-wrong").at("born"));
        }
        if !PROFESSIONS.contains(&self.profession.as_str()) {
            return Err(ValidationError::new("contacts-choice-wrong").at("profession"));
        }
        if !COUNTRIES.contains(&self.country.as_str()) {
            return Err(ValidationError::new("contacts-choice-wrong").at("country"));
        }
        Ok(())
    }

    /// The contact as a vCard 4.0, the file address books import.
    pub fn vcard(&self) -> String {
        [
            "BEGIN:VCARD".to_owned(),
            "VERSION:4.0".to_owned(),
            format!("FN:{}", vcard_text(&self.name())),
            format!("N:{};{};;;", vcard_text(&self.last_name), vcard_text(&self.first_name)),
            format!("EMAIL:{}", vcard_text(&self.email)),
            format!("TEL;VALUE=uri:tel:{}", self.phone.replace(' ', "-")),
            format!(
                "ADR:;;;{};;;{}",
                vcard_text(&self.city),
                vcard_text(&names::country(&self.country))
            ),
            format!(
                "BDAY:{}",
                self.born
                    .map(|born| born.format("%Y%m%d").to_string())
                    .unwrap_or_default()
            ),
            format!("TITLE:{}", vcard_text(&profession(&self.profession))),
            "END:VCARD".to_owned(),
            String::new(),
        ]
        .join("\r\n")
    }
}

fn vcard_text(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(',', "\\,")
        .replace(';', "\\;")
        .replace('\n', "\\n")
}

/// The first day of birth taken.
pub fn first_birth_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(1900, 1, 1).unwrap_or_default()
}

/// Whether `phone` is a number a `tel:` link calls: a leading plus, a digit, then 2 to 24 digits, spaces, dashes and
/// brackets.
fn is_phone(phone: &str) -> bool {
    let number = phone.strip_prefix('+').unwrap_or(phone);
    (3..=25).contains(&number.len())
        && number.starts_with(|first: char| first.is_ascii_digit())
        && number
            .chars()
            .all(|other| other.is_ascii_digit() || " ()-".contains(other))
}

/// `day` as the page's language writes a date of medium length.
pub fn born(day: NaiveDate) -> String {
    text_with("date-medium", &Args::new().with("value", day))
}

/// The name of the profession `key` in the page's language.
pub fn profession(key: &str) -> String {
    text(&format!("profession-{key}"))
}

/// Java's `java.util.Random`, so that the contacts are those of Advanced Widgets' demo.
struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;

    fn new(seed: u64) -> Self {
        Self((seed ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB) & Self::MASK;
        i32::try_from(self.0 >> (48 - bits)).unwrap_or_default()
    }

    /// A number from 0 to `bound`, not included.
    fn below(&mut self, bound: usize) -> usize {
        let bound = i32::try_from(bound).unwrap_or(i32::MAX);
        let drawn = if bound & -bound == bound {
            i32::try_from((i64::from(bound) * i64::from(self.next(31))) >> 31).unwrap_or_default()
        } else {
            loop {
                let bits = self.next(31);
                let value = bits % bound;
                if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                    break value;
                }
            }
        };
        usize::try_from(drawn).unwrap_or_default()
    }
}

static CONTACTS: LazyLock<Vec<Contact>> = LazyLock::new(generate);

fn generate() -> Vec<Contact> {
    let mut random = JavaRandom::new(27);
    let first_day = NaiveDate::from_ymd_opt(1955, 1, 1).unwrap_or_default();
    (1..=SIZE)
        .map(|id| {
            let first_name = FIRST_NAMES[random.below(FIRST_NAMES.len())];
            let last_name = LAST_NAMES[random.below(LAST_NAMES.len())];
            let one = random.below(CITIES.len());
            let other = random.below(CITIES.len());
            let (country, cities) = CITIES[one.min(other)];
            let city = cities[random.below(cities.len())];
            let days = random.below(365 * 50);
            let born = first_day + chrono::Days::new(u64::try_from(days).unwrap_or_default());
            let profession = PROFESSIONS[random.below(PROFESSIONS.len())];
            let domain = DOMAINS[random.below(DOMAINS.len())];
            let email = format!("{}.{}{id}@{domain}", names::fold(first_name), names::fold(last_name));
            let code = 1 + random.below(98);
            let area = random.below(1000);
            let line = random.below(10000);
            Contact {
                id: u32::try_from(id).unwrap_or_default(),
                first_name: first_name.to_owned(),
                last_name: last_name.to_owned(),
                email,
                phone: format!("+{code} {area:03} {line:04}"),
                city: city.to_owned(),
                country: country.to_owned(),
                born: Some(born),
                profession: profession.to_owned(),
                ..Contact::default()
            }
        })
        .collect()
}

/// What a session's user changed of the contacts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactChanges {
    /// The contacts added or saved, with their versions.
    saved: BTreeMap<u32, (u64, Contact)>,
    /// The contacts deleted of those every session starts with.
    deleted: BTreeSet<u32>,
    /// How many contacts were ever added, so that no id is given twice.
    added: u32,
}

impl ContactChanges {
    /// The changes the session `kept` holds.
    pub fn of(kept: Result<SessionGuard<'_, Kept>>) -> Self {
        kept.map(|kept| kept.contacts.clone()).unwrap_or_default()
    }

    /// The contacts, in the order they were added.
    pub fn all(&self) -> impl Iterator<Item = &Contact> {
        CONTACTS
            .iter()
            .filter(|contact| !self.deleted.contains(&contact.id))
            .map(|contact| self.saved.get(&contact.id).map_or(contact, |(_, saved)| saved))
            .chain(self.saved.range(first_added()..).map(|(_, (_, added))| added))
    }

    /// How many contacts there are.
    pub fn count(&self) -> usize {
        SIZE - self.deleted.len() + self.saved.range(first_added()..).count()
    }

    /// The contact `id` and its version.
    pub fn get(&self, id: u32) -> Option<(u64, &Contact)> {
        if let Some((version, contact)) = self.saved.get(&id) {
            return Some((*version, contact));
        }
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        CONTACTS
            .get(index)
            .filter(|contact| !self.deleted.contains(&contact.id))
            .map(|contact| (0, contact))
    }

    /// Adds `contact` with an id of its own; `None` when the session holds as many as it may.
    fn add(&mut self, contact: &Contact) -> Option<u32> {
        if self.count() >= MOST {
            return None;
        }
        let id = first_added().checked_add(self.added)?;
        self.added += 1;
        self.saved.insert(id, (0, Contact { id, ..contact.kept() }));
        Some(id)
    }

    /// Writes `contact` over the one of its id, when that is still at `version`.
    fn update(&mut self, contact: &Contact, version: u64) -> bool {
        if self.get(contact.id).is_none_or(|(held, _)| held != version) {
            return false;
        }
        self.saved.insert(contact.id, (version + 1, contact.kept()));
        true
    }

    fn delete(&mut self, id: u32, version: u64) -> Written {
        match self.get(id) {
            None => Written::Gone,
            Some((held, _)) if held != version => Written::Changed,
            Some(_) => {
                self.saved.remove(&id);
                if id < first_added() {
                    self.deleted.insert(id);
                }
                Written::Done
            }
        }
    }
}

/// The id of the first contact a session adds.
fn first_added() -> u32 {
    u32::try_from(SIZE).unwrap_or(u32::MAX).saturating_add(1)
}

/// A category of the filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facet {
    Country,
    BirthYear,
    Profession,
}

impl Facet {
    pub const ALL: [Facet; 3] = [Facet::Country, Facet::BirthYear, Facet::Profession];

    /// The key: `contacts-facet-<key>` in the texts.
    pub fn key(self) -> &'static str {
        match self {
            Facet::Country => "country",
            Facet::BirthYear => "birth-year",
            Facet::Profession => "profession",
        }
    }

    pub fn value_of(self, contact: &Contact) -> String {
        match self {
            Facet::Country => contact.country.clone(),
            Facet::BirthYear => contact.born.map(|born| born.year().to_string()).unwrap_or_default(),
            Facet::Profession => contact.profession.clone(),
        }
    }

    /// The name of `value` in the page's language.
    pub fn label(self, value: &str) -> String {
        match self {
            Facet::Country => names::country(value),
            Facet::BirthYear => value.to_owned(),
            Facet::Profession => profession(value),
        }
    }

    /// Whether `value` is one of the category's.
    pub fn holds(self, value: &str) -> bool {
        match self {
            Facet::Country => COUNTRIES.contains(&value),
            Facet::BirthYear => value
                .parse::<i32>()
                .is_ok_and(|year| (1900..=today().year()).contains(&year)),
            Facet::Profession => PROFESSIONS.contains(&value),
        }
    }

    /// The category's values the other categories leave, with how many contacts have each, the most common first,
    /// those chosen with none among them.
    pub fn values(self, filter: &ContactFilter, contacts: &ContactChanges) -> Vec<FacetValue> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for contact in contacts.all().filter(|contact| filter.matches(contact, Some(self))) {
            let value = self.value_of(contact);
            match counts.iter_mut().find(|(other, _)| *other == value) {
                Some((_, count)) => *count += 1,
                None => counts.push((value, 1)),
            }
        }
        for chosen in filter.chosen(self) {
            if !counts.iter().any(|(value, _)| value == chosen) {
                counts.push((chosen.clone(), 0));
            }
        }
        let mut values: Vec<FacetValue> = counts
            .into_iter()
            .map(|(id, count)| FacetValue {
                label: self.label(&id),
                id,
                count,
            })
            .collect();
        values.sort_by_cached_key(|value| (std::cmp::Reverse(value.count), names::fold(&value.label)));
        values
    }
}

/// A value of a category, with how many contacts have it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetValue {
    pub id: String,
    pub label: String,
    pub count: usize,
}

/// What the address book keeps: the contacts whose name or email holds the search, and whose value of each category
/// is one of those chosen, if any is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactFilter {
    pub text: String,
    pub countries: Vec<String>,
    pub birth_years: Vec<String>,
    pub professions: Vec<String>,
}

impl ContactFilter {
    pub fn chosen(&self, facet: Facet) -> &Vec<String> {
        match facet {
            Facet::Country => &self.countries,
            Facet::BirthYear => &self.birth_years,
            Facet::Profession => &self.professions,
        }
    }

    fn chosen_mut(&mut self, facet: Facet) -> &mut Vec<String> {
        match facet {
            Facet::Country => &mut self.countries,
            Facet::BirthYear => &mut self.birth_years,
            Facet::Profession => &mut self.professions,
        }
    }

    pub fn is_chosen(&self, facet: Facet, value: &str) -> bool {
        self.chosen(facet).iter().any(|chosen| chosen == value)
    }

    /// Chooses `value` of `facet`, or leaves it, when it is one of the category's and the category has room.
    pub fn choose(&mut self, facet: Facet, value: &str, choose: bool) {
        let chosen = self.chosen_mut(facet);
        chosen.retain(|other| other != value);
        if choose && facet.holds(value) && chosen.len() < MOST_CHOSEN {
            chosen.push(value.to_owned());
        }
    }

    pub fn clear(&mut self, facet: Facet) {
        self.chosen_mut(facet).clear();
    }

    pub fn clear_all(&mut self) {
        for facet in Facet::ALL {
            self.clear(facet);
        }
    }

    /// Whether no category has a value chosen.
    pub fn is_empty(&self) -> bool {
        Facet::ALL.into_iter().all(|facet| self.chosen(facet).is_empty())
    }

    /// Whether the filter keeps `contact`, the category `ignored` left out.
    pub fn matches(&self, contact: &Contact, ignored: Option<Facet>) -> bool {
        let typed = names::fold(self.text.trim());
        if !typed.is_empty() && !names::fold(&contact.name()).contains(&typed) && !contact.email.contains(&typed) {
            return false;
        }
        Facet::ALL
            .into_iter()
            .filter(|facet| Some(*facet) != ignored)
            .all(|facet| {
                let chosen = self.chosen(facet);
                chosen.is_empty() || chosen.contains(&facet.value_of(contact))
            })
    }
}

impl Searched for ContactFilter {
    fn search(&mut self, text: &str) {
        self.text = text.trim().chars().take(MAX_SEARCH).collect();
    }
}

/// The contacts of the request's session the filter keeps, in the sort's order, by last and first name else.
#[derive(Clone, Copy, Debug)]
pub struct Contacts;

impl Contacts {
    fn found<'c>(contacts: &'c ContactChanges, filter: &ContactFilter, sort: Option<&Sort>) -> Vec<&'c Contact> {
        let mut found: Vec<&Contact> = contacts.all().filter(|contact| filter.matches(contact, None)).collect();
        let key = sort.map_or("name", |sort| sort.key.as_str());
        found.sort_by_cached_key(|contact| {
            let first = match key {
                "email" => contact.email.clone(),
                "profession" => names::fold(&profession(&contact.profession)),
                "country" => names::fold(&names::country(&contact.country)),
                "born" => contact.born.map(|born| born.to_string()).unwrap_or_default(),
                _ => String::new(),
            };
            (
                first,
                names::fold(&contact.last_name),
                names::fold(&contact.first_name),
                contact.id,
            )
        });
        if sort.is_some_and(|sort| sort.order == SortOrder::Descending) {
            found.reverse();
        }
        found
    }
}

impl DataProvider for Contacts {
    type Row = Contact;
    type Filter = ContactFilter;

    async fn count(&self, filter: &ContactFilter, cx: &PageContext<'_>) -> Result<u64> {
        let contacts = ContactChanges::of(cx.session());
        Ok(contacts.all().filter(|contact| filter.matches(contact, None)).count() as u64)
    }

    async fn rows(&self, query: &Query<'_, ContactFilter>, cx: &PageContext<'_>) -> Result<Vec<Contact>> {
        let contacts = ContactChanges::of(cx.session());
        let found = Self::found(&contacts, query.filter, query.sort);
        Ok(query.slice(&found).iter().map(|contact| contact.shown()).collect())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Contact>> {
        Ok(ContactChanges::of(cx.session())
            .get(*id)
            .map(|(_, contact)| contact.shown()))
    }
}

impl CrudProvider for Contacts {
    async fn find(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Versioned<Contact>>> {
        Ok(ContactChanges::of(cx.session())
            .get(*id)
            .map(|(version, contact)| Versioned {
                record: contact.shown(),
                version,
            }))
    }

    async fn save(&self, contact: &Contact, version: Option<u64>, cx: &PageContext<'_>) -> Result<Saved<u32>> {
        if contact.check().is_err() {
            return Err(Error::new(ErrorKind::BadRequest, "not a contact"));
        }
        let mut kept = cx.session::<Kept>()?;
        match (contact.id(), version) {
            (None, _) => kept
                .contacts
                .add(contact)
                .map(Saved::Inserted)
                .ok_or_else(|| Error::new(ErrorKind::TooLarge, "the session holds no more contacts")),
            (Some(_), Some(version)) if kept.contacts.update(contact, version) => Ok(Saved::Updated),
            _ => Ok(Saved::Stale),
        }
    }

    async fn delete(&self, id: &u32, version: u64, cx: &PageContext<'_>) -> Result<Written> {
        Ok(cx.session::<Kept>()?.contacts.delete(*id, version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contacts_are_those_of_advanced_widgets_demo() {
        let contacts = ContactChanges::default();
        assert_eq!(contacts.all().count(), SIZE);
        assert_eq!(contacts.count(), SIZE);
        assert_eq!(contacts.get(0), None);
        assert_eq!(
            contacts.get(1).map(|(version, contact)| (version, contact.id)),
            Some((0, 1))
        );
        assert_eq!(contacts.get(2501), None);
        assert!(contacts.all().all(|contact| contact.email.is_ascii()));
    }

    #[test]
    fn a_category_counts_the_contacts_the_others_leave() {
        let contacts = ContactChanges::default();
        let mut filter = ContactFilter::default();
        let countries = Facet::Country.values(&filter, &contacts);
        filter.choose(Facet::Country, "ES", true);
        assert_eq!(Facet::Country.values(&filter, &contacts), countries);
        let spaniards = countries.iter().find(|value| value.id == "ES").map(|value| value.count);
        let years: usize = Facet::BirthYear
            .values(&filter, &contacts)
            .iter()
            .map(|value| value.count)
            .sum();
        assert_eq!(Some(years), spaniards);
        filter.choose(Facet::Country, "XX", true);
        assert_eq!(filter.countries, ["ES"]);
    }

    #[test]
    fn a_session_adds_saves_and_deletes_contacts_of_its_own() {
        let mut contacts = ContactChanges::default();
        let (_, first) = contacts.get(1).expect("the first contact");
        let mut first = first.clone();
        first.city = "Utrecht".to_owned();
        assert!(contacts.update(&first, 0));
        assert!(!contacts.update(&first, 0), "saved since");
        assert_eq!(
            contacts
                .get(1)
                .map(|(version, contact)| (version, contact.city.as_str())),
            Some((1, "Utrecht"))
        );

        assert_eq!(contacts.add(&first), Some(2501));
        assert_eq!(contacts.count(), SIZE + 1);
        assert_eq!(contacts.delete(2501, 0), Written::Done);
        assert_eq!(contacts.add(&first), Some(2502), "no id is given twice");

        assert_eq!(contacts.delete(1, 0), Written::Changed);
        assert_eq!(contacts.delete(1, 1), Written::Done);
        assert_eq!(contacts.delete(1, 1), Written::Gone);
        assert_eq!(contacts.count(), SIZE);
        assert_eq!(contacts.all().count(), SIZE);
        assert_eq!(ContactChanges::default().count(), SIZE, "another session's");
    }

    #[test]
    fn a_session_holds_no_more_contacts_than_it_may() {
        let mut contacts = ContactChanges::default();
        let first = contacts.get(1).expect("the first contact").1.clone();
        for _ in SIZE..MOST {
            assert!(contacts.add(&first).is_some());
        }
        assert_eq!(contacts.add(&first), None);
    }

    #[test]
    fn a_phone_number_is_what_a_link_calls() {
        for phone in ["+89 525 5681", "555", "1 (20) 30-40"] {
            assert!(is_phone(phone), "{phone}");
        }
        for phone in ["", "12", "++12 34", "call me", "+1234567890123456789012345678"] {
            assert!(!is_phone(phone), "{phone}");
        }
    }
}

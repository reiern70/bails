//! The contacts of the address book: the same 2,500 as Advanced Widgets' demo, drawn from the same seed, read only.

use std::sync::LazyLock;

use bails::Keyed;
use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::{Args, PageContext, Result};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::frame::{text, text_with};
use crate::names;

/// How many contacts there are.
pub const SIZE: usize = 2500;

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

/// A contact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub id: u32,
    pub first_name: &'static str,
    pub last_name: &'static str,
    pub email: String,
    pub phone: String,
    pub city: &'static str,
    pub country: &'static str,
    pub born: NaiveDate,
    pub profession: &'static str,
}

impl Contact {
    pub fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    pub fn initials(&self) -> String {
        self.first_name
            .chars()
            .take(1)
            .chain(self.last_name.chars().take(1))
            .collect()
    }

    /// The number a `tel:` link calls.
    pub fn tel(&self) -> String {
        self.phone.replace(' ', "-")
    }

    pub fn profession_name(&self) -> String {
        profession(self.profession)
    }

    pub fn age(&self) -> u32 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        DateTime::from_timestamp(i64::try_from(now).unwrap_or_default(), 0)
            .unwrap_or_default()
            .date_naive()
            .years_since(self.born)
            .unwrap_or_default()
    }

    /// The contact as a vCard 4.0, the file address books import.
    pub fn vcard(&self) -> String {
        [
            "BEGIN:VCARD".to_owned(),
            "VERSION:4.0".to_owned(),
            format!("FN:{}", vcard_text(&self.name())),
            format!("N:{};{};;;", vcard_text(self.last_name), vcard_text(self.first_name)),
            format!("EMAIL:{}", vcard_text(&self.email)),
            format!("TEL;VALUE=uri:tel:{}", self.tel()),
            format!(
                "ADR:;;;{};;;{}",
                vcard_text(self.city),
                vcard_text(&names::country(self.country))
            ),
            format!("BDAY:{}", self.born.format("%Y%m%d")),
            format!("TITLE:{}", vcard_text(&self.profession_name())),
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
                first_name,
                last_name,
                email,
                phone: format!("+{code} {area:03} {line:04}"),
                city,
                country,
                born,
                profession,
            }
        })
        .collect()
}

/// Every contact.
pub fn all() -> &'static [Contact] {
    &CONTACTS
}

/// The contact `id`.
pub fn get(id: u32) -> Option<&'static Contact> {
    usize::try_from(id)
        .ok()
        .and_then(|id| id.checked_sub(1))
        .and_then(|index| CONTACTS.get(index))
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
            Facet::Country => contact.country.to_owned(),
            Facet::BirthYear => contact.born.year().to_string(),
            Facet::Profession => contact.profession.to_owned(),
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
            Facet::Country => CITIES.iter().any(|(code, _)| *code == value),
            Facet::BirthYear => value.parse::<i32>().is_ok_and(|year| (1955..2005).contains(&year)),
            Facet::Profession => PROFESSIONS.contains(&value),
        }
    }

    /// The category's values the other categories leave, with how many contacts have each, the most common first,
    /// those chosen with none among them.
    pub fn values(self, filter: &ContactFilter) -> Vec<FacetValue> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for contact in all().iter().filter(|contact| filter.matches(contact, Some(self))) {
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
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// A contact as a row of the table shows it, with what its templates write.
#[derive(Clone, Debug, Serialize)]
pub struct ContactRow {
    pub id: u32,
    pub initials: String,
    pub first_name: &'static str,
    pub last_name: &'static str,
    pub email: String,
    pub phone: String,
    pub tel: String,
    pub profession_name: String,
    pub country_name: String,
    pub city: &'static str,
    pub born: String,
    #[serde(skip)]
    pub born_on: NaiveDate,
    pub age: u32,
    /// What its actions say to those who hear them.
    pub card: String,
    pub vcard: String,
}

impl ContactRow {
    fn of(contact: &Contact) -> Self {
        Self {
            id: contact.id,
            initials: contact.initials(),
            first_name: contact.first_name,
            last_name: contact.last_name,
            email: contact.email.clone(),
            phone: contact.phone.clone(),
            tel: contact.tel(),
            profession_name: contact.profession_name(),
            country_name: names::country(contact.country),
            city: contact.city,
            born: born(contact.born),
            born_on: contact.born,
            age: contact.age(),
            card: text("contacts-card"),
            vcard: text("contacts-vcard"),
        }
    }
}

impl Keyed for ContactRow {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The contacts the filter keeps, in the sort's order, by last and first name else.
pub struct Contacts;

impl Contacts {
    pub fn found(filter: &ContactFilter, sort: Option<&Sort>) -> Vec<&'static Contact> {
        let mut found: Vec<&Contact> = all().iter().filter(|contact| filter.matches(contact, None)).collect();
        let key = sort.map_or("name", |sort| sort.key.as_str());
        let by_name = |contact: &Contact| (names::fold(contact.last_name), names::fold(contact.first_name));
        found.sort_by_cached_key(|contact| {
            let first = match key {
                "email" => contact.email.clone(),
                "profession" => names::fold(&contact.profession_name()),
                "country" => names::fold(&names::country(contact.country)),
                "born" => contact.born.to_string(),
                _ => String::new(),
            };
            (first, by_name(contact), contact.id)
        });
        if sort.is_some_and(|sort| sort.order == SortOrder::Descending) {
            found.reverse();
        }
        found
    }
}

impl DataProvider for Contacts {
    type Row = ContactRow;
    type Filter = ContactFilter;

    async fn count(&self, filter: &ContactFilter, _cx: &PageContext<'_>) -> Result<u64> {
        Ok(all().iter().filter(|contact| filter.matches(contact, None)).count() as u64)
    }

    async fn rows(&self, query: &Query<'_, ContactFilter>, _cx: &PageContext<'_>) -> Result<Vec<ContactRow>> {
        let found = Self::found(query.filter, query.sort);
        Ok(query
            .slice(&found)
            .iter()
            .map(|contact| ContactRow::of(contact))
            .collect())
    }

    async fn row(&self, id: &u32, _cx: &PageContext<'_>) -> Result<Option<ContactRow>> {
        Ok(get(*id).map(ContactRow::of))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contacts_are_those_of_advanced_widgets_demo() {
        assert_eq!(all().len(), SIZE);
        assert_eq!(get(0), None);
        assert_eq!(get(1).map(|contact| contact.id), Some(1));
        assert_eq!(get(2501), None);
        assert!(all().iter().all(|contact| contact.email.is_ascii()));
    }

    #[test]
    fn a_category_counts_the_contacts_the_others_leave() {
        let mut filter = ContactFilter::default();
        let countries = Facet::Country.values(&filter);
        filter.choose(Facet::Country, "ES", true);
        assert_eq!(Facet::Country.values(&filter), countries);
        let spaniards = countries.iter().find(|value| value.id == "ES").map(|value| value.count);
        let years: usize = Facet::BirthYear.values(&filter).iter().map(|value| value.count).sum();
        assert_eq!(Some(years), spaniards);
        filter.choose(Facet::Country, "XX", true);
        assert_eq!(filter.countries, ["ES"]);
    }
}

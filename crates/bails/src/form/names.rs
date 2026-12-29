//! Choices of countries and of languages by their names (#1847): [`CountryNames`] and [`LanguageNames`].

use super::{ChoiceKey, ChoiceRenderer};
use crate::format::names;
use crate::{Language, RenderContext};

/// The countries and territories of ISO 3166-1, by their codes.
const COUNTRIES: &str = "\
    AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ \
    CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO \
    FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE \
    JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO \
    MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW \
    PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM \
    TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";

/// The languages of ISO 639-1, by their codes.
const LANGUAGES: &str = "\
    aa ab ae af ak am an ar as av ay az ba be bg bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en \
    eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik io is it iu ja \
    jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my na nb \
    nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq \
    sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

/// Shows each choice, the ISO 3166-1 code of a country or territory, `ES`, with its name in the language of the
/// component, «Spain» or «España», which ICU4X has for each (#1847); an application writes no text for them. The value of
/// an option is the code. A code with no name shows as it is, and the empty choice with no label.
///
/// ```
/// use bails::form::CountryNames;
/// use bails::{DropDownChoice, Language, lens};
///
/// struct Address {
///     country: String,
/// }
///
/// let country = DropDownChoice::new(lens!(Address => country), |_: &Address| CountryNames.values())
///     .renderer(CountryNames)
///     .sorted_by_label();
/// # fn of<C: bails::Component<Address>>(_: C) {}
/// # of(country);
///
/// let spanish = Language::parse("es").unwrap();
/// assert_eq!(CountryNames.name("DE", &spanish).as_deref(), Some("Alemania"));
/// ```
///
/// It needs the feature `formats`, on by default.
#[derive(Clone, Copy, Debug, Default)]
pub struct CountryNames;

impl CountryNames {
    /// The codes of all the countries and territories of ISO 3166-1, 249, in the order of the codes.
    pub fn values(&self) -> Vec<String> {
        COUNTRIES.split(' ').map(str::to_owned).collect()
    }

    /// The name of the country of code `code` in `language`; `None` for a code with no name.
    pub fn name(&self, code: &str, language: &Language) -> Option<String> {
        names::country(code, language)
    }
}

/// Shows each choice, the tag of a language, `es` or `pt-BR`, with its name in the language of the component,
/// «Spanish» or «español», as [`CountryNames`] does countries (#1847).
///
/// ```
/// use bails::form::LanguageNames;
/// use bails::{DropDownChoice, Language, lens};
///
/// struct Account {
///     language: String,
/// }
///
/// // Those the application is written in; `LanguageNames.values()` gives all of ISO 639-1.
/// let language = DropDownChoice::new(lens!(Account => language), |_: &Account| {
///     vec!["en".to_owned(), "es".to_owned()]
/// })
/// .renderer(LanguageNames);
/// # fn of<C: bails::Component<Account>>(_: C) {}
/// # of(language);
///
/// // Each language in itself, as a menu of languages shows them.
/// let own = |tag| LanguageNames.name(tag, &Language::parse(tag).unwrap()).unwrap();
/// assert_eq!((own("en"), own("es")), ("English".to_owned(), "español".to_owned()));
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct LanguageNames;

impl LanguageNames {
    /// The codes of the languages of ISO 639-1, those of two letters, in the order of the codes.
    pub fn values(&self) -> Vec<String> {
        LANGUAGES.split(' ').map(str::to_owned).collect()
    }

    /// The name of the language of the tag `tag` in `language`; `None` for a tag of a language with no name.
    pub fn name(&self, tag: &str, language: &Language) -> Option<String> {
        names::language(tag, language)
    }
}

impl<T: ChoiceKey> ChoiceRenderer<T> for CountryNames {
    fn value(&self, choice: &T) -> String {
        choice.key().into_owned()
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        let code = choice.key();
        self.name(&code, cx.language()).unwrap_or_else(|| code.into_owned())
    }
}

impl<T: ChoiceKey> ChoiceRenderer<T> for LanguageNames {
    fn value(&self, choice: &T) -> String {
        choice.key().into_owned()
    }

    fn label(&self, choice: &T, cx: &RenderContext<'_>) -> String {
        let tag = choice.key();
        self.name(&tag, cx.language()).unwrap_or_else(|| tag.into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_country_and_language_has_a_name_in_the_languages_bails_is_written_in() {
        for language in ["en", "de", "es", "fr"] {
            let language = Language::parse(language).unwrap();
            for code in CountryNames.values() {
                assert!(CountryNames.name(&code, &language).is_some(), "{code} in {language}");
            }
            for code in LanguageNames.values() {
                assert!(LanguageNames.name(&code, &language).is_some(), "{code} in {language}");
            }
        }
        assert_eq!(CountryNames.values().len(), 249);
    }

    #[test]
    fn a_tag_with_a_region_has_a_name_and_what_is_no_code_has_none() {
        let spanish = Language::parse("es-MX").unwrap();
        assert_eq!(CountryNames.name("US", &spanish).as_deref(), Some("Estados Unidos"));
        assert_eq!(CountryNames.name("", &spanish), None);
        assert_eq!(CountryNames.name("Spain", &spanish), None);
        let english = Language::parse("en").unwrap();
        assert_eq!(
            LanguageNames.name("pt-BR", &english).as_deref(),
            Some("Brazilian Portuguese")
        );
        assert_eq!(LanguageNames.name("", &english), None);
        assert_eq!(LanguageNames.name("xx", &english), None);
    }
}

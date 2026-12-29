//! The names of countries and of languages, and the order of texts, as a language has them (#1847): ICU4X's, with the
//! feature `formats`.

use crate::Language;

/// The places of `labels` in the order a dictionary of `language` has them, those equal in their own order; by their
/// letters in lower case alone without the feature `formats`.
pub(crate) fn order(labels: &[String], language: &Language) -> Vec<usize> {
    let mut places: Vec<usize> = (0..labels.len()).collect();
    #[cfg(feature = "formats")]
    if let Ok(collator) = icu_collator::Collator::try_new(
        (&super::icu::locale(language)).into(),
        icu_collator::options::CollatorOptions::default(),
    ) {
        places.sort_by(|one, other| collator.compare(&labels[*one], &labels[*other]));
        return places;
    }
    #[cfg(not(feature = "formats"))]
    let _ = language;
    places.sort_by_cached_key(|place| labels[*place].to_lowercase());
    places
}

/// The name of the country or region of the ISO 3166 code `code` in `language`; `None` when it has none there.
#[cfg(feature = "formats")]
pub(crate) fn country(code: &str, language: &Language) -> Option<String> {
    use icu_experimental::displaynames::multi::RegionDisplayNames;

    let region = code.parse().ok()?;
    let names = RegionDisplayNames::try_new((&super::icu::locale(language)).into(), Default::default()).ok()?;
    names.of(region).map(str::to_owned)
}

/// The name of the language of the tag `tag`, `es` or `pt-BR`, in `language`; `None` when it has none there.
#[cfg(feature = "formats")]
pub(crate) fn language(tag: &str, language: &Language) -> Option<String> {
    use icu_experimental::displaynames::multi::{LanguageDisplayNames, LocaleDisplayNamesFormatter};

    let locale = super::icu::locale(language);
    let tag = icu_locale_core::Locale::try_from_str(tag).ok()?;
    let names = LanguageDisplayNames::try_new((&locale).into(), Default::default()).ok()?;
    let name = names.of(tag.id.language)?;
    if tag.id.script.is_none() && tag.id.region.is_none() && tag.id.variants.is_empty() {
        return Some(name.to_owned());
    }
    let names = LocaleDisplayNamesFormatter::try_new((&locale).into(), Default::default()).ok()?;
    Some(names.of(&tag).into_owned())
}

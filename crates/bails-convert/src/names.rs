//! The names of a Wicket application in Bails: ids, keys of texts and files.

/// `name` with letters, digits, `_` and `-` only, starting with a letter, as a `bails:id` and a Fluent key do.
fn identifier(name: &str) -> String {
    let taken = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let mapped: String = name.chars().map(|c| if taken(c) { c } else { '-' }).collect();
    if mapped.starts_with(|c: char| c.is_ascii_alphabetic()) {
        mapped
    } else {
        format!("id-{}", mapped.trim_start_matches(['-', '_']))
    }
}

/// The `bails:id` of the `wicket:id` `id`: `address.city` is `address-city`.
pub fn id(id: &str) -> String {
    identifier(id)
}

/// The path of `bails:id`s of a path of `wicket:id`s, as `address:phone`; `None` for one that leaves its level.
pub fn path(path: &str) -> Option<String> {
    let ids: Vec<&str> = path.split(':').collect();
    if ids.iter().any(|id| id.is_empty() || *id == "..") {
        return None;
    }
    Some(ids.into_iter().map(id).collect::<Vec<_>>().join(":"))
}

/// The Fluent key of the key of a `.properties` file: `form.title` is `form-title`, and `form.name.Required`, a text
/// the framework looks up itself, `form-name-required`.
pub fn key(key: &str) -> String {
    match own(key) {
        Some(("", own)) => own.bails.to_owned(),
        Some((path, own)) => format!("{}-{}", identifier(path), own.bails),
        None => identifier(key),
    }
}

/// The name of the argument `name` of a text: `address.city` is `address-city`.
pub fn argument(name: &str) -> String {
    let parts: Vec<&str> = name
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|part| !part.is_empty())
        .collect();
    identifier(&parts.join("-"))
}

/// A text the framework looks up by itself, such as a validator's message.
#[derive(Debug)]
pub struct Own {
    /// Its key in Wicket, which the path of a component may precede: `StringValidator.maximum`.
    pub wicket: &'static str,
    /// Its key in Bails: `too-long`.
    pub bails: &'static str,
    /// Its arguments besides `label` and `input`, each with its name in Bails.
    pub args: &'static [(&'static str, &'static str)],
}

/// The text of the framework's own that `key` names, with the path of the component before it, without its last dot.
pub fn own(key: &str) -> Option<(&str, &'static Own)> {
    OWN.iter().find_map(|own| {
        let path = key.strip_suffix(own.wicket)?;
        let path = if path.is_empty() { path } else { path.strip_suffix('.')? };
        Some((path, own))
    })
}

const MIN: (&str, &str) = ("minimum", "min");
const MAX: (&str, &str) = ("maximum", "max");
/// The first field of two that must be equal, whose label is `$other`, and the second, which the message is about.
const EQUAL: &[(&str, &str)] = &[("label0", "other"), ("label1", "label"), ("input1", "input")];

const OWN: &[Own] = &{
    const fn own(wicket: &'static str, bails: &'static str, args: &'static [(&'static str, &'static str)]) -> Own {
        Own { wicket, bails, args }
    }
    [
        own("Required", "required", &[]),
        own("IConverter.Byte", "not-an-integer", &[]),
        own("IConverter.Short", "not-an-integer", &[]),
        own("IConverter.Integer", "not-an-integer", &[]),
        own("IConverter.Long", "not-an-integer", &[]),
        own("IConverter.BigInteger", "not-an-integer", &[]),
        own("IConverter.Float", "not-a-number", &[]),
        own("IConverter.Double", "not-a-number", &[]),
        own("IConverter.BigDecimal", "not-a-number", &[]),
        own("IConverter.Boolean", "not-a-boolean", &[]),
        own("IConverter.Character", "not-a-character", &[]),
        own("IConverter.Date", "not-a-date", &[]),
        own("IConverter.LocalDate", "not-a-date", &[]),
        own("IConverter.LocalTime", "not-a-time", &[]),
        own("IConverter.LocalDateTime", "not-a-date-time", &[]),
        own("IConverter.UUID", "not-a-uuid", &[]),
        own("RangeValidator.range", "out-of-range", &[MIN, MAX]),
        own("RangeValidator.minimum", "too-small", &[MIN]),
        own("RangeValidator.maximum", "too-large", &[MAX]),
        own("MinimumValidator", "too-small", &[MIN]),
        own("MaximumValidator", "too-large", &[MAX]),
        own("DateValidator.range", "out-of-range", &[MIN, MAX]),
        own("DateValidator.minimum", "too-small", &[MIN]),
        own("DateValidator.maximum", "too-large", &[MAX]),
        own("StringValidator.range", "length-out-of-range", &[MIN, MAX]),
        own("StringValidator.minimum", "too-short", &[MIN]),
        own("StringValidator.maximum", "too-long", &[MAX]),
        own("PatternValidator", "no-match", &[]),
        own("EmailAddressValidator", "not-an-email", &[]),
        own("RfcCompliantEmailAddressValidator", "not-an-email", &[]),
        own("UrlValidator", "not-a-url", &[]),
        own("CreditCardValidator", "not-a-card-number", &[]),
        own("EqualInputValidator", "not-equal", EQUAL),
        own("EqualPasswordInputValidator", "not-equal", EQUAL),
        own("null", "empty-choice", &[]),
        own("nullValid", "empty-choice", &[]),
        own("uploadTooLarge", "form-files-too-large", &[("maxSize", "size")]),
        own("uploadSingleFileTooLarge", "file-too-large", &[("fileMaxSize", "size")]),
        own(
            "uploadTooManyFiles",
            "form-too-many-files",
            &[("fileCountMax", "count")],
        ),
        own(
            "NavigatorLabel",
            "table-rows",
            &[("from", "from"), ("to", "to"), ("of", "of")],
        ),
        own("datatable.no-records-found", "table-no-records", &[]),
        own("PagingNavigator.first", "table-first", &[]),
        own("PagingNavigator.previous", "table-previous", &[]),
        own("PagingNavigator.next", "table-next", &[]),
        own("PagingNavigator.last", "table-last", &[]),
        own("PagingNavigation.page", "table-page", &[("page", "page")]),
    ]
};

/// Why Bails never looks up the text `key`, which Wicket looks up by itself; `None` for any other text.
pub fn unused(key: &str) -> Option<&'static str> {
    let ends = |wicket: &str| {
        key.strip_suffix(wicket)
            .is_some_and(|path| path.is_empty() || path.ends_with('.'))
    };
    if key.contains(".CSS.") {
        Some("a class of the style sheet is no text in Bails: write it in the template or the style sheet")
    } else if own(key).is_none()
        && (ends("IConverter") || key.starts_with("IConverter.") || key.contains(".IConverter."))
    {
        Some(
            "Bails has a message for each kind of value and none for all: `not-an-integer`, `not-a-number`, \
             `not-a-date` and the others of `bails::form`",
        )
    } else if ends("StringValidator.exact") {
        Some("Bails says `length-out-of-range` of a length that must be exact, with the same `$min` and `$max`")
    } else if ends("RangeValidator.exact") {
        Some("Bails says `out-of-range` of a value that must be exact, with the same `$min` and `$max`")
    } else if ends("NumberValidator.positive") || ends("NumberValidator.negative") {
        Some("Bails says `not-more-than` or `not-less-than`, with `$min` or `$max`")
    } else if ends("uploadFailed") {
        Some("Bails has no message for all uploads that fail: `bails::form` lists those of its file fields")
    } else {
        None
    }
}

/// The language that `locale` names, as Java's `pt_BR` or as `pt-BR`; `None` when it is not one.
pub fn language(locale: &str) -> Option<String> {
    let mut parts = locale.split(['_', '-']).peekable();
    let all = |part: &str, is: fn(&u8) -> bool| part.as_bytes().iter().all(is);
    let first = parts.next()?;
    if !matches!(first.len(), 2 | 3) || !all(first, u8::is_ascii_lowercase) {
        return None;
    }
    // Java's older names.
    let first = match first {
        "iw" => "he",
        "in" => "id",
        "ji" => "yi",
        first => first,
    };
    let region = parts.next_if(|part| {
        (part.len() == 2 && all(part, u8::is_ascii_uppercase)) || (part.len() == 3 && all(part, u8::is_ascii_digit))
    });
    // `zh_TW_#Hant`: Java writes the script last, and BCP 47 before the region.
    let script = parts.next_if(|part| {
        let part = part.strip_prefix('#').unwrap_or(part);
        part.len() == 4 && all(part, u8::is_ascii_alphabetic)
    });
    let script = script.map(|script| script.strip_prefix('#').unwrap_or(script));
    if parts.next().is_some() {
        return None;
    }
    let parts = [Some(first), script, region];
    Some(parts.into_iter().flatten().collect::<Vec<_>>().join("-"))
}

/// A class's name in snake case: `HTMLEditorPage` is `html_editor_page`, and the inner class `Shop$Row` `shop_row`.
pub fn snake(class: &str) -> String {
    let chars: Vec<char> = class.chars().collect();
    let mut out = String::new();
    for (at, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !out.ends_with('_') {
                out.push('_');
            }
            continue;
        }
        let before = at.checked_sub(1).map(|before| chars[before]);
        let starts = c.is_uppercase()
            && before.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_numeric()
                    || (before.is_uppercase() && chars.get(at + 1).is_some_and(|next| next.is_lowercase()))
            });
        if starts {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The name of a page, from its class in snake case: `customer_page` is `customer`.
pub fn page(snake: &str) -> &str {
    snake
        .strip_suffix("_page")
        .filter(|name| !name.is_empty())
        .unwrap_or(snake)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_keys_hold_what_bails_takes() {
        assert_eq!(id("firstName"), "firstName");
        assert_eq!(id("address.city"), "address-city");
        assert_eq!(id("_row"), "id-row");
        assert_eq!(id("1st"), "id-1st");
        assert_eq!(path("address:home.phone").as_deref(), Some("address:home-phone"));
        assert_eq!(path("..:phone"), None);
        assert_eq!(path(""), None);
        assert_eq!(key("form.title"), "form-title");
        assert_eq!(argument("address.city"), "address-city");
        assert_eq!(argument("lines[0].price()"), "lines-0-price");
        assert_eq!(argument("0"), "id-0");
    }

    #[test]
    fn the_texts_the_framework_looks_up_have_their_names_in_bails() {
        for (wicket, bails) in [
            ("Required", "required"),
            ("form.name.Required", "form-name-required"),
            ("form.first_name.StringValidator.maximum", "form-first_name-too-long"),
            ("form.age.IConverter.Integer", "form-age-not-an-integer"),
            ("form.country.null", "form-country-empty-choice"),
            ("NavigatorLabel", "table-rows"),
            ("notRequired", "notRequired"),
            ("Required.hint", "Required-hint"),
        ] {
            assert_eq!(key(wicket), bails);
        }
        assert!(unused("IConverter").is_some());
        assert!(unused("form.age.IConverter.Money").is_some());
        assert!(unused("form.age.IConverter.Integer").is_none());
        assert!(unused("TabbedPanel.CSS.last").is_some());
        assert!(unused("form.title").is_none());
    }

    #[test]
    fn a_locale_of_java_is_a_language() {
        for (locale, expected) in [
            ("es", "es"),
            ("pt_BR", "pt-BR"),
            ("pt-BR", "pt-BR"),
            ("es_419", "es-419"),
            ("iw_IL", "he-IL"),
            ("zh_TW_#Hant", "zh-Hant-TW"),
        ] {
            assert_eq!(language(locale).as_deref(), Some(expected));
        }
        for locale in ["", "mobile", "EN", "es_", "es_cr", "../a", "es_ES_big_one"] {
            assert_eq!(language(locale), None, "{locale}");
        }
    }

    #[test]
    fn files_are_named_after_their_classes() {
        for (class, file) in [
            ("CustomerPage", "customer_page"),
            ("HTMLEditor", "html_editor"),
            ("Shop$Row", "shop_row"),
            ("Step2Panel", "step2_panel"),
            ("Home_es", "home_es"),
        ] {
            assert_eq!(snake(class), file);
        }
        assert_eq!(page("customer_page"), "customer");
        assert_eq!(page("page"), "page");
        assert_eq!(page("_page"), "_page");
    }
}

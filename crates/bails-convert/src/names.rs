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

/// The Fluent key of the key of a `.properties` file: `form.title` is `form-title`.
pub fn key(key: &str) -> String {
    identifier(key)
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
        assert_eq!(key("form.name.Required"), "form-name-Required");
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

//! The little a template and its texts need from their Java class: which class it extends, whose markup is its layout,
//! and whether it is the application's, whose texts every page finds.

use std::collections::BTreeMap;

/// The Java classes of an application, by the path of their file without its extension: `com/acme/HomePage`.
#[derive(Debug, Default)]
pub struct Classes {
    sources: BTreeMap<String, String>,
}

impl Classes {
    /// Adds the file `path`, without its extension, which holds `source`.
    pub fn add(&mut self, path: String, source: &str) {
        self.sources.insert(path, code(source));
    }

    /// Whether there is a file `path`.
    pub fn has(&self, path: &str) -> bool {
        self.sources.contains_key(path)
    }

    /// The path of the closest class `path` extends, over any number of classes, of which `has_markup` is true.
    pub fn layout_of(&self, path: &str, has_markup: impl Fn(&str) -> bool) -> Option<String> {
        let mut seen = vec![path.to_owned()];
        loop {
            let current = self.superclass(seen.last()?)?;
            if seen.contains(&current) {
                return None;
            }
            if has_markup(&current) {
                return Some(current);
            }
            seen.push(current);
        }
    }

    /// How many classes of the application's folders the class at `path` extends, one after the other, when it is the
    /// application's own class, or one that starts a library with it; `None` for any other class.
    pub fn application(&self, path: &str) -> Option<usize> {
        let mut seen = vec![path.to_owned()];
        loop {
            let current = seen.last()?;
            if let Some(parent) = self.superclass(current) {
                if seen.contains(&parent) {
                    return None;
                }
                seen.push(parent);
                continue;
            }
            let source = self.sources.get(current)?;
            let class = current.rsplit('/').next().unwrap_or(current);
            let first = extends(source, class);
            let first = first.as_deref().unwrap_or(class).rsplit('.').next().unwrap_or(class);
            let starts = header(source, class).any(|word| word.rsplit('.').next() == Some("IInitializer"));
            return (starts || first.ends_with("Application")).then_some(seen.len() - 1);
        }
    }

    /// The path of the class that the class at `path` extends, if it is one of the application's.
    fn superclass(&self, path: &str) -> Option<String> {
        let (folder, class) = path.rsplit_once('/').unwrap_or(("", path));
        let outer = class.split('$').next().unwrap_or(class);
        let name = class.rsplit('$').next().unwrap_or(class);
        let source = self.sources.get(&join(folder, outer))?;
        let parent = extends(source, name)?;
        if parent.contains('.') {
            let full = parent.replace('.', "/");
            return self.has(&full).then_some(full);
        }
        let imported = words(source).collect::<Vec<_>>().windows(2).find_map(|pair| {
            let full = (pair[0] == "import").then(|| pair[1].replace('.', "/"))?;
            full.ends_with(&format!("/{parent}")).then_some(full)
        });
        if let Some(full) = imported {
            return self.has(&full).then_some(full);
        }
        let near = join(folder, &parent);
        if self.has(&near) {
            return Some(near);
        }
        // Of a package imported whole: the only class of its name.
        let mut named = self
            .sources
            .keys()
            .filter(|path| path.rsplit('/').next() == Some(parent.as_str()));
        let only = named.next()?.clone();
        named.next().is_none().then_some(only)
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// The names, dotted ones whole, and the other characters of `code`, but for its white space.
fn words(code: &str) -> impl Iterator<Item = &str> {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.');
    let mut rest = code;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        let first = rest.chars().next()?;
        let end = if part(first) {
            rest.find(|c| !part(c)).unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (word, after) = rest.split_at(end);
        rest = after;
        Some(word)
    })
}

/// The words between the name of `class` and its body in `code`.
fn header<'c>(code: &'c str, class: &str) -> impl Iterator<Item = &'c str> {
    let mut words = words(code);
    while let Some(word) = words.next() {
        if word == "class" && words.next() == Some(class) {
            break;
        }
    }
    words.take_while(|word| *word != "{")
}

/// The class that `class` extends in `code`, without its type arguments.
fn extends(code: &str, class: &str) -> Option<String> {
    let mut words = header(code, class);
    let mut depth = 0usize;
    loop {
        match words.next()? {
            "<" => depth += 1,
            ">" => depth = depth.saturating_sub(1),
            "extends" if depth == 0 => return words.next().map(str::to_owned),
            _ => {}
        }
    }
}

/// `source` without its comments, and with its strings and characters empty.
fn code(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |at| &rest[at..]);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.find("*/").map_or("", |at| &comment[at + 2..]);
            out.push(' ');
        } else if let Some(block) = rest.strip_prefix("\"\"\"") {
            rest = quoted(block, "\"\"\"");
            out.push_str("\"\"");
        } else if c == '"' || c == '\'' {
            rest = quoted(&rest[1..], &rest[..1]);
            out.push_str("\"\"");
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// What follows the `quote` that ends the string `rest` is in.
fn quoted<'s>(rest: &'s str, quote: &str) -> &'s str {
    let mut escaped = false;
    for (at, c) in rest.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if rest[at..].starts_with(quote) {
            return &rest[at + quote.len()..];
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(files: &[(&str, &str)]) -> Classes {
        let mut classes = Classes::default();
        for (path, source) in files {
            classes.add((*path).to_owned(), source);
        }
        classes
    }

    #[test]
    fn the_layout_is_of_the_closest_superclass_with_markup() {
        let classes = classes(&[
            (
                "shop/OrderPage",
                r#"/* class OrderPage extends Wrong { */ // class OrderPage extends Wrong
                   String s = "class OrderPage extends Wrong"; char c = '"';
                   public class OrderPage<T extends Order> extends SignedInPage<T> { }"#,
            ),
            (
                "shop/SignedInPage",
                "import shop.base.*; abstract class SignedInPage<T> extends BasePage {}",
            ),
            ("shop/base/BasePage", "public class BasePage extends WebPage {}"),
        ]);
        let layout = classes.layout_of("shop/OrderPage", |path| path == "shop/base/BasePage");
        assert_eq!(layout.as_deref(), Some("shop/base/BasePage"));
        assert_eq!(classes.layout_of("shop/base/BasePage", |_| true), None);
        assert_eq!(classes.layout_of("shop/NoFile", |_| true), None);
    }

    #[test]
    fn a_superclass_is_found_by_its_import_its_package_or_its_name_when_only_one_has_it() {
        let base = "class Base {}";
        let classes = classes(&[
            ("a/Base", base),
            ("b/Base", base),
            ("c/One", "import b.Base; class One extends Base {}"),
            ("a/Two", "class Two extends Base {}"),
            ("c/Three", "class Three extends Base {}"),
            ("c/Four", "class Four extends a.Base {}"),
            ("c/Five", "class Five { static class Row extends b.Base {} }"),
            ("c/Loop", "class Loop extends Loop {}"),
        ]);
        let layout = |path: &str| classes.layout_of(path, |_| true);
        assert_eq!(layout("c/One").as_deref(), Some("b/Base"));
        assert_eq!(layout("a/Two").as_deref(), Some("a/Base"));
        assert_eq!(layout("c/Three"), None);
        assert_eq!(layout("c/Four").as_deref(), Some("a/Base"));
        assert_eq!(layout("c/Five$Row").as_deref(), Some("b/Base"));
        assert_eq!(layout("c/Loop"), None);
    }

    #[test]
    fn the_application_s_class_is_known_by_what_it_extends_first() {
        let classes = classes(&[
            ("a/Shop", "class Shop extends BaseShop {}"),
            (
                "a/BaseShop",
                "class BaseShop extends org.acme.AuthenticatedWebApplication {}",
            ),
            ("a/JobApplication", "class JobApplication extends Panel {}"),
            ("a/Start", "public class Start implements IInitializer {}"),
            (
                "a/Home",
                "class Home extends WebPage { class Row implements IInitializer {} }",
            ),
        ]);
        let application = |path: &str| classes.application(path);
        assert_eq!(application("a/Shop"), Some(1));
        assert_eq!(application("a/BaseShop"), Some(0));
        assert_eq!(application("a/JobApplication"), None);
        assert_eq!(application("a/Start"), Some(0));
        assert_eq!(application("a/Home"), None);
        assert_eq!(application("a/NoFile"), None);
    }
}

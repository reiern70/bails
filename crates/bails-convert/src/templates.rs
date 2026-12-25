//! The templates of an application: found in its folders, converted, and written into another.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use bails_template::{html, template};

use crate::files::{self, cannot, split, start, walk};
use crate::java::Classes;
use crate::{Note, markup, names};

/// The templates of an application, converted.
#[derive(Debug, Default)]
pub struct Templates {
    /// The templates, in the order of their files.
    pub templates: Vec<Template>,
    /// The files that could not be converted, with why.
    pub failed: Vec<(PathBuf, Note)>,
    /// How many other `.html` files there are: with nothing of Wicket's, and no Java class beside them.
    pub others: usize,
}

/// A template, converted.
#[derive(Debug)]
pub struct Template {
    /// The file it was read from.
    pub from: PathBuf,
    /// The file it is written to, in the folder of the new templates, with `/` between its parts.
    pub to: String,
    /// What it holds.
    pub html: String,
    /// What a person has to look at in the file it was read from.
    pub notes: Vec<Note>,
    /// Why `#[template]` refuses what it holds, if it does: the first mistake, where it is in the new file.
    pub refused: Option<Note>,
}

/// An `.html` file found.
pub(crate) struct Found {
    pub file: PathBuf,
    source: Result<String, String>,
}

/// The Java classes and the templates of an application, as they are.
pub(crate) struct Sources {
    /// The classes.
    pub classes: Classes,
    /// The files of the classes, with what they hold, by their paths without the extension.
    pub java: BTreeMap<String, (PathBuf, String)>,
    /// The templates, by their paths without the extension.
    pub pages: BTreeMap<String, Found>,
    /// How many other `.html` files there are.
    others: usize,
}

impl Sources {
    /// Reads those in `folders`, and gives `other` each file that is neither, with its path in its folder.
    pub fn read(
        folders: &[PathBuf],
        other: &mut impl FnMut(&Path, &str) -> Result<(), String>,
    ) -> Result<Self, String> {
        let mut classes = Classes::default();
        let mut java = BTreeMap::new();
        let mut pages = BTreeMap::new();
        for folder in folders {
            walk(folder, "", &mut |file, path| {
                if let Some(path) = path.strip_suffix(".java") {
                    // One that is no UTF-8 still says which class it extends.
                    let source = fs::read(file).map_err(|e| cannot("read", file, &e))?;
                    let source = String::from_utf8_lossy(&source).into_owned();
                    classes.add(path.to_owned(), &source);
                    java.insert(path.to_owned(), (file.to_owned(), source));
                } else if let Some(path) = path.strip_suffix(".html") {
                    let source = fs::read(file).map_err(|e| cannot("read", file, &e))?;
                    let source = String::from_utf8(source).map_err(|_| "it is not UTF-8: convert it first".to_owned());
                    let found = Found {
                        file: file.to_owned(),
                        source,
                    };
                    if let Some(first) = pages.insert(path.to_owned(), found) {
                        return Err(format!(
                            "{} and {} are one template",
                            first.file.display(),
                            file.display()
                        ));
                    }
                } else {
                    other(file, path)?;
                }
                Ok(())
            })?;
        }
        let found = pages.len();
        pages.retain(|path, page: &mut Found| {
            has_class(&classes, path) || page.source.as_ref().map_or(true, |source| markup::has_wicket(source))
        });
        let others = found - pages.len();
        Ok(Self {
            classes,
            java,
            pages,
            others,
        })
    }

    /// The files of the templates, by the paths of their classes.
    pub fn files(&self) -> Result<BTreeMap<String, String>, String> {
        names_of(self.pages.keys())
    }
}

/// Converts the templates in `folders`, whose Java classes are in any of them, beside the templates or not.
///
/// # Errors
///
/// When a folder cannot be read, or two templates have one name.
pub fn convert(folders: &[PathBuf]) -> Result<Templates, String> {
    converted(&Sources::read(folders, &mut |_, _| Ok(()))?)
}

/// Converts the templates of `sources`.
pub(crate) fn converted(sources: &Sources) -> Result<Templates, String> {
    let Sources { classes, pages, .. } = sources;
    let files = sources.files()?;
    let mut templates = Templates {
        others: sources.others,
        ..Templates::default()
    };
    for (path, page) in pages {
        let to = &files[path];
        // The markup of a language or of a variation is that of the class without it.
        let base = base(path, |path| pages.contains_key(path));
        let layout = classes.layout_of(base.unwrap_or(path), |path| pages.contains_key(path));
        let layout = layout.map(|layout| relative(to, &files[&layout]));
        let converted = match &page.source {
            Ok(source) => markup::convert(source, layout.as_deref()),
            Err(message) => Err(start(message.clone())),
        };
        let mut converted = match converted {
            Ok(converted) => converted,
            Err(note) => {
                templates.failed.push((page.file.clone(), note));
                continue;
            }
        };
        if let Some(base) = base {
            converted.notes.insert(
                0,
                start(format!(
                    "it is `{}` for a language, a style or a variation: a component of Bails has one template, so put \
                     what differs in its texts, or show one part or the other",
                    files[base]
                )),
            );
        }
        let refused = refused(&converted.html, to);
        templates.templates.push(Template {
            from: page.file.clone(),
            to: to.clone(),
            html: converted.html,
            notes: converted.notes,
            refused,
        });
    }
    Ok(templates)
}

/// Why `#[template]` refuses `html`, the template `label`, if it does: its first mistake.
pub(crate) fn refused(html: &str, label: &str) -> Option<Note> {
    /// How deep the elements of a template may be nested here: each takes room on the stack of who reads it.
    const MAX_DEPTH: usize = 400;
    match markup::depth(html) {
        Ok(depth) if depth <= MAX_DEPTH => {}
        Ok(_) => {
            return Some(start(format!(
                "more than {MAX_DEPTH} elements are open inside each other"
            )));
        }
        Err(note) => return Some(note),
    }
    template::read(html, label).err().map(|e| {
        let (line, column) = html::line_column(html, e.offset);
        Note {
            line,
            column,
            message: match by_hand(&e.message) {
                Some(does) => format!("{}: {does}", e.message),
                None => e.message,
            },
        }
    })
}

/// What to do about a mistake that Wicket's own markup makes, which the `message` of `#[template]` does not say.
fn by_hand(message: &str) -> Option<&'static str> {
    if message.starts_with("<bails:child/> cannot be inside an element with a bails:id") {
        Some(
            "take that bails:id off when the element only groups, or move the element, with its component, into each \
             template that extends this one",
        )
    } else if message.starts_with("a template holds a <bails:panel> or a <bails:extend>, not both") {
        Some("keep the one whose markup the component shows, and take the tags of the other out")
    } else {
        None
    }
}

impl Templates {
    /// Writes the templates into the folder `out`, or nothing if one of their files is there.
    ///
    /// # Errors
    ///
    /// When a file is there, or cannot be written.
    pub fn save(&self, out: &Path) -> Result<(), String> {
        let files = self.templates.iter();
        files::save(
            out,
            files.map(|template| (template.to.as_str(), template.html.as_str())),
        )
    }
}

/// Whether the template at `path` has its class: its own file, or that of the class around it.
pub(crate) fn has_class(classes: &Classes, path: &str) -> bool {
    let (folder, class) = split(path);
    let outer = class.split('$').next().unwrap_or(class);
    classes.has(path) || classes.has(&format!("{folder}{outer}"))
}

/// The template that the one at `path` is for a language, a style or a variation, as `Home` is of `Home_es`.
pub(crate) fn base(path: &str, is_template: impl Fn(&str) -> bool) -> Option<&str> {
    let name = split(path).0.len();
    let ends = path[name..].rmatch_indices('_').map(|(at, _)| &path[..name + at]);
    ends.into_iter().find(|base| is_template(base))
}

/// The files of the templates at `paths`: in snake case, a page's without its `_page`, and without the folders they
/// all share.
fn names_of<'p>(paths: impl Iterator<Item = &'p String> + Clone) -> Result<BTreeMap<String, String>, String> {
    let shared = paths.clone().map(|path| split(path).0).reduce(|shared, folder| {
        let same = shared
            .split_inclusive('/')
            .zip(folder.split_inclusive('/'))
            .take_while(|(a, b)| a == b);
        &shared[..same.map(|(a, _)| a.len()).sum()]
    });
    let shared = shared.map_or(0, str::len);
    let long: Vec<(String, String, String)> = paths
        .map(|path| {
            let (folder, class) = split(path);
            (path.clone(), folder[shared..].to_owned(), names::snake(class))
        })
        .collect();
    let taken: BTreeSet<(&str, &str)> = long.iter().map(|(_, folder, name)| (&**folder, &**name)).collect();
    let mut files = BTreeMap::new();
    let mut used: BTreeMap<String, &str> = BTreeMap::new();
    for (path, folder, name) in &long {
        let page = names::page(name);
        let name = if taken.contains(&(folder.as_str(), page)) {
            name
        } else {
            page
        };
        let file = format!("{folder}{name}.html");
        if let Some(first) = used.insert(file.clone(), path) {
            return Err(format!(
                "the templates {first} and {path} would both be {file}: rename one"
            ));
        }
        files.insert(path.clone(), file);
    }
    Ok(files)
}

/// The path of the file `to` from the folder of the file `from`.
fn relative(from: &str, to: &str) -> String {
    let folders: Vec<&str> = split(from).0.split_terminator('/').collect();
    let parts: Vec<&str> = to.split('/').collect();
    let same = folders.iter().zip(&parts).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..", folders.len() - same);
    up.chain(parts[same..].iter().copied()).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_lose_their_shared_folders_and_pages_their_suffix() {
        let paths = ["com/a/HomePage", "com/a/orders/OrderPage", "com/a/orders/OrderPanel"].map(str::to_owned);
        let files = names_of(paths.iter()).unwrap();
        let files: Vec<&str> = files.values().map(String::as_str).collect();
        assert_eq!(files, ["home.html", "orders/order.html", "orders/order_panel.html"]);
    }

    #[test]
    fn a_page_keeps_its_suffix_when_another_template_has_its_name() {
        let paths = ["Order", "OrderPage"].map(str::to_owned);
        let names: Vec<String> = names_of(paths.iter()).unwrap().into_values().collect();
        assert_eq!(names, ["order.html", "order_page.html"]);
        let paths = ["FooBar", "Foo_Bar"].map(str::to_owned);
        assert!(
            names_of(paths.iter())
                .unwrap_err()
                .contains("would both be foo_bar.html")
        );
    }

    #[test]
    fn a_layout_is_named_from_the_folder_of_its_template() {
        assert_eq!(relative("home.html", "layout.html"), "layout.html");
        assert_eq!(relative("a/home.html", "layout.html"), "../layout.html");
        assert_eq!(relative("a/b/home.html", "a/c/layout.html"), "../c/layout.html");
    }

    #[test]
    fn a_language_s_template_is_its_class_s() {
        let there = |path: &str| path == "a_b/Home";
        assert_eq!(base("a_b/Home_es_CR", there), Some("a_b/Home"));
        assert_eq!(base("a_b/Home", there), None);
        assert_eq!(base("a_b/My_Home", there), None);
    }
}

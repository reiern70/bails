//! The templates of an application: found in its folders, converted, and written into another.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use bails_template::{html, template};

use crate::java::Classes;
use crate::{Note, markup, names};

/// The folders that hold no sources.
const SKIPPED: &[&str] = &["build", "node_modules", "target"];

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
struct Found {
    file: PathBuf,
    source: Result<String, String>,
}

/// Converts the templates in `folders`, whose Java classes are in any of them, beside the templates or not.
///
/// # Errors
///
/// When a folder cannot be read, or two templates have one name.
pub fn convert(folders: &[PathBuf]) -> Result<Templates, String> {
    let mut classes = Classes::default();
    let mut pages = BTreeMap::new();
    for folder in folders {
        walk(folder, "", &mut |file, path| {
            if let Some(path) = path.strip_suffix(".java") {
                // One that is no UTF-8 still says which class it extends.
                let source = fs::read(file).map_err(|e| cannot("read", file, &e))?;
                classes.add(path.to_owned(), &String::from_utf8_lossy(&source));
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
            }
            Ok(())
        })?;
    }

    let found = pages.len();
    pages.retain(|path, page| {
        has_class(&classes, path) || page.source.as_ref().map_or(true, |source| markup::has_wicket(source))
    });
    let others = found - pages.len();
    let files = files(pages.keys())?;
    let mut templates = Templates {
        others,
        ..Templates::default()
    };
    for (path, page) in &pages {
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
        let refused = template::read(&converted.html, to).err().map(|e| {
            let (line, column) = html::line_column(&converted.html, e.offset);
            Note {
                line,
                column,
                message: e.message,
            }
        });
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

impl Templates {
    /// Writes the templates into the folder `out`, or nothing if one of their files is there.
    ///
    /// # Errors
    ///
    /// When a file is there, or cannot be written.
    pub fn save(&self, out: &Path) -> Result<(), String> {
        let there = self.templates.iter().map(|template| out.join(&template.to));
        if let Some(file) = there.into_iter().find(|file| file.symlink_metadata().is_ok()) {
            return Err(format!("{} is already there: nothing was written", file.display()));
        }
        for template in &self.templates {
            let file = out.join(&template.to);
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder).map_err(|e| cannot("write", folder, &e))?;
            }
            fs::File::create_new(&file)
                .and_then(|mut new| new.write_all(template.html.as_bytes()))
                .map_err(|e| cannot("write", &file, &e))?;
        }
        Ok(())
    }
}

fn cannot(what: &str, file: &Path, e: &std::io::Error) -> String {
    format!("cannot {what} {}: {e}", file.display())
}

fn start(message: String) -> Note {
    Note {
        line: 1,
        column: 1,
        message,
    }
}

/// Gives `each` the files in `folder`, which is `path` in the folder the walk started from, and in the folders in it,
/// but for hidden ones, those of [`SKIPPED`] and links.
fn walk(folder: &Path, path: &str, each: &mut impl FnMut(&Path, &str) -> Result<(), String>) -> Result<(), String> {
    let failed = |e: std::io::Error| cannot("read", folder, &e);
    let mut entries = fs::read_dir(folder)
        .map_err(failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let path = if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}/{name}")
        };
        let kind = entry.file_type().map_err(failed)?;
        if kind.is_file() {
            each(&entry.path(), &path)?;
        } else if kind.is_dir() && !SKIPPED.contains(&name) {
            walk(&entry.path(), &path, each)?;
        }
    }
    Ok(())
}

/// Whether the template at `path` has its class: its own file, or that of the class around it.
fn has_class(classes: &Classes, path: &str) -> bool {
    let (folder, class) = split(path);
    let outer = class.split('$').next().unwrap_or(class);
    classes.has(path) || classes.has(&format!("{folder}{outer}"))
}

/// The folder of `path`, with its `/`, and its last part.
fn split(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |at| at + 1))
}

/// The template that the one at `path` is for a language, a style or a variation, as `Home` is of `Home_es`.
fn base(path: &str, is_template: impl Fn(&str) -> bool) -> Option<&str> {
    let name = split(path).0.len();
    let ends = path[name..].rmatch_indices('_').map(|(at, _)| &path[..name + at]);
    ends.into_iter().find(|base| is_template(base))
}

/// The files of the templates at `paths`: in snake case, a page's without its `_page`, and without the folders they
/// all share.
fn files<'p>(paths: impl Iterator<Item = &'p String> + Clone) -> Result<BTreeMap<String, String>, String> {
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
        let files = files(paths.iter()).unwrap();
        let files: Vec<&str> = files.values().map(String::as_str).collect();
        assert_eq!(files, ["home.html", "orders/order.html", "orders/order_panel.html"]);
    }

    #[test]
    fn a_page_keeps_its_suffix_when_another_template_has_its_name() {
        let paths = ["Order", "OrderPage"].map(str::to_owned);
        let names: Vec<String> = files(paths.iter()).unwrap().into_values().collect();
        assert_eq!(names, ["order.html", "order_page.html"]);
        let paths = ["FooBar", "Foo_Bar"].map(str::to_owned);
        assert!(files(paths.iter()).unwrap_err().contains("would both be foo_bar.html"));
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

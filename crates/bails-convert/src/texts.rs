//! The texts of an application: its `.properties` files, found in its folders, converted, and written as Fluent's.

use std::collections::btree_map::Entry as Slot;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::files::{self, cannot, split, start};
use crate::java::Classes;
use crate::properties::{Entry, Item};
use crate::templates::{Sources, base, has_class};
use crate::{Note, fluent, names, properties};

/// How the names of the files end, the one read first when a class has several for a language, as Wicket does.
const ENDS: &[&str] = &[".properties", ".utf8.properties", ".properties.xml"];
/// The files whose texts are those of a whole package.
const PACKAGE: &[&str] = &["wicket-package", "package"];

/// The texts of an application, converted.
#[derive(Debug, Default)]
pub struct Texts {
    /// The files to write, in the order of their names.
    pub files: Vec<File>,
    /// The files that could not be converted, with why.
    pub failed: Vec<(PathBuf, Note)>,
    /// How many other `.properties` files there are, whose names are no class's.
    pub others: usize,
}

/// A file of Fluent's.
#[derive(Debug)]
pub struct File {
    /// The file it is written to, in the folder of the new texts, with `/` between its parts: `en/customer.ftl`.
    pub to: String,
    /// What it holds.
    pub ftl: String,
    /// How many texts that is.
    pub count: usize,
    /// What a person has to look at, each in the file it was read from.
    pub notes: Vec<(PathBuf, Note)>,
    /// Why Fluent refuses what it holds, if it does: the first mistake, where it is in the new file.
    pub refused: Option<Note>,
}

/// Whose texts a file has.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// Every page's, those of the application's class the first; of several classes, of the one that extends the most.
    Application(usize),
    /// Those of a package.
    Package,
    /// Those of the class at a path.
    Class(String),
}

/// A `.properties` file found.
#[derive(Debug)]
struct Found {
    file: PathBuf,
    owner: Owner,
    /// Its language, when its name has one.
    language: Option<String>,
}

/// Converts the texts in `folders`, whose templates and Java classes are in any of them, beside the texts or not. Those
/// of the files that name no language are in `language`.
///
/// # Errors
///
/// When a folder cannot be read, or two templates have one name.
pub fn convert(folders: &[PathBuf], language: &str) -> Result<Texts, String> {
    let mut there = Vec::new();
    let sources = Sources::read(folders, &mut |file, path| {
        if let Some(end) = ENDS.iter().rposition(|end| path.ends_with(end)) {
            let path = path[..path.len() - ENDS[end].len()].to_owned();
            there.push((path, end, file.to_owned()));
        }
        Ok(())
    })?;
    let templates = sources.files()?;
    there.sort();

    let mut texts = Texts::default();
    let mut found: Vec<Found> = Vec::new();
    let mut read: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (path, _, file) in there {
        match owner(&path, &sources.classes, &templates) {
            Ok(Some((owner, language))) => {
                if let Some(first) = read.get(&path) {
                    let message = format!("Wicket reads {} in its place", first.display());
                    texts.failed.push((file, start(message)));
                    continue;
                }
                read.insert(path, file.clone());
                found.push(Found { file, owner, language });
            }
            Ok(None) => texts.others += 1,
            Err(message) => texts.failed.push((file, start(message))),
        }
    }

    let classes = found.iter().filter_map(|found| match &found.owner {
        Owner::Class(path) => Some(path.as_str()),
        _ => None,
    });
    let mut names = bundles(&classes.collect(), &templates);
    // Those of a file with the language first: Wicket finds them before those of the file without one.
    found.sort_by(|a, b| (&a.owner, a.language.is_none(), &a.file).cmp(&(&b.owner, b.language.is_none(), &b.file)));
    let mut written: BTreeMap<String, Vec<(Found, Vec<Item>)>> = BTreeMap::new();
    for found in found {
        let items = match items(&found.file)? {
            Ok(items) => items,
            Err(note) => {
                texts.failed.push((found.file, note));
                continue;
            }
        };
        let language = found.language.as_deref().unwrap_or(language);
        let to = match &found.owner {
            Owner::Class(path) => format!("{language}/{}.ftl", names[path].0),
            _ => format!("{language}.ftl"),
        };
        written.entry(to).or_default().push((found, items));
    }
    texts.failed.sort_by(|a, b| a.0.cmp(&b.0));

    let mut regions = regions(written.keys());
    for (to, sources) in &written {
        let mut file = file(to, sources);
        let from = &sources[0].0;
        let mut about = Vec::new();
        if let Owner::Class(path) = &from.owner {
            // Once, not for each language.
            about.extend(names.get_mut(path).and_then(|(_, note)| note.take()));
        }
        let spoken = to.split(['/', '.']).next().unwrap_or_default();
        if let Some(wide) = regions.remove(spoken) {
            about.push(format!(
                "a text that `{spoken}` lacks is looked up in the default language, not in `{wide}` as Wicket does: give \
                 `{spoken}` all the texts of `{wide}`, or make the two one"
            ));
        }
        let about = about.into_iter().map(|message| (from.file.clone(), start(message)));
        file.notes.splice(0..0, about);
        texts.files.push(file);
    }
    Ok(texts)
}

impl Texts {
    /// Writes the texts into the folder `out`, or nothing if one of their files is there.
    ///
    /// # Errors
    ///
    /// When a file is there, or cannot be written.
    pub fn save(&self, out: &Path) -> Result<(), String> {
        let files = self.files.iter();
        files::save(out, files.map(|file| (file.to.as_str(), file.ftl.as_str())))
    }
}

/// What the file `file` holds, or why it cannot be converted.
fn items(file: &Path) -> Result<Result<Vec<Item>, Note>, String> {
    let bytes = fs::read(file).map_err(|e| cannot("read", file, &e))?;
    let name = file.to_string_lossy();
    let xml = name.ends_with(".xml");
    let latin = if xml {
        properties::says_latin(&bytes)
    } else {
        !name.ends_with(".utf8.properties")
    };
    Ok(properties::decode(bytes, latin).map_err(start).and_then(|source| {
        if xml {
            properties::read_xml(&source)
        } else {
            properties::read(&source)
        }
    }))
}

/// Whose texts the file `path`, without what [`ENDS`] it, has, and in which language; `None` for a file of none.
fn owner(
    path: &str,
    classes: &Classes,
    templates: &BTreeMap<String, String>,
) -> Result<Option<(Owner, Option<String>)>, String> {
    let (folder, name) = split(path);
    for package in PACKAGE {
        let Some(rest) = name.strip_prefix(package) else {
            continue;
        };
        if rest.is_empty() {
            return Ok(Some((Owner::Package, None)));
        }
        if let Some(language) = rest.strip_prefix('_').and_then(names::language) {
            return Ok(Some((Owner::Package, Some(language))));
        }
    }
    // `Home_es_CR`, then `Home_es`, then `Home`.
    let ends = name.rmatch_indices('_').map(|(at, _)| &path[..folder.len() + at]);
    let class = std::iter::once(path).chain(ends).find(|path| has_class(classes, path));
    let class = class.or_else(|| {
        let mut class = templates.contains_key(path).then_some(path);
        while let Some(wider) = base(class.unwrap_or(path), |path| templates.contains_key(path)) {
            class = Some(wider);
        }
        class
    });
    let Some(class) = class else {
        return if name.starts_with(|c: char| c.is_uppercase()) {
            Err("no Java class nor template of its name is in the folders given: give them all".to_owned())
        } else {
            Ok(None)
        };
    };
    let language = match path[class.len()..].strip_prefix('_') {
        None => None,
        Some(locale) => Some(names::language(locale).ok_or(format!(
            "`_{locale}` is no language alone: Bails has no texts of a style or a variation, so give those that differ \
             keys of their own"
        ))?),
    };
    let owner = match classes.application(class) {
        Some(extends) if !templates.contains_key(class) => Owner::Application(usize::MAX - extends),
        _ => Owner::Class(class.to_owned()),
    };
    Ok(Some((owner, language)))
}

/// The names of the texts of the classes at `paths`, those of their templates, each with what to say about it.
fn bundles(paths: &BTreeSet<&str>, templates: &BTreeMap<String, String>) -> BTreeMap<String, (String, Option<String>)> {
    let stem = |file: &str| split(file).1.trim_end_matches(".html").to_owned();
    let mut names = BTreeMap::new();
    let mut taken: BTreeMap<String, &str> = BTreeMap::new();
    // Those of a template first, as Bails finds them by its name.
    for path in paths {
        let Some(file) = templates.get(*path) else { continue };
        let name = stem(file);
        let (name, note) = match taken.get(&name) {
            None => (name, None),
            Some(first) => {
                let new = free(path, &name, &taken);
                let note = format!(
                    "Bails finds texts by the name of the template's file alone, and `{file}` and `{}` have one name: \
                     these are in `{new}.ftl`, so rename the first to `{}{new}.html`",
                    templates[*first],
                    split(file).0
                );
                (new, Some(note))
            }
        };
        taken.insert(name.clone(), path);
        names.insert((*path).to_owned(), (name, note));
    }
    let used: BTreeSet<String> = templates.values().map(|file| stem(file)).collect();
    for path in paths {
        if templates.contains_key(*path) {
            continue;
        }
        let long = names::snake(split(path).1);
        let short = names::page(&long).to_owned();
        let is_free = |name: &String| !taken.contains_key(name) && !used.contains(name);
        let name = [short, long.clone()].into_iter().find(is_free);
        let name = name.unwrap_or_else(|| free(path, &long, &taken));
        let note = format!(
            "its class has no template, and Bails finds texts by the template: move those of `{name}.ftl` to the files \
             of the templates that show them, or to the application's"
        );
        taken.insert(name.clone(), path);
        names.insert((*path).to_owned(), (name, Some(note)));
    }
    names
}

/// `name` with the folders of `path` before it, as many as it takes for a name that is not `taken`.
fn free(path: &str, name: &str, taken: &BTreeMap<String, &str>) -> String {
    let mut name = name.to_owned();
    for folder in split(path).0.split_terminator('/').rev() {
        name = format!("{}_{name}", names::snake(folder));
        if !taken.contains_key(&name) {
            return name;
        }
    }
    let numbered = (2..).map(|number| format!("{name}_{number}"));
    let mut numbered = numbered.skip_while(|name| taken.contains_key(name));
    numbered.next().unwrap_or(name)
}

/// The languages of `files` with a region, `pt-BR`, each with the one without it when it is there too.
fn regions<'f>(files: impl Iterator<Item = &'f String>) -> BTreeMap<String, String> {
    let languages = files.filter_map(|file| file.split(['/', '.']).next());
    let languages: BTreeSet<&str> = languages.collect();
    let wide = languages.iter().filter_map(|language| {
        let (wide, _) = language.rsplit_once('-')?;
        languages
            .contains(wide)
            .then(|| ((*language).to_owned(), wide.to_owned()))
    });
    wide.collect()
}

/// A text of a file of Fluent's that is written.
struct Written<'s> {
    file: &'s Path,
    entry: &'s Entry,
    pattern: String,
}

/// The file `to` with the texts of `sources`, the first of which wins.
fn file(to: &str, sources: &[(Found, Vec<Item>)]) -> File {
    let mut ftl = String::new();
    let mut notes: Vec<(PathBuf, Note)> = Vec::new();
    let mut written: BTreeMap<String, Written> = BTreeMap::new();
    for (found, items) in sources {
        let told = |entry: &Entry, message: String| {
            let (line, column) = entry.place;
            (found.file.clone(), Note { line, column, message })
        };
        if !ftl.is_empty() && !ftl.ends_with("\n\n") {
            ftl.push('\n');
        }
        let entries = items.iter().filter_map(|item| match item {
            Item::Entry(entry) => Some(entry),
            _ => None,
        });
        // Java keeps the last of a key's.
        let last: BTreeMap<&str, &Entry> = entries.map(|entry| (entry.key.as_str(), entry)).collect();
        for item in items {
            let entry = match item {
                Item::Blank => {
                    if !ftl.is_empty() && !ftl.ends_with("\n\n") {
                        ftl.push('\n');
                    }
                    continue;
                }
                Item::Comment(comment) if comment.is_empty() => {
                    ftl.push_str("#\n");
                    continue;
                }
                Item::Comment(comment) => {
                    ftl.push_str(&format!("# {comment}\n"));
                    continue;
                }
                Item::Entry(entry) => entry,
            };
            let last = last[entry.key.as_str()];
            if last.place != entry.place {
                let message = format!(
                    "`{}` is in line {} again, which Java takes: only that is written",
                    entry.key, last.place.0
                );
                notes.push(told(entry, message));
                continue;
            }
            if entry.key.is_empty() {
                notes.push(told(entry, "a text without a key: it is left out".to_owned()));
                continue;
            }
            let key = names::key(&entry.key);
            if entry.key.chars().any(|c| c.is_alphanumeric() && !c.is_ascii()) {
                let message = format!(
                    "`{}` is `{key}`: a key has the letters and digits of ASCII alone, so give it a name, here, in the \
                     template and in the code",
                    entry.key
                );
                notes.push(told(entry, message));
            }
            let (pattern, left) = fluent::pattern(entry);
            match written.entry(key) {
                Slot::Occupied(first) => {
                    let (key, first) = (first.key(), first.get());
                    // The same text again changes nothing, nor does the one Wicket finds only after it.
                    let same = first.pattern == pattern;
                    if same && first.entry.key == entry.key {
                        continue;
                    }
                    let place = if first.file == found.file {
                        format!("line {}", first.entry.place.0)
                    } else {
                        format!("{}:{}", first.file.display(), first.entry.place.0)
                    };
                    let what = if same { "the same text" } else { "another text" };
                    let message = if first.entry.key == entry.key {
                        format!("`{key}` is {what} in {place}: only that is written")
                    } else {
                        format!(
                            "`{}` is `{key}` in Bails, and so is `{}` of {place}, {what}: only that is written",
                            entry.key, first.entry.key
                        )
                    };
                    notes.push(told(entry, message));
                }
                Slot::Vacant(slot) => {
                    ftl.push_str(&format!("{} ={pattern}\n", slot.key()));
                    if !matches!(found.owner, Owner::Class(_))
                        && let Some((path, own)) = names::own(&entry.key)
                        && !path.is_empty()
                    {
                        let message = format!(
                            "the application's texts are looked up without the component's path: put `{}` in the file of \
                             the template that has `{path}`, or write `{}` for all",
                            slot.key(),
                            own.bails
                        );
                        notes.push(told(entry, message));
                    }
                    slot.insert(Written {
                        file: &found.file,
                        entry,
                        pattern,
                    });
                    notes.extend(left.into_iter().map(|note| (found.file.clone(), note)));
                }
            }
        }
    }
    let ftl = format!("{}\n", ftl.trim_end_matches('\n'));
    File {
        to: to.to_owned(),
        refused: fluent::refused(&ftl),
        ftl,
        count: written.len(),
        notes,
    }
}

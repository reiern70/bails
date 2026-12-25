//! The skeletons of pages and panels (#35): from each template and its Java class, the Rust that `#[template]` needs, with
//! a component for each id by what the class creates for it, and a `todo!()` in the place of what a method does.
//!
//! The template says which components there are, and the class what each one is. One the class does not tell stays
//! hidden behind a `todo!()`, so that the page says so when it is shown, and is a note besides.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use bails_template::layouts::{self, Read};
use bails_template::template::{Comments, Settings, Slot, Whitespace, slots};

use crate::files::{self, split, start};
use crate::kinds::{self, Known, Role};
use crate::syntax::{self, Creation, Method, Name, Owner, Parent, Place};
use crate::templates::{self, Sources, base, has_class};
use crate::{Note, names, rust};

/// The annotations of a class that a page of Bails needs nothing for.
const HARMLESS: &[&str] = &[
    "Deprecated",
    "FunctionalInterface",
    "StatelessComponent",
    "SuppressWarnings",
];

/// The most ids a template has that a skeleton is written for.
const MAX_IDS: usize = 1000;

/// The most classes that one extends, each the next, that are looked at.
const MAX_LINE: usize = 100;

/// The most reasons that are told of one component, or of a page, to be hidden or closed.
const MAX_REASONS: usize = 20;

/// Adds `said` to `reasons`, once.
fn tell(reasons: &mut Vec<String>, said: String) {
    if reasons.len() < MAX_REASONS && !reasons.contains(&said) {
        reasons.push(said);
    } else if reasons.len() == MAX_REASONS {
        reasons.push("and others, more than are named here".to_owned());
    }
}

/// The skeletons of an application.
#[derive(Debug, Default)]
pub struct Pages {
    /// The files to write, in the order of their names.
    pub files: Vec<File>,
    /// The templates without a skeleton, or their classes, with why.
    pub failed: Vec<(PathBuf, Note)>,
    /// What is left to do about files without a skeleton of their own.
    pub notes: Vec<(PathBuf, Note)>,
    /// The modules to declare where the folder written into is one.
    pub modules: Vec<String>,
    /// How many of their templates are not in the folder written into, where `#[template]` reads them.
    pub without_template: usize,
}

/// A file of Rust.
#[derive(Debug)]
pub struct File {
    /// The file it is written to, in the folder of the new files, with `/` between its parts: `orders/order.rs`.
    pub to: String,
    /// What it holds.
    pub rust: String,
    /// What a person has to look at, each in the file it is about.
    pub notes: Vec<(PathBuf, Note)>,
    /// How many `todo!()` it holds.
    pub todos: usize,
}

/// What is written for a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// A page.
    Page,
    /// A function for a layout's components.
    Layout,
    /// A function for a panel.
    Panel,
}

/// What a template's file of Rust holds.
#[derive(Debug)]
pub(crate) struct Plan {
    pub part: Part,
    /// The name of the class, for people.
    pub class: String,
    /// The Java file, in its folder of sources.
    pub java: String,
    /// The template's file, without its folder.
    pub template: String,
    /// The folders of the module, and its name.
    pub module: Vec<String>,
    /// The name of the page's type, or of the function.
    pub name: String,
    /// What the names of its other types start with.
    pub stem: String,
    pub nodes: Vec<Node>,
    /// The template of the layout it extends, when that has components.
    pub layout: Option<String>,
    /// The fields of its state, each with its type.
    pub state: Vec<(String, String)>,
    /// Whether it keeps something in the state, or what it uses does.
    pub has_state: bool,
    pub params: Vec<Param>,
    /// Whether it loads data for each request.
    pub loads: bool,
    /// The components that show it, those of the panels it uses too.
    pub shows: Vec<String>,
    /// The constants for the handles of its components.
    pub handles: Vec<String>,
    /// What `init` is to do; none when it has nothing to.
    pub init: Option<String>,
    /// What `access` is to say, of a class that says who may open the page.
    pub access: Vec<String>,
    /// Where Wicket has the page, and Bails.
    pub mounts: Vec<(String, String)>,
    /// What else is to do.
    pub todos: Vec<String>,
}

/// A parameter of a page.
#[derive(Debug)]
pub(crate) struct Param {
    pub name: String,
    pub field: String,
    pub kind: String,
}

/// The component of an id.
#[derive(Debug)]
pub(crate) struct Node {
    pub id: String,
    pub what: What,
    pub children: Vec<Node>,
    pub required: bool,
    /// Whether the button leaves the input of its form alone.
    pub skips_validation: bool,
    /// What `visible_when` is to say, and `enabled_when`.
    pub visible: Vec<String>,
    pub enabled: Vec<String>,
    /// Whether what `visible` says asks the user or their session, and what `enabled` does.
    pub user_sees: bool,
    pub user_enables: bool,
    /// The constant of its handle, when a handler may render it again.
    pub handle: Option<String>,
    /// Whether it keeps its place while it is hidden.
    pub has_placeholder: bool,
    /// What is left to do by hand.
    pub todos: Vec<String>,
}

/// What a component is; each text is what a `todo!()` says.
#[derive(Debug)]
pub(crate) enum What {
    Label {
        shows: Shows,
        lines: bool,
        links: bool,
    },
    Link(String),
    Button {
        /// Without it, the button submits its form and does no more.
        submit: Option<String>,
        error: Option<String>,
    },
    PageLink {
        /// The template of the page.
        to: String,
        params: String,
    },
    Container,
    Form {
        submit: Option<String>,
        error: Option<String>,
    },
    Field {
        bails: &'static str,
        /// The field of the state.
        field: String,
        /// The type of the choices, and what they are.
        choices: Option<(String, String)>,
        update: Option<String>,
    },
    List(String),
    Feedback,
    /// Another template's, with the field of the state it has when it needs one.
    Part {
        of: String,
        field: String,
    },
    /// One that says when it is shown that it is not written.
    Unknown(String),
}

/// What a label shows.
#[derive(Debug)]
pub(crate) enum Shows {
    Text(String),
    Key(String),
    Todo(String),
}

/// A class of the application: its file, and which of the file's.
type Class<'j> = (&'j str, usize);

/// The names in a class that give what the state of a page does not have.
struct Given<'j> {
    /// Those that give something of a service, of the application or of the session.
    service: HashSet<Name<'j>>,
    /// Those of them that give something of the user or their session.
    user: HashSet<Name<'j>>,
}

/// `names`, and those that use one of them, by the names that use each.
fn reached<'j>(
    names: impl IntoIterator<Item = Name<'j>>,
    users: &HashMap<Name<'j>, Vec<Name<'j>>>,
) -> HashSet<Name<'j>> {
    let mut left: Vec<Name<'j>> = names.into_iter().collect();
    let mut found = HashSet::new();
    while let Some(name) = left.pop() {
        if found.insert(name) {
            left.extend(users.get(&name).into_iter().flatten());
        }
    }
    found
}

/// A Java file.
struct Java {
    file: PathBuf,
    read: Result<syntax::File, Note>,
}

/// The Java classes of the application.
struct Classes {
    files: BTreeMap<String, Java>,
}

impl Classes {
    fn read(&self, class: Class<'_>) -> &syntax::File {
        match &self.files[class.0].read {
            Ok(file) => file,
            Err(_) => unreachable!("a class is of a file that was read"),
        }
    }

    fn get(&self, path: &str, name: &str) -> Option<Class<'_>> {
        let (path, java) = self.files.get_key_value(path)?;
        Some((path, java.read.as_ref().ok()?.class(name)?))
    }

    /// The class of the application that `name` is in the file of `class`.
    fn find<'j>(&'j self, class: Class<'j>, name: &str) -> Option<Class<'j>> {
        let file = self.read(class);
        let simple = syntax::last(name);
        if let Some(near) = file.class(simple) {
            return Some((class.0, near));
        }
        let (folder, _) = split(class.0);
        let outer = name
            .split('.')
            .find(|part| part.starts_with(char::is_uppercase))
            .unwrap_or(simple);
        let of = |path: &str| self.get(path, simple);
        if name.contains('.') && !name.starts_with(outer) {
            return of(&name[..name.find(outer)? + outer.len()].replace('.', "/"));
        }
        let ends = |import: &str| import.strip_suffix(outer).is_some_and(|before| before.ends_with('.'));
        if let Some(import) = file.imports.iter().find(|import| ends(import)) {
            // An inner class is imported with the one around it.
            let path = import.replace('.', "/");
            return of(&path).or_else(|| of(path.rsplit_once('/')?.0));
        }
        of(&format!("{folder}{outer}")).or_else(|| {
            let all = file.imports.iter().filter_map(|import| import.strip_suffix(".*"));
            all.into_iter()
                .find_map(|package| of(&format!("{}/{outer}", package.replace('.', "/"))))
        })
    }

    /// `class` and the classes it extends, the closest first, and the first one that is not the application's.
    fn line<'j>(&'j self, class: Class<'j>) -> (Vec<Class<'j>>, Option<&'j str>) {
        let mut line = vec![class];
        loop {
            let last = line[line.len() - 1];
            let Some(parent) = self.read(last).classes[last.1].extends.as_deref() else {
                return (line, None);
            };
            match self.find(last, parent) {
                Some(found) if line.len() < MAX_LINE && !line.contains(&found) => line.push(found),
                Some(_) => return (line, None),
                None => return (line, Some(syntax::last(parent))),
            }
        }
    }

    /// Whether `annotation`, on something of `class`, says who may see or do it, by its name or by its own annotations.
    fn restricts<'j>(&'j self, class: Class<'j>, annotation: &str) -> bool {
        kinds::restricts(annotation)
            || self.find(class, annotation).is_some_and(|own| {
                let own = &self.read(own).classes[own.1].annotations;
                own.iter().any(|(name, _)| kinds::restricts(name))
            })
    }

    /// The annotations of the package of `class`, and their file.
    fn package(&self, class: Class<'_>) -> Option<(&Java, &[(String, Place)])> {
        let java = self.files.get(&format!("{}package-info", split(class.0).0))?;
        Some((java, &java.read.as_ref().ok()?.package))
    }

    /// The annotations of the packages of `line` that restrict what is in them.
    fn packages(&self, line: &[Class<'_>]) -> Vec<String> {
        let mut said = Vec::new();
        for class in line {
            let Some((_, annotations)) = self.package(*class) else {
                continue;
            };
            for (name, place) in annotations.iter().filter(|(name, _)| self.restricts(*class, name)) {
                let class = &self.read(*class).classes[class.1].name;
                tell(
                    &mut said,
                    format!(
                        "package-info.java:{}: `@{name}` of the package of `{class}`",
                        place.line
                    ),
                );
            }
        }
        said
    }

    /// What the names in `class`, and in the classes it extends, give.
    fn given<'j>(&'j self, class: Class<'j>) -> Given<'j> {
        let mut users: HashMap<Name<'j>, Vec<Name<'j>>> = HashMap::new();
        let mut services = vec![Name::Service, Name::User];
        let mut files = BTreeSet::new();
        for class in self.line(class).0 {
            if !files.insert(class.0) {
                continue;
            }
            let file = self.read(class);
            let given = file.fields.iter().filter(|field| field.is_service);
            services.extend(given.map(|field| Name::Variable(&field.name)));
            let mut made = HashSet::new();
            for (user, used) in file.uses() {
                users.entry(used).or_default().push(user);
                // A model or a provider of the application's own.
                if let Name::Method(name) = used
                    && name.starts_with(char::is_uppercase)
                    && made.insert(name)
                    && self.find(class, name).is_some_and(|own| self.read(own).loads)
                {
                    services.push(used);
                }
            }
        }
        Given {
            service: reached(services, &users),
            user: reached([Name::User], &users),
        }
    }

    /// The file of `class` and the line of `place`, as a `todo!()` names it.
    fn at(&self, class: Class<'_>, place: Place) -> String {
        format!("{}.java:{}", split(class.0).1, place.line)
    }
}

/// Where the components of the ids of a level are created: in a class, for its own object or for what one of its
/// creations makes.
type Origin<'j> = (Class<'j>, Parent);

/// Writes the skeletons of the pages and the panels in `folders`, whose templates are those of the folder `out` where
/// they are already there, as a person may have changed them.
///
/// # Errors
///
/// When a folder cannot be read, or two templates have one name.
pub fn convert(folders: &[PathBuf], out: Option<&Path>) -> Result<Pages, String> {
    let sources = Sources::read(folders, &mut |_, _| Ok(()))?;
    let converted = templates::converted(&sources)?;
    let files = sources.files()?;
    let mut pages = Pages::default();
    pages.failed.extend(converted.failed);

    // The templates by their files, as they are in `out`, or as they are converted.
    let mut html: BTreeMap<String, String> = BTreeMap::new();
    for template in converted.templates {
        html.insert(template.to, template.html);
    }
    let mut there = BTreeSet::new();
    for file in files.values() {
        if let Some(holds) = out.and_then(|out| fs::read_to_string(out.join(file)).ok()) {
            html.insert(file.clone(), holds);
            there.insert(file.clone());
        }
    }

    let java = sources.java.iter();
    let java = java.map(|(path, (file, source))| {
        let read = syntax::File::read(source);
        (
            path.clone(),
            Java {
                file: file.clone(),
                read,
            },
        )
    });
    let classes = Classes { files: java.collect() };
    let mut finder = Finder {
        classes: &classes,
        files: &files,
        templates: HashMap::new(),
        roles: BTreeMap::new(),
        mounts: HashMap::new(),
        out,
    };
    for (path, page) in &sources.pages {
        if base(path, |path| sources.pages.contains_key(path)).is_some() || !html.contains_key(&files[path]) {
            continue;
        }
        if let Err((file, note)) = finder.template(path, &page.file, has_class(&sources.classes, path)) {
            pages.failed.push((file, note));
        }
    }
    finder.find_mounts();

    for java in classes.files.values() {
        match &java.read {
            Err(note) if !pages.failed.iter().any(|(file, _)| *file == java.file) => {
                let message = format!("{}: what it says, of rights too, is in no skeleton", note.message);
                pages.notes.push((
                    java.file.clone(),
                    Note {
                        message,
                        ..note.clone()
                    },
                ));
            }
            Ok(syntax::File {
                strategy: Some((name, place)),
                ..
            }) => {
                let message = format!(
                    "`{name}`: the rights it gives are in no skeleton: write them into the `access` of the pages and the \
                     `visible_when` and `enabled_when` of the components"
                );
                pages.notes.push((java.file.clone(), place.note(message)));
            }
            _ => {}
        }
    }

    let mut plans = BTreeMap::new();
    let mut notes = BTreeMap::new();
    for (path, (class, role)) in &finder.roles {
        let mut planner = Planner {
            finder: &finder,
            class: *class,
            template: finder.shown(&files[*path]),
            notes: Vec::new(),
            state: Vec::new(),
            taken: BTreeSet::new(),
            given: HashMap::new(),
            shows: Vec::new(),
            handles: Vec::new(),
        };
        match planner.plan(path, *role, &html) {
            Ok(plan) => {
                notes.insert((*path).to_owned(), planner.notes);
                plans.insert((*path).to_owned(), plan);
            }
            Err(note) => pages.failed.push((planner.template, note)),
        }
    }
    // A layout without components needs no struct.
    plans.retain(|_, plan| plan.part != Part::Layout || !plan.nodes.is_empty() || plan.layout.is_some());
    pages.failed.extend(drop_without_layout(&mut plans, &finder));
    hide_without_plan(&mut plans, &mut notes, &finder);
    cut_circles(&mut plans, &mut notes, &finder);
    find_state(&mut plans);
    find_loads(&mut plans, &mut notes, &finder);
    name_modules(&mut plans, &files);

    let mut folders: BTreeMap<Vec<String>, BTreeSet<(String, bool)>> = BTreeMap::new();
    for (path, plan) in &plans {
        let (rust, todos) = rust::write(plan, &plans);
        let (folder, _) = split(&files[path]);
        let (name, _) = plan.module.split_last().expect("a module has a name");
        pages.files.push(File {
            to: format!("{folder}{name}.rs"),
            rust,
            notes: notes.remove(path).unwrap_or_default(),
            todos,
        });
        pages.without_template += usize::from(!there.contains(&files[path]));
        for depth in 0..plan.module.len() {
            let modules = folders.entry(plan.module[..depth].to_vec()).or_default();
            modules.insert((plan.module[depth].clone(), depth + 1 < plan.module.len()));
        }
    }
    for (folder, modules) in folders {
        let declared = modules
            .iter()
            .map(|(name, is_folder)| rust::declaration(name, *is_folder));
        if folder.is_empty() {
            pages.modules = declared.collect();
            continue;
        }
        let rust = declared.map(|declared| declared + "\n");
        pages.files.push(File {
            to: format!("{}/mod.rs", folder.join("/")),
            rust: rust.collect(),
            notes: Vec::new(),
            todos: 0,
        });
    }
    // Those of layouts without components, which have no file.
    pages.notes.extend(notes.into_values().flatten());
    pages.files.sort_by(|a, b| a.to.cmp(&b.to));
    Ok(pages)
}

impl Pages {
    /// Writes the files into the folder `out`, or nothing if one of them is there.
    ///
    /// # Errors
    ///
    /// When a file is there, or cannot be written.
    pub fn save(&self, out: &Path) -> Result<(), String> {
        let files = self.files.iter();
        files::save(out, files.map(|file| (file.to.as_str(), file.rust.as_str())))
    }
}

/// Why a component has no creation, with the place in Java that says so, if one does.
type Missing<'j> = (Option<(Class<'j>, Place)>, String);

/// Finds the classes of the templates.
struct Finder<'j> {
    classes: &'j Classes,
    files: &'j BTreeMap<String, String>,
    /// The template of each class that has one.
    templates: HashMap<Class<'j>, &'j str>,
    /// The class of each template to write, and what it is.
    roles: BTreeMap<&'j str, (Class<'j>, Role)>,
    mounts: HashMap<Class<'j>, Vec<(String, String)>>,
    out: Option<&'j Path>,
}

impl<'j> Finder<'j> {
    /// Finds the class of the template at `path`, read from `file`, and what it is.
    fn template(&mut self, path: &str, file: &Path, has_class: bool) -> Result<(), (PathBuf, Note)> {
        let here = |message: String| (file.to_owned(), start(message));
        if !has_class {
            return Err(here(
                "it has no Java class, which says what its components are".to_owned(),
            ));
        }
        let (path, _) = self.files.get_key_value(path).expect("each template has its file");
        let (folder, name) = split(path);
        let outer = name.split('$').next().unwrap_or(name);
        // `Shop$Row` has a file of its own when it is no inner class.
        let java = [path.clone(), format!("{folder}{outer}")];
        let java = java.iter().find_map(|path| self.classes.files.get_key_value(path));
        let (java, holds) = java.ok_or_else(|| here("its Java class was not found".to_owned()))?;
        let read = holds.read.as_ref().map_err(|note| (holds.file.clone(), note.clone()))?;
        let simple = name.rsplit('$').next().unwrap_or(name);
        let class = read.class(simple).map(|class| (java.as_str(), class));
        let class = class.ok_or_else(|| {
            let message = format!("it has no class `{simple}`, whose template is {}", file.display());
            (holds.file.clone(), start(message))
        })?;
        self.templates.insert(class, path);
        let place = self.classes.read(class).classes[class.1].place;
        let Some(first) = self.classes.line(class).1 else {
            let message = "what it is, a page or a panel, is not known, as it extends no class outside these folders";
            return Err((holds.file.clone(), place.note(message)));
        };
        let role = kinds::role(first).ok_or_else(|| {
            let message = format!("it extends `{first}`, which is neither a page nor a panel: write it by hand");
            (holds.file.clone(), place.note(message))
        })?;
        self.roles.insert(path, (class, role));
        Ok(())
    }

    /// Finds where the application mounts its pages.
    fn find_mounts(&mut self) {
        for (path, java) in &self.classes.files {
            let Ok(file) = &java.read else { continue };
            if file.classes.is_empty() {
                continue;
            }
            for (mounted, page) in file.mounts() {
                if let Some(class) = self.classes.find((path, 0), &page) {
                    let at = bails_path(&mounted);
                    self.mounts.entry(class).or_default().push((mounted, at));
                }
            }
        }
    }

    /// The template `file` as notes name it.
    fn shown(&self, file: &str) -> PathBuf {
        self.out.map_or_else(|| PathBuf::from(file), |out| out.join(file))
    }

    fn file(&self, class: Class<'_>) -> PathBuf {
        self.classes.files[class.0].file.clone()
    }
}

/// The path of Bails for Wicket's `path`: `/ticket/${id}` is `/ticket/{id}`, and `#{tab}` `{tab?}`.
fn bails_path(path: &str) -> String {
    let mut out = String::new();
    let trimmed = path.trim_matches('/');
    for segment in trimmed.split('/') {
        out.push('/');
        if let Some(name) = segment.strip_prefix("${").and_then(|rest| rest.strip_suffix('}')) {
            out.push_str(&format!("{{{name}}}"));
        } else if let Some(name) = segment.strip_prefix("#{").and_then(|rest| rest.strip_suffix('}')) {
            out.push_str(&format!("{{{name}?}}"));
        } else {
            out.push_str(segment);
        }
    }
    out
}

/// Plans what is written for a template.
struct Planner<'f, 'j> {
    finder: &'f Finder<'j>,
    class: Class<'j>,
    /// The template, as notes name it.
    template: PathBuf,
    notes: Vec<(PathBuf, Note)>,
    state: Vec<(String, String)>,
    /// The names of the fields of the state, those of the parts that may need one too.
    taken: BTreeSet<String>,
    /// What the names in the classes give.
    given: HashMap<Class<'j>, Given<'j>>,
    /// The components that show what a service gives.
    shows: Vec<String>,
    handles: Vec<String>,
}

impl<'j> Planner<'_, 'j> {
    fn plan(&mut self, path: &str, role: Role, html: &BTreeMap<String, String>) -> Result<Plan, Note> {
        let classes = self.finder.classes;
        let to = &self.finder.files[path];
        let (template, extends) = self.read(to, html)?;
        if template.border {
            return Err(start("a border has no skeleton yet: write it with `Border`".to_owned()));
        }
        let own: Vec<&Slot> = slots(&template.root.body);
        if count(&own) > MAX_IDS {
            return Err(start(format!(
                "it has more than {MAX_IDS} ids, too many for a skeleton"
            )));
        }
        check_fields(&own, extends.is_some())?;
        for fragment in &template.fragments {
            let place = Place {
                line: fragment.root.line,
                column: fragment.root.column,
            };
            let message = format!(
                "the components of the fragment `{}` are left out: write its struct where the code shows it",
                fragment.name
            );
            self.notes.push((self.template.clone(), place.note(message)));
        }
        let class = self.class;
        let java = classes.read(class);
        let name = java.classes[class.1].name.as_str();
        if let (_, Some(first)) = classes.line(class)
            && !kinds::is_base(first)
        {
            let message = format!(
                "it extends `{first}`, which is not in these folders: what that does, of rights too, is not in the skeleton"
            );
            self.note(class, java.classes[class.1].place, message);
        }
        let part = match role {
            _ if template.child.is_some() => Part::Layout,
            Role::Page => Part::Page,
            Role::Panel => Part::Panel,
        };
        let (line, _) = classes.line(class);
        // The classes whose components this template has: those without a template of their own.
        let has_template = |class: &Class<'j>| self.finder.templates.contains_key(class);
        let without = line[1..].iter().position(has_template).map_or(line.len(), |at| at + 1);
        let mut todos = Vec::new();
        let mounts = self.finder.mounts.get(&class).cloned().unwrap_or_default();
        if part == Part::Layout && role == Role::Page && !mounts.is_empty() {
            let place = java.classes[class.1].place;
            self.note(class, place, "it is a page and the layout of others: here it is their layout alone, so give the page a template that extends it");
        }
        if extends.is_some() || part != Part::Layout {
            self.taken.insert("layout".to_owned());
        }
        let nodes = {
            let origins: Vec<Origin<'j>> = line[..without].iter().map(|class| (*class, Parent::Root)).collect();
            self.level(&own, &origins, false, "")
        };
        if role == Role::Panel {
            self.arguments(class, &mut todos);
        }
        self.java_fields(&line[..without], &mut todos);
        self.overridden(&line[..without], part, &mut todos);
        let params = if part == Part::Page {
            self.params(&line, &mounts)
        } else {
            Vec::new()
        };
        let init = self.init(&line, part, !params.is_empty(), &mut todos);
        let access = self.access(&line, part, &mut todos);
        let layout = extends.map(|extends| {
            let mut files = self.finder.files.iter();
            files
                .find(|(_, file)| **file == extends)
                .map(|(path, _)| path.clone())
                .unwrap_or(extends)
        });
        let camel = rust::type_name(name);
        let stem = match part {
            Part::Page | Part::Layout => camel.strip_suffix("Page").filter(|stem| !stem.is_empty()),
            Part::Panel => None,
        };
        let stem = stem.unwrap_or(&camel).to_owned();
        Ok(Plan {
            part,
            class: name.to_owned(),
            java: format!("{}.java", class.0),
            template: split(to).1.to_owned(),
            module: Vec::new(),
            name: match part {
                Part::Page if rust::is_taken(&camel) => format!("{camel}Page"),
                Part::Page => camel,
                Part::Layout | Part::Panel => names::snake(name).trim_matches('_').to_owned(),
            },
            stem,
            nodes,
            layout,
            state: std::mem::take(&mut self.state),
            has_state: false,
            params,
            loads: line[..without].iter().any(|class| classes.read(*class).loads),
            shows: std::mem::take(&mut self.shows),
            handles: std::mem::take(&mut self.handles),
            init,
            access,
            mounts,
            todos,
        })
    }

    /// Reads the template `to`, and checks it with its layouts as `#[template]` does; gives the file of its layout too,
    /// when its layouts have components.
    fn read(
        &self,
        to: &str,
        html: &BTreeMap<String, String>,
    ) -> Result<(bails_template::template::Template, Option<String>), Note> {
        let folder = self.finder.out.unwrap_or(Path::new(""));
        let settings = Settings {
            whitespace: Whitespace::Compress,
            comments: Comments::Keep,
        };
        let holds = |file: &str| {
            let holds = html.get(file).cloned();
            holds.or_else(|| fs::read_to_string(folder.join(file)).ok())
        };
        let source = holds(to).ok_or_else(|| start("it cannot be read".to_owned()))?;
        let read = |file: &str, source: String| match templates::refused(&source, file) {
            Some(note) => Err(note),
            None => Read::new(folder.join(file), file.to_owned(), source, settings).map_err(start),
        };
        let mut chain = vec![read(to, source.clone())?];
        let mut layout = None;
        while let Some((path, offset)) = chain[chain.len() - 1].template.layout.clone() {
            let current = &chain[chain.len() - 1];
            let file = layouts::next_to(&current.label, &path);
            let refused = |message: String| start(current.error(offset, message));
            if chain.iter().any(|read| read.label == file) {
                return Err(refused("the layouts extend each other in a circle".to_owned()));
            }
            let source = holds(&file).ok_or_else(|| refused(format!("its layout `{file}` was not found")))?;
            let next = read(&file, source).map_err(|note| refused(format!("its layout `{file}`: {}", note.message)))?;
            if next.template.child.is_none() {
                return Err(refused(format!("its layout `{file}` holds no <bails:child/>")));
            }
            layout.get_or_insert(file);
            chain.push(next);
        }
        let merged = layouts::merge(chain).map_err(start)?;
        let layout = layout.filter(|_| merged.layouts_have_ids);
        let template = bails_template::template::read(&source, to).map_err(|e| start(e.message))?;
        Ok((template, layout))
    }

    /// Notes `message` about `place` of the file of `class`.
    fn note(&mut self, class: Class<'j>, place: Place, message: impl Into<String>) {
        let file = self.finder.file(class);
        self.notes.push((file, place.note(message)));
    }

    /// Notes what is to do at `place`, and says it in the code too.
    fn todo(&mut self, class: Class<'j>, place: Place, message: String, todos: &mut Vec<String>) {
        todos.push(format!("{}: {message}", self.finder.classes.at(class, place)));
        self.note(class, place, message);
    }

    /// The components of `slots`, which `origins` create.
    fn level(&mut self, slots: &[&Slot], origins: &[Origin<'j>], in_row: bool, path: &str) -> Vec<Node> {
        let nodes = slots.iter().map(|slot| {
            let path = if path.is_empty() {
                slot.id.clone()
            } else {
                format!("{path}-{}", slot.id)
            };
            self.node(slot, origins, in_row, &path)
        });
        nodes.collect()
    }

    /// The creation of the component `id` in `origins`, or why there is none.
    fn creation(&self, id: &str, origins: &[Origin<'j>]) -> Result<(Class<'j>, usize), Missing<'j>> {
        let classes = self.finder.classes;
        let mut elsewhere = None;
        // Where the class says what each is added to first, and then where it does not.
        for said in [true, false] {
            for (class, parent) in origins {
                let file = classes.read(*class);
                let there = file.created(class.1, id).iter().copied();
                let wanted = if said { *parent } else { Parent::Unknown };
                let found: Vec<usize> = there
                    .clone()
                    .filter(|at| file.creations[*at].parent == wanted)
                    .collect();
                match found[..] {
                    [] => {
                        elsewhere = elsewhere.or(there.map(|at| (*class, file.creations[at].place)).next());
                    }
                    [only] => return Ok((*class, only)),
                    [first, second, ..] => {
                        let (first, second) = (file.creations[first].place, file.creations[second].place);
                        let message = format!("`{id}` is created in line {} too: write the one shown", second.line);
                        return Err((Some((*class, first)), message));
                    }
                }
            }
        }
        let message = match elsewhere {
            Some(_) => format!("`{id}` is added to another component here than the template has it in"),
            None => format!("nothing creates `{id}`, with its id written as a string"),
        };
        Err((elsewhere, message))
    }

    fn node(&mut self, slot: &Slot, origins: &[Origin<'j>], in_row: bool, path: &str) -> Node {
        let classes = self.finder.classes;
        let children = slots(&slot.body);
        let mut node = Node {
            id: slot.id.clone(),
            what: What::Container,
            children: Vec::new(),
            required: false,
            skips_validation: false,
            visible: Vec::new(),
            enabled: Vec::new(),
            user_sees: false,
            user_enables: false,
            handle: None,
            has_placeholder: false,
            todos: Vec::new(),
        };
        let (class, at) = match self.creation(&slot.id, origins) {
            Ok(found) => found,
            Err((place, message)) => {
                let said = match place {
                    Some((class, place)) => {
                        self.note(class, place, message.clone());
                        format!("{}: {message}", classes.at(class, place))
                    }
                    None => {
                        let place = Place {
                            line: slot.line,
                            column: slot.column,
                        };
                        let name = &classes.read(self.class).classes[self.class.1].name;
                        let message = format!("{message}, in `{name}`");
                        self.notes.push((self.template.clone(), place.note(message.clone())));
                        message
                    }
                };
                node.what = What::Unknown(said);
                node.children = self.level(&children, origins, in_row, path);
                return node;
            }
        };
        let file = classes.read(class);
        let creation = &file.creations[at];
        let name = syntax::last(&creation.kind);
        // The application's own classes of it, and what they extend.
        let (line, first) = match classes.find(class, &creation.kind) {
            Some(own) => classes.line(own),
            None => (Vec::new(), Some(name)),
        };
        let of = format!("the {name} `{}`", slot.id);
        let here = classes.at(class, creation.place);
        let part = line.iter().find_map(|class| self.finder.templates.get(class));
        let known = first.and_then(kinds::known);
        let element = slot.element.as_ref();
        let is = |names: &[&str]| {
            element.is_some_and(|element| names.iter().any(|name| element.name.eq_ignore_ascii_case(name)))
        };

        let methods = Methods {
            classes,
            class,
            at,
            line: &line,
        };
        let said = |method: &str| match methods.find(method) {
            Some((class, method)) => format!("{}: {} of {of}", classes.at(class, method.place), method.name),
            None => format!("{here}: {method} of {of}"),
        };
        let has = |method: &str| methods.find(method).is_some().then(|| said(method));

        let unknown = |planner: &mut Self, message: String| {
            planner.note(class, creation.place, message.clone());
            What::Unknown(format!("{here}: {message}"))
        };
        node.what = if let Some(part) = part {
            if !children.is_empty() {
                unknown(
                    self,
                    format!("{of} has a template of its own, and the ids inside its element are of no use"),
                )
            } else {
                What::Part {
                    of: (*part).to_owned(),
                    field: self.fresh(path),
                }
            }
        } else {
            match known {
                None => {
                    let what = kinds::instead(first.unwrap_or(name));
                    let what = what.unwrap_or("what it is in Bails");
                    unknown(self, format!("{of} has no skeleton: write {what}"))
                }
                Some(Known::Label { .. } | Known::Field { .. } | Known::Choice(_) | Known::Feedback)
                    if !children.is_empty() =>
                {
                    unknown(
                        self,
                        format!("{of} holds no components, and its element has ids inside"),
                    )
                }
                Some(Known::Field { .. } | Known::Choice(_)) if in_row => unknown(
                    self,
                    format!("{of} is a field of a row, whose value is found by the key of the row: write its lens"),
                ),
                Some(Known::PageLink) if !is(&["a"]) => unknown(
                    self,
                    format!("{of} needs an <a> in Bails: change the template, or make it a `Link`"),
                ),
                Some(Known::Button) if !is(&["button", "input"]) => unknown(
                    self,
                    format!("{of} needs a <button> or an <input> in Bails: change the template"),
                ),
                Some(Known::Label { lines, links }) => {
                    let own = !line.is_empty();
                    let shows = if let Some(text) = file.text_argument(creation, 1).filter(|_| !own) {
                        Shows::Text(text.to_owned())
                    } else if let Some(key) = file.key_argument(creation, 1).filter(|_| !own) {
                        Shows::Key(names::key(key))
                    } else {
                        Shows::Todo(format!("{here}: the text of {of}{}", methods.around(creation)))
                    };
                    What::Label { shows, lines, links }
                }
                Some(Known::Link) => What::Link(said("onClick")),
                Some(Known::Button) => What::Button {
                    submit: has("onSubmit"),
                    error: has("onError"),
                },
                Some(Known::PageLink) => match self.linked(class, creation) {
                    Ok(to) => What::PageLink {
                        to,
                        params: format!("{here}: the parameters of {of}{}", methods.around(creation)),
                    },
                    Err(why) => unknown(self, format!("{of} {why}")),
                },
                Some(Known::Container) => What::Container,
                Some(Known::Form) => What::Form {
                    submit: has("onSubmit"),
                    error: has("onError"),
                },
                Some(Known::Field { bails, value, required }) => {
                    let mut kind = self.value(class, creation, value, &of, &mut node.todos);
                    if bails == "CheckBox" {
                        "bool".clone_into(&mut kind);
                    }
                    node.required = required;
                    let class_of_wicket = first.unwrap_or(name);
                    if let Some(validator) = kinds::checks(class_of_wicket) {
                        let message =
                            format!("Wicket's `{class_of_wicket}` checks its value: add the validator `{validator}`");
                        self.todo(class, creation.place, message, &mut node.todos);
                    }
                    What::Field {
                        bails,
                        field: self.field(path, &kind),
                        choices: None,
                        update: has("onUpdate").filter(|_| bails == "CheckBox"),
                    }
                }
                Some(Known::Choice(bails)) => {
                    let kind = self.value(class, creation, None, &of, &mut node.todos);
                    // Each choice is a value, and none has its own way.
                    let kind = kind
                        .strip_prefix("Option<")
                        .and_then(|kind| kind.strip_suffix('>'))
                        .unwrap_or(&kind);
                    let kind = kind.to_owned();
                    What::Field {
                        bails,
                        field: self.field(path, &kind),
                        choices: Some((kind, format!("{here}: the choices of {of}"))),
                        update: None,
                    }
                }
                Some(Known::List) => {
                    let message = format!(
                        "{here}: the key of each row of {of}, as the id of its item{}",
                        methods.around(creation)
                    );
                    What::List(message)
                }
                Some(Known::Feedback) => What::Feedback,
            }
        };
        let shows = match &node.what {
            What::Label { .. } | What::PageLink { .. } | What::List(_) | What::Part { .. } | What::Unknown(_) => true,
            What::Field { choices, .. } => choices.is_some(),
            _ => false,
        };
        let has_provider = part.is_none() && first.is_some_and(kinds::has_provider);
        if shows && (has_provider || self.gives(class, &file.names_given(creation)).0) {
            tell(&mut self.shows, format!("{here}: {of}"));
        }
        if part.is_some()
            && let Some(arguments) = file.after_id(creation)
        {
            let message = format!("{of} is given `{arguments}`: what of it does its function take?");
            self.todo(class, creation.place, message, &mut node.todos);
        }
        for (class, method) in methods.all() {
            if !matches!(method.name.as_str(), "isVisible" | "onConfigure" | "isEnabled") {
                continue;
            }
            let (_, asks_user) = self.gives(class, &classes.read(class).names_in(method));
            let gate = if method.name == "isEnabled" {
                node.user_enables |= asks_user;
                &mut node.enabled
            } else {
                node.user_sees |= asks_user;
                &mut node.visible
            };
            tell(
                gate,
                format!("{}: {} of {of}", classes.at(class, method.place), method.name),
            );
        }
        self.calls(class, creation, &mut node);
        for class in &line {
            for call in classes.read(*class).hides(class.1) {
                self.gate(*class, call, &mut node);
            }
            if let Some(placeholder) = classes.read(*class).marks(class.1) {
                self.mark(placeholder, &mut node);
            }
        }
        self.conditions(class, creation, origins, &mut node);
        self.others(&methods, &of, &mut node);

        let mut inner: Vec<Origin<'j>> = vec![(class, Parent::Under(at))];
        if part.is_none() {
            inner.extend(line.iter().map(|class| (*class, Parent::Root)));
        }
        // What a method that makes it adds is known by its id alone, wherever that is.
        inner.extend(
            origins
                .iter()
                .filter(|(origin, _)| *origin != class)
                .map(|(origin, _)| (*origin, Parent::Unknown)),
        );
        let in_row = in_row || matches!(node.what, What::List(_));
        node.children = self.level(&children, &inner, in_row, path);
        node
    }

    /// Whether one of `names`, in `class`, gives something of a service, and of the user.
    fn gives(&mut self, class: Class<'j>, names: &[Name<'j>]) -> (bool, bool) {
        if names.is_empty() {
            return (false, false);
        }
        let classes = self.finder.classes;
        let given = self.given.entry(class).or_insert_with(|| classes.given(class));
        let any = |of: &HashSet<Name<'j>>| names.iter().any(|name| of.contains(name));
        (any(&given.service), any(&given.user))
    }

    /// Gives `node` a handle, and with `placeholder` its place while it is hidden.
    fn mark(&mut self, placeholder: bool, node: &mut Node) {
        node.has_placeholder |= placeholder;
        if node.handle.is_some() {
            return;
        }
        let name = rust::field(&node.id).to_uppercase();
        let mut handle = name.clone();
        let mut more = 1;
        while self.handles.contains(&handle) {
            more += 1;
            handle = format!("{name}_{more}");
        }
        self.handles.push(handle.clone());
        node.handle = Some(handle);
    }

    /// Notes the arguments that the constructor of `class`, a panel, takes besides its id.
    fn arguments(&mut self, class: Class<'j>, todos: &mut Vec<String>) {
        let name = self.name(class);
        let methods = self.finder.classes.read(class).methods.iter();
        let constructors = methods.filter(|method| method.owner == Owner::Class(class.1) && method.name == name);
        // Of several, the others have some of them.
        let Some(most) = constructors.max_by_key(|method| method.params.len()) else {
            return;
        };
        let given = most.params.iter().skip(1);
        let given: Vec<String> = given.map(|(kind, name)| format!("`{kind} {name}`")).collect();
        if !given.is_empty() {
            let given = given.join(", ");
            let message = format!("the constructor of `{name}` takes {given}: what of it does the function take?");
            self.todo(class, most.place, message, todos);
        }
    }

    /// The template of the page that `creation` links to, or why there is none.
    fn linked(&self, class: Class<'j>, creation: &Creation) -> Result<String, String> {
        let classes = self.finder.classes;
        let Some(name) = classes.read(class).class_argument(creation) else {
            return Err("names no page here: write a `PageLink` to it".to_owned());
        };
        let page = classes
            .find(class, &name)
            .and_then(|page| self.finder.templates.get(&page));
        let page = page.filter(|page| {
            self.finder
                .roles
                .get(*page)
                .is_some_and(|(_, role)| *role == Role::Page)
        });
        page.map(|page| (*page).to_owned())
            .ok_or_else(|| format!("links to `{name}`, which has no skeleton: write a `PageLink` to it"))
    }

    /// The type of the values of `creation`, a field, which its class says is `value`.
    fn value(
        &mut self,
        class: Class<'j>,
        creation: &Creation,
        value: Option<&'static str>,
        of: &str,
        todos: &mut Vec<String>,
    ) -> String {
        let file = self.finder.classes.read(class);
        let said = value.map(str::to_owned).or_else(|| creation.arguments.first().cloned());
        let said = said.or_else(|| file.class_argument(creation));
        if let Some(kind) = said.as_deref().and_then(kinds::value) {
            return kind.to_owned();
        }
        let message = match said {
            Some(java) => format!("{of} holds a `{java}`, and here a text: give its field of the state its type"),
            None => {
                format!("{of} does not say the type of its value, here a text: give its field of the state its type")
            }
        };
        self.todo(class, creation.place, message, todos);
        "String".to_owned()
    }

    /// A name for the field of the state of the component at `path`, that of its id if it is free.
    fn fresh(&mut self, path: &str) -> String {
        let parts: Vec<&str> = path.split('-').collect();
        let id = path.rsplit('-').next().unwrap_or(path);
        let mut name = rust::field(id);
        let mut more = 1;
        while self.taken.contains(&name) {
            more += 1;
            name = if more <= parts.len() {
                rust::field(&parts[parts.len() - more..].join("-"))
            } else {
                format!("{}_{}", rust::field(id), more)
            };
        }
        self.taken.insert(name.clone());
        name
    }

    /// The field of the state, of type `kind`, that holds the value of the component at `path`.
    fn field(&mut self, path: &str, kind: &str) -> String {
        let name = self.fresh(path);
        self.state.push((name.clone(), kind.to_owned()));
        name
    }

    /// Reads the calls on `creation`: what they change that Bails has, and the others, to do by hand.
    fn calls(&mut self, class: Class<'j>, creation: &Creation, node: &mut Node) {
        let file = self.finder.classes.read(class);
        let is_field = matches!(node.what, What::Field { .. });
        let is_button = matches!(node.what, What::Button { .. });
        let mut todos = Vec::new();
        for call in &creation.calls {
            let call = &file.calls[*call];
            match call.name.as_str() {
                "setRequired" if is_field && file.is_word(call, "true") => node.required = true,
                "setRequired" if is_field && file.is_word(call, "false") => node.required = false,
                "setDefaultFormProcessing" if is_button && file.is_word(call, "false") => node.skips_validation = true,
                name if syntax::GATES.contains(&name) => {
                    if !file.is_word(call, "true") {
                        self.gate(class, call, node);
                    }
                }
                name if syntax::MARKS.contains(&name) => {
                    if matches!(node.what, What::List(_)) {
                        let message = format!("`{}`: give a `Handle` to what the list is in", file.excerpt(call));
                        self.todo(class, call.place, message, &mut todos);
                    } else if !file.is_word(call, "false") {
                        self.mark(name == syntax::MARKS[1], node);
                    }
                }
                name if syntax::ADDS.contains(&name) => {
                    let held = |var: &str| file.holds_component(class.1, var);
                    if !file.adds_components(call, &held) {
                        self.todo(class, call.place, format!("`{}`", file.excerpt(call)), &mut todos);
                    }
                }
                name if name.starts_with("set") => {
                    self.todo(class, call.place, format!("`{}`", file.excerpt(call)), &mut todos);
                }
                _ => {}
            }
        }
        node.todos.append(&mut todos);
    }

    /// Says that `call`, in `class`, hides or disables the component.
    fn gate(&mut self, class: Class<'j>, call: &syntax::Call, node: &mut Node) {
        let classes = self.finder.classes;
        let said = format!(
            "{}: `{}`",
            classes.at(class, call.place),
            classes.read(class).excerpt(call)
        );
        let (_, asks_user) = self.gives(class, &classes.read(class).names_of(call));
        let gate = if call.name == "setEnabled" {
            node.user_enables |= asks_user;
            &mut node.enabled
        } else {
            node.user_sees |= asks_user;
            &mut node.visible
        };
        tell(gate, said);
    }

    /// Says the conditions that `creation` is made or added under, those of what it is in left out.
    fn conditions(&mut self, class: Class<'j>, creation: &Creation, origins: &[Origin<'j>], node: &mut Node) {
        let classes = self.finder.classes;
        let file = classes.read(class);
        let found = |creation: &Creation| {
            let own = file.conditions(creation).into_iter();
            let mut found: Vec<(Class<'j>, &str, Place)> = own.map(|(word, place)| (class, word, place)).collect();
            // A method of one class may be called by another of its line.
            let mut callers = vec![class];
            callers.extend(
                origins
                    .iter()
                    .map(|(origin, _)| *origin)
                    .filter(|origin| *origin != class),
            );
            for name in file.made_in(creation) {
                for caller in &callers {
                    let called = classes.read(*caller).called(caller.1, name).into_iter();
                    found.extend(called.map(|(word, place)| (*caller, word, place)));
                }
            }
            found
        };
        let around = match creation.parent {
            Parent::Under(parent) => found(&file.creations[parent]),
            Parent::Root | Parent::Unknown => Vec::new(),
        };
        for (class, word, place) in found(creation) {
            if !around.contains(&(class, word, place)) {
                let when = if word == "return" { "after" } else { "under" };
                let at = classes.at(class, place);
                node.user_sees |= self.gives(class, &classes.read(class).names_after(place)).1;
                tell(
                    &mut node.visible,
                    format!("{at}: `{}` is added {when} this `{word}`", node.id),
                );
            }
        }
    }

    /// Notes the annotations of `method` that say who may call it.
    fn restricted(&mut self, class: Class<'j>, method: &Method, todos: &mut Vec<String>) {
        for (annotation, place) in &method.annotations {
            if self.finder.classes.restricts(class, annotation) {
                self.todo(class, *place, format!("`@{annotation}` of {}", method.name), todos);
            }
        }
    }

    /// What the class of a component does that its kind has no place for.
    fn others(&mut self, methods: &Methods<'_, 'j>, of: &str, node: &mut Node) {
        const PLACED: &[&str] = &["isVisible", "isEnabled", "onConfigure", "onInitialize", "populateItem"];
        let classes = self.finder.classes;
        let mut todos = Vec::new();
        for (class, method) in methods.all() {
            let name = method.name.as_str();
            // A panel's own are in its file.
            if matches!(node.what, What::Part { .. }) && matches!(method.owner, Owner::Class(_)) {
                continue;
            }
            self.restricted(class, method, &mut todos);
            if matches!(node.what, What::List(_))
                && let Some(call) = classes.read(class).marks_given(method)
            {
                let message = format!(
                    "`{}` of a row: give a `Handle` to a component in it, or to what the list is in",
                    classes.read(class).excerpt(call)
                );
                self.todo(class, call.place, message, &mut todos);
            }
            let placed = PLACED.contains(&name)
                || match &node.what {
                    What::Link(_) => name == "onClick",
                    What::Button { .. } | What::Form { .. } => matches!(name, "onSubmit" | "onError"),
                    What::Field { update, .. } => update.is_some() && name == "onUpdate",
                    What::Unknown(_) => true,
                    _ => false,
                };
            if method.overrides && !placed {
                self.todo(class, method.place, format!("{name} of {of}"), &mut todos);
            }
        }
        if !matches!(node.what, What::Part { .. }) {
            for class in methods.line {
                self.constructor(*class, &mut todos);
            }
        }
        for class in methods.line {
            for (annotation, place) in &classes.read(*class).classes[class.1].annotations {
                if classes.restricts(*class, annotation) {
                    let said = format!("{}: `@{annotation}` of {of}", classes.at(*class, *place));
                    tell(&mut node.visible, said);
                    node.user_sees = true;
                } else if !HARMLESS.contains(&annotation.as_str()) && !matches!(node.what, What::Part { .. }) {
                    self.todo(*class, *place, format!("`@{annotation}` of {of}"), &mut todos);
                }
            }
        }
        // The page itself is asked for its own package.
        let near = split(self.class.0).0;
        let far: Vec<Class<'j>> = methods
            .line
            .iter()
            .copied()
            .filter(|class| split(class.0).0 != near)
            .collect();
        for said in classes.packages(&far) {
            node.user_sees = true;
            tell(&mut node.visible, said);
        }
        node.todos.append(&mut todos);
    }

    /// Notes what the constructors of `class` do besides making its components.
    fn constructor(&mut self, class: Class<'j>, todos: &mut Vec<String>) {
        if let Some((name, place)) = self.does_more(class) {
            let message = format!(
                "what {name} of `{}` does besides adding its components",
                self.name(class)
            );
            self.todo(class, place, message, todos);
        }
    }

    fn name(&self, class: Class<'j>) -> &'j str {
        &self.finder.classes.read(class).classes[class.1].name
    }

    /// The first thing the constructors of `class`, or its `onInitialize`, do besides making its components, and which
    /// of them it is.
    fn does_more(&self, class: Class<'j>) -> Option<(&'static str, Place)> {
        let file = self.finder.classes.read(class);
        let own = file
            .methods
            .iter()
            .filter(|method| method.owner == Owner::Class(class.1));
        let mut more = own.filter_map(|method| {
            let what = match method.name.as_str() {
                "onInitialize" => "onInitialize",
                name if name == file.classes[class.1].name => "the constructor",
                _ => return None,
            };
            Some((what, method.more?))
        });
        more.next()
    }

    /// Notes the methods that `line`, the classes of the template, override.
    fn overridden(&mut self, line: &[Class<'j>], part: Part, todos: &mut Vec<String>) {
        // Those of a panel are written where it is used.
        let placed: &[&str] = match part {
            Part::Page | Part::Layout => &["onInitialize"],
            Part::Panel => &["onInitialize", "isVisible", "isEnabled", "onConfigure"],
        };
        for class in line {
            for method in &self.finder.classes.read(*class).methods {
                if method.owner != Owner::Class(class.1) {
                    continue;
                }
                // Who may open a page is asked by its `access`.
                if part != Part::Page || method.name != self.name(*class) {
                    self.restricted(*class, method, todos);
                }
                if method.overrides && !placed.contains(&method.name.as_str()) {
                    let message = format!("{} of `{}`", method.name, self.name(*class));
                    self.todo(*class, method.place, message, todos);
                }
            }
        }
    }

    /// Puts the fields of `line`, the classes of the template, into the state.
    fn java_fields(&mut self, line: &[Class<'j>], todos: &mut Vec<String>) {
        let mut kept: BTreeSet<String> = self.state.iter().map(|(name, _)| name.clone()).collect();
        for class in line {
            let file = self.finder.classes.read(*class);
            for field in &file.fields {
                let component = file.holds_component(class.1, &field.name);
                if field.class != class.1 || field.is_static || field.annotated || component {
                    continue;
                }
                let name = rust::field(&names::id(&field.name));
                match kinds::value(&field.kind) {
                    // The field of a form with its name writes it.
                    Some(_) if kept.contains(&name) => {}
                    Some(kind) if self.taken.insert(name.clone()) => {
                        kept.insert(name.clone());
                        self.state.push((name, kind.to_owned()));
                    }
                    _ => {
                        let message = format!(
                            "the field `{} {}`: what of it does the state keep?",
                            field.kind, field.name
                        );
                        self.todo(*class, field.place, message, todos);
                    }
                }
            }
        }
    }

    /// The parameters that `line`, a page and the classes it extends, reads from its URL.
    fn params(&mut self, line: &[Class<'j>], mounts: &[(String, String)]) -> Vec<Param> {
        let mut params: Vec<Param> = Vec::new();
        let mut names = BTreeSet::new();
        let in_path =
            |name: &str| !mounts.is_empty() && mounts.iter().all(|(path, _)| path.contains(&format!("${{{name}}}")));
        for class in line {
            let mut read = self.finder.classes.read(*class).parameters(class.1);
            // Of several reads of one, the first that says its type.
            read.sort_by_key(|parameter| parameter.converted.as_deref().and_then(kinds::converted).is_none());
            for parameter in read {
                let Some(name) = parameter.name else {
                    let message = "the name of this parameter is not written here: add it to `Params`";
                    self.note(*class, parameter.place, message);
                    continue;
                };
                if !names.insert(name.clone()) {
                    continue;
                }
                let method = parameter.converted.as_deref().unwrap_or("toString");
                let kind = kinds::converted(method).unwrap_or_else(|| {
                    let message =
                        format!("the parameter `{name}` is a text here, read with `{method}`: give it its type");
                    self.note(*class, parameter.place, message);
                    "String"
                });
                // `toLong()` fails without the parameter, as `Params` does; `toString()` gives `null`.
                let optional = parameter.defaults || method.contains("Optional") || kind == "String";
                let kind = if optional && !in_path(&name) {
                    format!("Option<{kind}>")
                } else {
                    kind.to_owned()
                };
                let field = rust::field(&names::id(&name));
                if params.iter().any(|param| param.field == field) {
                    let message =
                        format!("the parameter `{name}` would be `{field}`, as another: name its field in `Params`");
                    self.note(*class, parameter.place, message);
                    continue;
                }
                params.push(Param { name, field, kind });
            }
        }
        params
    }

    /// What `init` of a page is to do, and what the constructors of the classes it extends do besides.
    fn init(&mut self, line: &[Class<'j>], part: Part, has_params: bool, todos: &mut Vec<String>) -> Option<String> {
        let class = line[0];
        if part != Part::Page {
            // What a layout's does, each page that extends it does.
            if part == Part::Panel || self.class_is_panel(line) {
                self.constructor(class, todos);
            }
            return None;
        }
        let classes = self.finder.classes;
        let file = classes.read(class);
        let name = self.name(class);
        let constructors = |method: &&Method| method.owner == Owner::Class(class.1) && method.name == name;
        let mut constructors = file.methods.iter().filter(constructors).peekable();
        let first = constructors.peek().map(|method| method.place);
        let by_url = |method: &Method| method.params.iter().all(|(kind, _)| kind == "PageParameters");
        if let Some(place) = first
            && !constructors.any(by_url)
        {
            self.note(
                class,
                place,
                "a page of Bails is opened by its URL: what this constructor is given comes from `Params`, or is loaded",
            );
        }
        let before = todos.len();
        for parent in &line[1..] {
            self.constructor(*parent, todos);
        }
        let parents = todos.len() > before;
        let more = self.does_more(class);
        let place = more.map(|(_, place)| place).or(first);
        let place = place.unwrap_or(file.classes[class.1].place);
        let needed = has_params || !self.state.is_empty() || more.is_some() || parents;
        needed.then(|| {
            let what = more.map_or("the constructor", |(what, _)| what);
            format!(
                "{}: what {what} of `{name}` does before the page is shown",
                classes.at(class, place)
            )
        })
    }

    fn class_is_panel(&self, line: &[Class<'j>]) -> bool {
        let template = self.finder.templates.get(&line[0]);
        template.is_some_and(|path| {
            self.finder
                .roles
                .get(path)
                .is_some_and(|(_, role)| *role == Role::Panel)
        })
    }

    /// What `access` of a page is to say: who may open it, when its class, one it extends or their packages say so.
    fn access(&mut self, line: &[Class<'j>], part: Part, todos: &mut Vec<String>) -> Vec<String> {
        let mut access = Vec::new();
        let classes = self.finder.classes;
        for class in line {
            let file = classes.read(*class);
            for (annotation, place) in &file.classes[class.1].annotations {
                let message = format!("`@{annotation}` of `{}`", self.name(*class));
                if classes.restricts(*class, annotation) {
                    if part == Part::Page {
                        tell(&mut access, format!("{}: {message}", classes.at(*class, *place)));
                    } else {
                        self.note(*class, *place, format!("{message}: ask it where this is used"));
                    }
                } else if *class == line[0] && !HARMLESS.contains(&annotation.as_str()) {
                    self.todo(*class, *place, message, todos);
                } else if !HARMLESS.contains(&annotation.as_str()) {
                    self.note(*class, *place, message);
                }
            }
            if part == Part::Page {
                let name = self.name(*class);
                let constructors = file.methods.iter();
                let constructors =
                    constructors.filter(|method| method.owner == Owner::Class(class.1) && method.name == name);
                for (annotation, place) in constructors.flat_map(|method| &method.annotations) {
                    if classes.restricts(*class, annotation) {
                        let at = classes.at(*class, *place);
                        tell(
                            &mut access,
                            format!("{at}: `@{annotation}` of the constructor of `{name}`"),
                        );
                    }
                }
            }
            let Some((java, annotations)) = classes.package(*class) else {
                continue;
            };
            for (annotation, place) in annotations {
                let message = format!("`@{annotation}` of the package of `{}`", self.name(*class));
                let message = match (classes.restricts(*class, annotation), part) {
                    (true, Part::Page) => continue,
                    (true, _) => format!("{message}: ask it where this is used"),
                    (false, _) => message,
                };
                self.notes.push((java.file.clone(), place.note(message)));
            }
        }
        if part == Part::Page {
            for said in classes.packages(line) {
                tell(&mut access, said);
            }
        }
        access
    }
}

/// The methods of a component's own class: an anonymous one, or the application's.
struct Methods<'c, 'j> {
    classes: &'j Classes,
    class: Class<'j>,
    /// Its creation.
    at: usize,
    line: &'c [Class<'j>],
}

impl<'j> Methods<'_, 'j> {
    fn all(&self) -> impl Iterator<Item = (Class<'j>, &'j Method)> {
        let anonymous = (self.class, Owner::Creation(self.at));
        let owners = std::iter::once(anonymous).chain(self.line.iter().map(|class| (*class, Owner::Class(class.1))));
        let classes = self.classes;
        let methods = owners.flat_map(move |(class, owner)| {
            let methods = classes.read(class).methods.iter();
            methods
                .filter(move |method| method.owner == owner)
                .map(move |method| (class, method))
        });
        methods.collect::<Vec<_>>().into_iter()
    }

    fn find(&self, name: &str) -> Option<(Class<'j>, &'j Method)> {
        self.all().find(|(_, method)| method.name == name)
    }

    /// The method that creates it, as a `todo!()` says it.
    fn around(&self, creation: &Creation) -> String {
        let method = creation
            .method
            .map(|method| &self.classes.read(self.class).methods[method]);
        method.map_or_else(String::new, |method| format!(", made in {}", method.name))
    }
}

/// How many ids there are in `slots`, with those inside them.
fn count(slots: &[&Slot]) -> usize {
    let inside = |slot: &&Slot| 1 + count(&bails_template::template::slots(&slot.body));
    slots.iter().map(inside).sum()
}

/// Why `#[template]` refuses `slots`, the ids of a level, for the names they make in Rust, if it does.
fn check_fields(slots: &[&Slot], has_layout: bool) -> Result<(), Note> {
    let mut fields: HashMap<String, &str> = HashMap::new();
    for slot in slots {
        let place = Place {
            line: slot.line,
            column: slot.column,
        };
        let field = rust::field(&slot.id);
        if matches!(field.as_str(), "self" | "super" | "crate") {
            return Err(place.note(format!("the id `{}` cannot name a field of Rust: rename it", slot.id)));
        }
        if has_layout && field == "layout" {
            return Err(place.note("the field `layout` holds the components of the layout: rename the id"));
        }
        if let Some(other) = fields.insert(field.clone(), &slot.id) {
            let message = format!(
                "the ids `{other}` and `{}` both make the field `{field}`: rename one",
                slot.id
            );
            return Err(place.note(message));
        }
        let children = bails_template::template::slots(&slot.body);
        if rust::is_keyword(&field) && children.iter().any(|child| child.has_children()) {
            return Err(place.note(format!("the id `{}` cannot name a module of Rust: rename it", slot.id)));
        }
        check_fields(&children, false)?;
    }
    Ok(())
}

/// The templates that each of `plans` uses: that of its layout and those of its panels.
fn uses(plans: &mut BTreeMap<String, Plan>) -> BTreeMap<String, BTreeSet<String>> {
    let mut uses = BTreeMap::new();
    for (path, plan) in plans {
        let mut used: BTreeSet<String> = plan.layout.iter().cloned().collect();
        each_node(&mut plan.nodes, &mut |node| {
            if let What::Part { of, .. } = &node.what {
                used.insert(of.clone());
            }
        });
        uses.insert(path.clone(), used);
    }
    uses
}

/// The templates that use each of those `uses` names.
fn users(uses: &BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, BTreeSet<String>> {
    let mut users: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (path, used) in uses {
        for other in used {
            users.entry(other.clone()).or_default().insert(path.clone());
        }
    }
    users
}

/// Leaves out the plans whose layout has none, as they do not compile without its struct; gives their notes.
fn drop_without_layout(plans: &mut BTreeMap<String, Plan>, finder: &Finder<'_>) -> Vec<(PathBuf, Note)> {
    let mut dropped = Vec::new();
    loop {
        let there: BTreeSet<String> = plans.keys().cloned().collect();
        plans.retain(|path, plan| {
            let Some(layout) = plan.layout.as_ref().filter(|layout| !there.contains(*layout)) else {
                return true;
            };
            let message = format!("its layout `{layout}` has components and no skeleton: write that first");
            dropped.push((finder.shown(&finder.files[path]), start(message)));
            false
        });
        if plans.len() == there.len() {
            return dropped;
        }
    }
}

/// Hides behind a `todo!()` the components that use a template without a plan, or one of another kind.
fn hide_without_plan(
    plans: &mut BTreeMap<String, Plan>,
    notes: &mut BTreeMap<String, Vec<(PathBuf, Note)>>,
    finder: &Finder<'_>,
) {
    let there: BTreeMap<String, Part> = plans.iter().map(|(path, plan)| (path.clone(), plan.part)).collect();
    for (path, plan) in plans.iter_mut() {
        let file = finder.shown(&finder.files[path]);
        let notes = notes.entry(path.clone()).or_default();
        each_node(&mut plan.nodes, &mut |node| {
            let (other, does) = match &node.what {
                What::Part { of, .. } if there.get(of) != Some(&Part::Panel) => (of, "is"),
                What::PageLink { to, .. } if there.get(to) != Some(&Part::Page) => (to, "links to"),
                _ => return,
            };
            let message = format!(
                "`{}` {does} `{}`, which has no skeleton: write it",
                node.id,
                split(other).1
            );
            node.what = What::Unknown(message.clone());
            notes.push((file.clone(), start(message)));
        });
    }
}

/// Hides behind a `todo!()` the panels that are inside themselves, which no type of Rust can be.
fn cut_circles(
    plans: &mut BTreeMap<String, Plan>,
    notes: &mut BTreeMap<String, Vec<(PathBuf, Note)>>,
    finder: &Finder<'_>,
) {
    /// Leaves out what uses nothing, and then what uses nothing else, until each uses another.
    fn without_ends(mut uses: BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, BTreeSet<String>> {
        let users = users(&uses);
        let ends =
            |uses: &BTreeMap<String, BTreeSet<String>>, path: &String| uses.get(path).is_none_or(BTreeSet::is_empty);
        let all = uses.keys().chain(users.keys());
        let mut left: Vec<String> = all.filter(|path| ends(&uses, path)).cloned().collect();
        while let Some(path) = left.pop() {
            uses.remove(&path);
            for user in users.get(&path).into_iter().flatten() {
                if let Some(used) = uses.get_mut(user)
                    && used.remove(&path)
                    && used.is_empty()
                {
                    left.push(user.clone());
                }
            }
        }
        uses
    }
    // What is left once more, the other way round, is in a circle, or between two.
    let circles = without_ends(users(&without_ends(uses(plans))));
    for (path, plan) in plans.iter_mut().filter(|(path, _)| circles.contains_key(*path)) {
        let file = finder.shown(&finder.files[path]);
        each_node(&mut plan.nodes, &mut |node| {
            if let What::Part { of, .. } = &node.what
                && circles.contains_key(of)
            {
                let message = format!("`{}` is `{}`, which is inside itself: box it", node.id, split(of).1);
                node.what = What::Unknown(message.clone());
                notes
                    .entry(path.clone())
                    .or_default()
                    .push((file.clone(), start(message)));
            }
        });
    }
}

/// Says which plans keep something in the state: those with a field of their own, and those that use one that does.
fn find_state(plans: &mut BTreeMap<String, Plan>) {
    let users = users(&uses(plans));
    let own = plans.iter().filter(|(_, plan)| !plan.state.is_empty());
    let mut left: Vec<String> = own.map(|(path, _)| path.clone()).collect();
    while let Some(path) = left.pop() {
        if let Some(plan) = plans.get_mut(&path)
            && !std::mem::replace(&mut plan.has_state, true)
        {
            left.extend(users.get(&path).into_iter().flatten().cloned());
        }
    }
    // A page whose state is what its parts keep reads it too.
    for plan in plans
        .values_mut()
        .filter(|plan| plan.part == Part::Page && plan.has_state)
    {
        if plan.init.is_none() {
            plan.init = Some(format!("what the state of `{}` is at first", plan.class));
        }
    }
}

/// Says which pages load data for each request: those that show it, and those with a panel that does.
fn find_loads(
    plans: &mut BTreeMap<String, Plan>,
    notes: &mut BTreeMap<String, Vec<(PathBuf, Note)>>,
    finder: &Finder<'_>,
) {
    let uses = uses(plans);
    let mut found = Vec::new();
    for (path, plan) in plans.iter().filter(|(_, plan)| plan.part != Part::Panel) {
        let (mut loads, mut shows) = (false, Vec::new());
        let mut seen = BTreeSet::new();
        let mut left = vec![path];
        while let Some(next) = left.pop() {
            // What a layout shows is a note of its own.
            let Some(other) = plans
                .get(next)
                .filter(|other| next == path || other.part == Part::Panel)
            else {
                continue;
            };
            if !seen.insert(next) {
                continue;
            }
            loads |= other.loads || !other.shows.is_empty();
            for said in &other.shows {
                tell(&mut shows, said.clone());
            }
            if other.loads && other.shows.is_empty() && next != path {
                tell(&mut shows, format!("the models of `{}`", other.class));
            }
            left.extend(uses.get(next).into_iter().flatten());
        }
        if loads {
            found.push((path.clone(), plan.part, shows));
        }
    }
    for (path, part, shows) in found {
        if part == Part::Layout {
            let (class, _) = finder.roles[path.as_str()];
            let place = finder.classes.read(class).classes[class.1].place;
            let what = if shows.is_empty() {
                "what its models load".to_owned()
            } else {
                shows.join("; ")
            };
            let message = format!(
                "its components get the state of the page alone, and show what is loaded: load it in each page that \
                 extends it, as a `DataPage`: {what}"
            );
            let note = (finder.file(class), place.note(message));
            notes.entry(path.clone()).or_default().push(note);
        }
        if let Some(plan) = plans.get_mut(&path) {
            plan.loads = part == Part::Page;
            plan.shows = shows;
        }
    }
}

/// Gives `each` the nodes of `nodes` and those inside them.
fn each_node(nodes: &mut [Node], each: &mut impl FnMut(&mut Node)) {
    for node in nodes {
        each(node);
        each_node(&mut node.children, each);
    }
}

/// Names the module of each plan after its template, unless Rust or a folder has that name.
fn name_modules(plans: &mut BTreeMap<String, Plan>, files: &BTreeMap<String, String>) {
    let folder_of =
        |path: &str| -> Vec<String> { split(&files[path]).0.split_terminator('/').map(str::to_owned).collect() };
    let mut taken: BTreeSet<Vec<String>> = BTreeSet::new();
    for path in plans.keys() {
        let folder = folder_of(path);
        for depth in 1..=folder.len() {
            taken.insert(folder[..depth].to_vec());
        }
    }
    let stem = |path: &str| split(&files[path]).1.trim_end_matches(".html").to_owned();
    let reserved = |name: &str| rust::is_keyword(name) || matches!(name, "main" | "lib" | "mod");
    let all: BTreeSet<Vec<String>> = plans
        .keys()
        .map(|path| [folder_of(path), vec![stem(path)]].concat())
        .collect();
    for (path, plan) in plans.iter_mut() {
        let folder = folder_of(path);
        let mut name = stem(path);
        let mut module = [folder.clone(), vec![name.clone()]].concat();
        // Clippy refuses `books::books`.
        let as_folder = |name: &str| {
            let folder = folder.last().map(|folder| rust::module_name(folder));
            folder.is_some_and(|folder| folder == rust::module_name(name))
        };
        while reserved(&name) || taken.contains(&module) || as_folder(&name) {
            name.push_str("_page");
            module = [folder.clone(), vec![name.clone()]].concat();
            while all.contains(&module) {
                name.push('_');
                module = [folder.clone(), vec![name.clone()]].concat();
            }
        }
        taken.insert(module.clone());
        plan.module = module;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mounted_path_is_that_of_bails() {
        for (java, expected) in [
            ("/ticket/${id}", "/ticket/{id}"),
            ("orders/#{tab}", "/orders/{tab?}"),
            ("/", "/"),
        ] {
            assert_eq!(bails_path(java), expected, "{java}");
        }
    }
}

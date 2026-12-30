//! Templates read again in development (#255), as Wicket's development mode reads a changed markup file again.
//!
//! In a build with debug assertions, the `#[template]` macro records the files each template was read from: the
//! template's and its layouts', canonical, the hash of what each held, and the canonical directory of the crate. In
//! [`Mode::Development`](crate::Mode::Development), when a template renders, its files are looked at, at most once
//! per [poll interval](crate::AppBuilder::poll_interval) for each template; a file whose time or size changed is read,
//! and when what it holds is not what the template was built from, the template is read again with the macro's own
//! reader (`bails-template`) and built anew, its fragments too. When its components are the same, the same `bails:id`s
//! of the same kinds nested the same way, in the same enclosures, the pages render with it from then on: its text,
//! attributes, layout, classes, heads and `<bails:message>` keys can change freely. When they differ, rendering it is
//! an error that names the template and the ids added or removed, and says to rebuild, until the file is changed back
//! or the application rebuilt.
//!
//! What is safe:
//!
//! - Files are read only in development: [`check`] is reached only from a render in that mode, and [`current`] gives a
//!   template read again only to a request of an application in that mode. A production application never touches
//!   the disk.
//! - The paths come only from what the macro recorded when the crate compiled, never from a request.
//! - A file is read only when its canonical path, symbolic links resolved, is inside the crate's directory, and is a
//!   file of at most 1 MiB; the path checked is the path opened. A template with a file outside is never read again:
//!   it renders as it was built, with a warning logged once.
//! - Errors name the templates as the macro does, by their labels (`templates/home.html:3:5`), never by their absolute
//!   paths.
//! - A template built anew stays in memory for the life of the process, as the compiled ones do: each change that is
//!   read costs the size of its markup. After many, a warning says to restart.
//!
//! A build without debug assertions, such as `--release`, records no files, and serves its templates as compiled in
//! development too, with a warning logged once.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use crate::clock::Instant;

use bails_template::layouts::{self, Read};
use bails_template::shape::{self, Shape, ShapeKind};
use bails_template::template::{AssetKind, Comments, HeadPiece, Kind, Piece, Settings, Slot, Whitespace};

use crate::markup::{
    Attribute, Element, ElementKind, Enclosure, HeadPart, HeadPlace, LabelFor, LabelName, Message, MessageAttribute,
    MessagePart, Node, PageAttribute, PathAttribute, TemplateInfo,
};
use crate::{Error, ErrorKind, Markup, Mode, Result};

/// How often, at most, the files of a template are looked at by default.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// The largest template file read again.
const LIMIT: u64 = 1024 * 1024;

/// After how many templates built anew a warning says to restart.
pub(crate) const MANY: usize = 1000;

/// The files a template was read from, which the `#[template]` macro records in a build with debug assertions (#255).
pub struct Source {
    /// The template's file, then its layouts', canonical.
    files: &'static [&'static str],
    /// The hash of what each held when the crate compiled (`bails_template::content_hash`).
    hashes: &'static [u64],
    /// The crate's directory, canonical: no file outside it is read.
    crate_dir: &'static str,
    /// The roots the macro wrote: the template's, then its fragments', in the order of the file.
    roots: &'static [&'static Markup],
    /// The names of its fragments, in the order of the file.
    fragments: &'static [&'static str],
    /// Whether its white space is kept as it is written, rather than compressed (#184).
    keep_whitespace: bool,
    /// Whether its comments are stripped, rather than written (#322).
    strip_comments: bool,
    /// For a form in another language (#245): its files' labels, and the template's own files whose places they take.
    form: Option<(&'static [&'static str], &'static [&'static str])>,
    /// The roots, for a source made in a test, whose roots refer to it.
    #[cfg(test)]
    later: Option<&'static std::sync::OnceLock<&'static [&'static Markup]>>,
}

impl Source {
    /// The template of `files`, its own then its layouts', which held what `hashes` are the hashes of, in the crate at
    /// `crate_dir`; the macro wrote `roots`, the template's then its fragments', named `fragments`, with its white space
    /// kept as it is written when `keep_whitespace` says so, else compressed (#184), and its comments stripped when
    /// `strip_comments` says so, else written (#322).
    pub const fn new(
        files: &'static [&'static str],
        hashes: &'static [u64],
        crate_dir: &'static str,
        roots: &'static [&'static Markup],
        fragments: &'static [&'static str],
        keep_whitespace: bool,
        strip_comments: bool,
    ) -> Self {
        Self {
            files,
            hashes,
            crate_dir,
            roots,
            fragments,
            keep_whitespace,
            strip_comments,
            form: None,
            #[cfg(test)]
            later: None,
        }
    }

    /// The source of a form in another language (#245), its files labelled `labels`, in the places of `named`.
    pub const fn of_form(self, labels: &'static [&'static str], named: &'static [&'static str]) -> Self {
        Self {
            form: Some((labels, named)),
            ..self
        }
    }

    /// The labels of its files, as errors name them.
    fn labels(&self, info: &TemplateInfo) -> Vec<&'static str> {
        match self.form {
            Some((labels, _)) => labels.to_vec(),
            None => info.files().collect(),
        }
    }

    fn roots(&self) -> &'static [&'static Markup] {
        #[cfg(test)]
        if let Some(later) = self.later {
            return later.get().copied().unwrap_or(&[]);
        }
        self.roots
    }
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Without the paths, which never go into an answer.
        f.debug_struct("Source")
            .field("files", &self.files.len())
            .field("fragments", &self.fragments)
            .finish_non_exhaustive()
    }
}

/// Whether a template was built anew in this process.
static READ_AGAIN: AtomicBool = AtomicBool::new(false);

/// The roots built anew, by their source and their place in it.
static ROOTS: LazyLock<RwLock<HashMap<(usize, usize), &'static Markup>>> = LazyLock::new(Default::default);

/// What is known of each source's files.
static SOURCES: LazyLock<Mutex<HashMap<usize, Seen>>> = LazyLock::new(Default::default);

/// How many files were read, for the tests that check a production application reads none.
static FILES_READ: AtomicUsize = AtomicUsize::new(0);

/// How many templates were built anew.
static BUILT: AtomicUsize = AtomicUsize::new(0);

/// Whether a template without a source was rendered in development.
static WARNED_NO_SOURCE: AtomicBool = AtomicBool::new(false);

/// What is known of a source's files.
struct Seen {
    /// The template's files, then its layouts'.
    files: &'static [&'static str],
    /// When they were looked at last.
    looked: Option<Instant>,
    /// The time and size of each, when they were last read.
    stamps: Vec<Option<Stamp>>,
    /// The hash of what each held when the roots in use were built.
    built: Vec<u64>,
    /// Why the files as they are now cannot be used.
    error: Option<String>,
    /// Whether a file is outside the crate's directory: the template is never read again.
    outside: bool,
}

/// A file's time and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

/// The markup to render for `compiled`, a root the `#[template]` macro wrote: the template as read again, for a request
/// of an application in development, once it was; else `compiled` itself. What `Template::markup` gives.
pub fn current(compiled: &'static Markup) -> &'static Markup {
    if !READ_AGAIN.load(Ordering::Acquire) || crate::current::mode() != Some(Mode::Development) {
        return compiled;
    }
    let Some((source, root)) = compiled.template().and_then(TemplateInfo::source) else {
        return compiled;
    };
    read_roots().get(&(address(source), root)).copied().unwrap_or(compiled)
}

/// How many template files were read again in this process.
pub fn files_read() -> usize {
    FILES_READ.load(Ordering::Relaxed)
}

/// The template `info` read again from its files and built anew, its fragments too, without being used: each root the
/// macro wrote, the template's then its fragments', with the one read again. For the tests that check the macro and the
/// reader agree; an error when the template has no source.
pub fn read_again(info: &'static TemplateInfo) -> std::result::Result<Vec<(&'static Markup, &'static Markup)>, String> {
    let (source, _) = info.source().ok_or("the template has no source")?;
    let labels = source.labels(info);
    let (contents, _) = read_files(source, &labels).map_err(|unread| match unread {
        Unread::Outside(named) => format!("{named} is outside its crate's directory"),
        Unread::Failed(error) => error,
    })?;
    let read = build(source, &labels, &contents)?;
    Ok(source.roots().iter().copied().zip(read).collect())
}

/// The markup to render for `markup`, a template's root, in development: the template read again when its files
/// changed, with the components it was built with; an error when they differ, or its files cannot be read. `poll` is
/// how long its files are not looked at again.
pub(crate) fn check(markup: &'static Markup, poll: Duration) -> Result<&'static Markup> {
    let Some(info) = markup.template() else {
        return Ok(markup);
    };
    let Some((source, root)) = info.source() else {
        if !WARNED_NO_SOURCE.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "the application runs in development mode, but its templates were built without debug assertions, \
                 as by `--release`, so they carry no files to read again: they render as they were compiled"
            );
        }
        return Ok(markup);
    };
    if source.roots().get(root).is_none() {
        return Ok(markup);
    }
    let labels = source.labels(info);
    let mut sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
    let seen = sources.entry(address(source)).or_insert_with(|| Seen {
        files: source.files,
        looked: None,
        stamps: vec![None; source.files.len()],
        built: source.hashes.to_vec(),
        error: None,
        outside: false,
    });
    let now = Instant::now();
    if !seen.outside && seen.looked.is_none_or(|looked| now.duration_since(looked) >= poll) {
        seen.looked = Some(now);
        look(source, &labels, seen);
    }
    if let Some(error) = &seen.error {
        return Err(Error::new(ErrorKind::Internal, error.clone()));
    }
    let compiled = source.roots()[root];
    Ok(read_roots().get(&(address(source), root)).copied().unwrap_or(compiled))
}

/// Looks at the files of `source`, labelled `labels`, and builds the template anew when what they hold changed.
fn look(source: &'static Source, labels: &[&str], seen: &mut Seen) {
    let label = labels.first().copied().unwrap_or_default();
    let stamps: Vec<Option<Stamp>> = source.files.iter().map(stamp).collect();
    if stamps == seen.stamps {
        return;
    }
    let (contents, hashes) = match read_files(source, labels) {
        Ok(read) => read,
        Err(Unread::Outside(named)) => {
            // Never read: the template renders as it was built.
            tracing::warn!(
                template = label,
                "{named} is outside its crate's directory, so development mode does not read it again"
            );
            seen.outside = true;
            seen.error = None;
            return;
        }
        Err(Unread::Failed(error)) => {
            seen.error = Some(error);
            return;
        }
    };
    seen.stamps = stamps;
    if hashes == seen.built {
        seen.error = None;
        return;
    }
    let roots = match build(source, labels, &contents).and_then(|roots| {
        let compiled = source.roots();
        for (k, (old, new)) in compiled.iter().zip(&roots).enumerate() {
            let place = match k.checked_sub(1).and_then(|k| source.fragments.get(k)) {
                Some(name) => format!("in the fragment `{name}`, "),
                None => String::new(),
            };
            same_components(old, new, "").map_err(|change| {
                format!("{label} changed its components: {place}{change}; rebuild the application to use it")
            })?;
        }
        Ok(roots)
    }) {
        Ok(roots) => roots,
        Err(error) => {
            seen.error = Some(error);
            return;
        }
    };
    let mut current = ROOTS.write().unwrap_or_else(PoisonError::into_inner);
    for (k, root) in roots.into_iter().enumerate() {
        current.insert((address(source), k), root);
    }
    drop(current);
    READ_AGAIN.store(true, Ordering::Release);
    seen.built = hashes;
    seen.error = None;
    if BUILT.fetch_add(1, Ordering::Relaxed) + 1 == MANY {
        tracing::warn!(
            "{MANY} templates were read again in development mode; each stays in memory for the life of the process: \
             restart the application to free it"
        );
    }
}

/// The files of the templates development rendered, which it may read again, each with its time and size when it was
/// read last: what the pages' live reload looks at (#255).
pub(crate) fn watched() -> Vec<(&'static str, Option<Stamp>)> {
    let sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
    sources
        .values()
        .filter(|seen| !seen.outside)
        .flat_map(|seen| seen.files.iter().copied().zip(seen.stamps.iter().copied()))
        .collect()
}

/// Has the next render of each template look at its files, however recently it did: one of them changed.
pub(crate) fn look_again() {
    let mut sources = SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
    for seen in sources.values_mut() {
        seen.looked = None;
    }
}

/// The time and size of `file`, when it can be looked at.
pub(crate) fn stamp(file: impl AsRef<std::path::Path>) -> Option<Stamp> {
    let metadata = std::fs::metadata(file).ok()?;
    Some(Stamp {
        modified: metadata.modified().ok(),
        len: metadata.len(),
    })
}

/// What the files of `source` hold, and their hashes; an error names the file by one of `labels`.
fn read_files(source: &Source, labels: &[&str]) -> std::result::Result<(Vec<String>, Vec<u64>), Unread> {
    let mut contents = Vec::with_capacity(source.files.len());
    let mut hashes = Vec::with_capacity(source.files.len());
    for (k, file) in source.files.iter().enumerate() {
        let named = labels.get(k).or(labels.first()).copied().unwrap_or_default();
        let bytes = match read_confined(Path::new(file), Path::new(source.crate_dir), LIMIT) {
            Ok(bytes) => bytes,
            Err(Refused::Outside) => return Err(Unread::Outside(named.to_owned())),
            Err(Refused::Because(why)) => {
                return Err(Unread::Failed(format!("{named} cannot be read again: {why}")));
            }
        };
        hashes.push(bails_template::content_hash(&bytes));
        let text = String::from_utf8(bytes).map_err(|_| Unread::Failed(format!("{named} is not UTF-8")))?;
        contents.push(text);
    }
    Ok((contents, hashes))
}

/// Why a template's files were not read.
enum Unread {
    /// The file labelled so is outside the crate's directory.
    Outside(String),
    /// Why not, naming the file by its label.
    Failed(String),
}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// Its canonical path, symbolic links resolved, is outside the directory it must be in.
    Outside,
    /// It is missing, not a file, too large or failed to read: why, without a path.
    Because(String),
}

/// What `file` holds, when its canonical path is inside `dir`'s and it is a file of at most `limit` bytes; else why
/// not, without a path. The canonical path checked is the one opened. Counted in [`files_read`].
pub(crate) fn read_confined(file: &Path, dir: &Path, limit: u64) -> std::result::Result<Vec<u8>, Refused> {
    let bytes = confined(file, dir, limit)?;
    FILES_READ.fetch_add(1, Ordering::Relaxed);
    Ok(bytes)
}

/// What `file` holds, as [`read_confined`] reads it, but not counted: for the files of the texts, which every mode
/// reads (#255).
pub(crate) fn confined(file: &Path, dir: &Path, limit: u64) -> std::result::Result<Vec<u8>, Refused> {
    let failed = |error: std::io::Error| Refused::Because(error.kind().to_string());
    let dir = dir.canonicalize().map_err(|_| Refused::Outside)?;
    let file = file.canonicalize().map_err(failed)?;
    if !file.starts_with(&dir) {
        return Err(Refused::Outside);
    }
    let mut opened = File::open(&file).map_err(failed)?;
    let metadata = opened.metadata().map_err(failed)?;
    if !metadata.is_file() {
        return Err(Refused::Because("it is not a file".into()));
    }
    let too_large = || Refused::Because(format!("it is larger than {} KiB", limit / 1024));
    if metadata.len() > limit {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    (&mut opened).take(limit + 1).read_to_end(&mut bytes).map_err(failed)?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

/// The roots of the template of `source`, labelled `labels`, built from `contents`.
fn build(
    source: &'static Source,
    labels: &[&str],
    contents: &[String],
) -> std::result::Result<Vec<&'static Markup>, String> {
    let label = labels.first().copied().unwrap_or_default();
    // Read as the macro read it (#184, #322).
    let settings = Settings {
        whitespace: if source.keep_whitespace {
            Whitespace::Keep
        } else {
            Whitespace::Compress
        },
        comments: if source.strip_comments {
            Comments::Strip
        } else {
            Comments::Keep
        },
    };
    let first = Read::new(
        PathBuf::from(source.files[0]),
        label.to_owned(),
        contents[0].clone(),
        settings,
    )?;
    let mut chain = layouts::chain_with(
        first,
        |file, layout, next| {
            let found = file
                .parent()
                .map(|dir| dir.join(layout))
                .and_then(|candidate| candidate.canonicalize().ok());
            // A form's layouts are the forms of the template's own, in the places of the files the template names.
            let expected = match source.form {
                Some((_, named)) => named.get(next),
                None => source.files.get(next),
            };
            match (found, expected, source.files.get(next)) {
                (Some(found), Some(&expected), Some(&file)) if found == Path::new(expected) => Ok(layouts::Located {
                    file: PathBuf::from(file),
                    label: source
                        .form
                        .and_then(|_| labels.get(next))
                        .map(|label| (*label).to_owned()),
                }),
                _ => Err(format!(
                    "extends the layout `{layout}`, which it did not when the application was built; rebuild the \
                     application to use it"
                )),
            }
        },
        |file, _| {
            let k = source
                .files
                .iter()
                .position(|known| Path::new(known) == file)
                .unwrap_or(0);
            Ok(contents[k].clone())
        },
    )?;
    if chain.len() != source.files.len() {
        return Err(format!(
            "{label} extends other layouts than when the application was built; rebuild the application to use it"
        ));
    }
    for read in &mut chain {
        read.template
            .visit_paths(&mut |attribute| match &attribute.asset {
                Some(asset) if crate::asset::of_template(&asset.file).is_none() => Err(attribute.path.clone()),
                _ => Ok(()),
            })
            .map_err(|path| {
                format!(
                    "{} names the file `{path}`, which it did not when the application was built; rebuild the \
                     application to use it",
                    read.label
                )
            })?;
    }
    let border = chain[0].template.border;
    if source
        .roots()
        .first()
        .is_some_and(|root| root.border_body().is_some() != border)
    {
        return Err(format!(
            "{label} {} a <bails:border> when the application was built; rebuild the application to use it",
            if border { "was not" } else { "was" }
        ));
    }
    let merged = layouts::merge(chain)?;
    let names: Vec<&str> = merged.fragments.iter().map(|fragment| fragment.name.as_str()).collect();
    if names != source.fragments {
        return Err(format!(
            "{label} changed its fragments, which were {} and are {}; rebuild the application to use it",
            listed(source.fragments),
            listed(&names)
        ));
    }
    let compiled = |k: usize| source.roots().get(k).and_then(|root| root.template());
    let head = head(&merged.head, compiled(0).map_or(&[][..], TemplateInfo::head), label)?;
    // The template's own file and layouts, which name its texts' bundles, a form's too (#245).
    let (location, layouts) = match compiled(0) {
        Some(info) => (info.location(), info.layouts()),
        None => (
            leak_str(label),
            leak_slice(merged.layouts.iter().map(|layout| leak_str(layout)).collect()),
        ),
    };
    let info_of = |k: usize| -> &'static TemplateInfo {
        let mut info = TemplateInfo::new(location, layouts, head).read_from(source, k);
        if let Some((forms, root)) = compiled(k).and_then(TemplateInfo::forms_and_root) {
            info = info.with_forms(forms, root);
        }
        Box::leak(Box::new(info))
    };
    let mut roots = vec![Builder::new(info_of(0), false).markup(&merged.root)];
    for (k, fragment) in merged.fragments.iter().enumerate() {
        roots.push(Builder::new(info_of(k + 1), true).markup(&fragment.root));
    }
    Ok(roots)
}

use bails_template::shape::listed;

/// Builds the markup of a template's root, as the macro writes it, in memory that lives as long as the process.
struct Builder {
    /// The template the markup belongs to.
    info: &'static TemplateInfo,
    /// Whether the root is a fragment's, located at its `<bails:fragment>`.
    fragment: bool,
    /// The enclosure whose body is being built, which its ids sit in (#158).
    enclosure: Option<&'static Enclosure>,
}

impl Builder {
    fn new(info: &'static TemplateInfo, fragment: bool) -> Self {
        Self {
            info,
            fragment,
            enclosure: None,
        }
    }

    /// The nodes of `body`; adds the markups of its ids, those inside its enclosures too, to `ids`.
    fn nodes(&mut self, body: &[Piece], ids: &mut Vec<&'static Markup>) -> Vec<Node> {
        let mut nodes = Vec::new();
        for piece in body {
            if let Piece::Message {
                key,
                label,
                line,
                column,
                parts,
            } = piece
            {
                // A message with children (#263): its node, then the nodes of each child, which it places.
                let mut message = Message::new(leak_str(key), leak_str(&format!("{label}:{line}:{column}")));
                let mut after = Vec::new();
                if !parts.is_empty() {
                    let mut made = Vec::with_capacity(parts.len());
                    for part in parts {
                        let part_nodes = self.nodes(&part.body, ids);
                        made.push(MessagePart::new(leak_str(&part.name), part_nodes.len()));
                        after.extend(part_nodes);
                    }
                    message = message.with_parts(leak_slice(made));
                }
                nodes.push(Node::Message(message));
                nodes.extend(after);
                continue;
            }
            nodes.extend(self.node(piece, ids));
        }
        nodes
    }

    /// The node of `piece`, but a message; adds the markup of its id to `ids`.
    fn node(&mut self, piece: &Piece, ids: &mut Vec<&'static Markup>) -> Option<Node> {
        match piece {
            Piece::Text(text) => Some(Node::Text(leak_str(text))),
            Piece::Slot(child) => {
                let child = self.markup(child);
                ids.push(child);
                Some(Node::Child(child))
            }
            Piece::Enclosure(enclosure) => Some(Node::Enclosure(self.enclosure(enclosure, ids))),
            Piece::Message { .. } => None,
            Piece::MessageAttribute(attribute) => Some(Node::MessageAttribute(message_attribute(attribute))),
            Piece::PathAttribute(attribute) => Some(Node::PathAttribute(path_attribute(attribute))),
            Piece::PageAttribute(attribute) => Some(Node::PageAttribute(page_attribute(attribute))),
            Piece::LabelFor(label) => Some(Node::LabelFor(label_for(label))),
            Piece::LabelText(label) => Some(Node::LabelText(label_for(label))),
            Piece::LabelName(name) => {
                let body = leak_slice(self.nodes(&name.body, ids));
                Some(Node::LabelName(LabelName::new(label_for(&name.field), body)))
            }
            Piece::Child => None,
            Piece::Nonce => Some(Node::Nonce),
            Piece::Body => Some(Node::Body),
            Piece::HeadItems(place) => Some(Node::HeadItems(HeadPlace::new(
                place.name.as_deref().map(leak_str),
                leak_str(&format!("{}:{}:{}", place.label, place.line, place.column)),
            ))),
        }
    }

    /// The markup of `slot` and of what it holds.
    fn markup(&mut self, slot: &Slot) -> &'static Markup {
        // The enclosure the slot sits in: its own ids are a level below, in none.
        let enclosure = self.enclosure.take();
        let mut ids = Vec::new();
        let nodes = self.nodes(&slot.body, &mut ids);
        self.enclosure = enclosure;
        let body = leak_slice(nodes);
        let mut markup = match &slot.element {
            None => {
                let location = if self.fragment {
                    leak_str(&format!("{}:{}:{}", slot.label, slot.line, slot.column))
                } else {
                    leak_str(&slot.label)
                };
                Markup::root(body, location).of(self.info)
            }
            Some(element) => {
                let location = leak_str(&format!("{}:{}:{}", slot.label, slot.line, slot.column));
                let markup = Markup::new(leak_str(&slot.id), element_of(element), body, location).of(self.info);
                let markup = if slot.labelled { markup.labelled() } else { markup };
                match self.enclosure {
                    Some(enclosure) => markup.in_enclosure(enclosure),
                    None => markup,
                }
            }
        };
        // A markup whose body holds enclosures lists its ids, which they hold too.
        if slot.body.iter().any(|piece| matches!(piece, Piece::Enclosure(_))) {
            markup = markup.with_children(leak_slice(ids));
        }
        Box::leak(Box::new(markup))
    }

    /// The enclosure `enclosure` and what it holds (#158), adding the markups of its ids to `ids`.
    fn enclosure(
        &mut self,
        enclosure: &bails_template::template::Enclosure,
        ids: &mut Vec<&'static Markup>,
    ) -> &'static Enclosure {
        let child = leak_slice(enclosure.child.iter().map(|segment| leak_str(segment)).collect());
        let location = leak_str(&format!("{}:{}:{}", enclosure.label, enclosure.line, enclosure.column));
        let mut made = Enclosure::later(child, location);
        if let Some(element) = &enclosure.element {
            made = made.with_element(element_of(element));
        }
        if let Some(outer) = self.enclosure {
            made = made.within(outer);
        }
        let made: &'static Enclosure = Box::leak(Box::new(made));
        let outer = self.enclosure.replace(made);
        let nodes = self.nodes(&enclosure.body, ids);
        self.enclosure = outer;
        made.set_body(leak_slice(nodes));
        made
    }
}

/// The parts of a template's `<bails:head>`s, which hold no ids; their assets are those `compiled`, the head the macro
/// wrote for the template `label`, since an asset is compiled into the binary.
fn head(head: &[HeadPiece], compiled: &[HeadPart], label: &str) -> std::result::Result<&'static [HeadPart], String> {
    let mut parts = Vec::with_capacity(head.len());
    for piece in head {
        let part = match piece {
            HeadPiece::Asset { kind, path, .. } => {
                let found = compiled.iter().find_map(|part| match (part, kind) {
                    (HeadPart::StyleAsset(asset), AssetKind::Style)
                    | (HeadPart::ScriptAsset(asset), AssetKind::Script)
                        if asset.file() == path =>
                    {
                        Some(*part)
                    }
                    _ => None,
                });
                found.ok_or_else(|| {
                    format!(
                        "{label} asks for the asset `{path}` in its head, which it did not when the application was \
                         built; rebuild the application to use it"
                    )
                })?
            }
            piece => plain_head(piece),
        };
        parts.push(part);
    }
    Ok(leak_slice(parts))
}

/// A part of a `<bails:head>` that is no asset.
fn plain_head(piece: &HeadPiece) -> HeadPart {
    match piece {
        HeadPiece::Style(url) => HeadPart::Style(leak_str(url)),
        HeadPiece::Script(url) => HeadPart::Script(leak_str(url)),
        HeadPiece::StylePath(path) => HeadPart::StylePath(leak_str(path)),
        HeadPiece::ScriptPath(path) => HeadPart::ScriptPath(leak_str(path)),
        HeadPiece::Asset { .. } => unreachable!("an asset is the compiled one"),
        HeadPiece::Markup {
            body,
            label,
            line,
            column,
        } => {
            let nodes = body
                .iter()
                .filter_map(|piece| match piece {
                    Piece::Text(text) => Some(Node::Text(leak_str(text))),
                    Piece::Message {
                        key,
                        label,
                        line,
                        column,
                        ..
                    } => Some(Node::Message(Message::new(
                        leak_str(key),
                        leak_str(&format!("{label}:{line}:{column}")),
                    ))),
                    Piece::MessageAttribute(attribute) => Some(Node::MessageAttribute(message_attribute(attribute))),
                    Piece::PathAttribute(attribute) => Some(Node::PathAttribute(path_attribute(attribute))),
                    Piece::Nonce => Some(Node::Nonce),
                    Piece::Slot(_)
                    | Piece::Enclosure(_)
                    | Piece::PageAttribute(_)
                    | Piece::LabelFor(_)
                    | Piece::LabelText(_)
                    | Piece::LabelName(_)
                    | Piece::Child
                    | Piece::Body
                    | Piece::HeadItems(_) => None,
                })
                .collect();
            HeadPart::Markup {
                body: leak_slice(nodes),
                location: leak_str(&format!("{label}:{line}:{column}")),
            }
        }
    }
}

/// The `Element` of a slot's element.
fn element_of(written: &bails_template::template::SlotElement) -> Element {
    let messages: Vec<MessageAttribute> = written.messages.iter().map(message_attribute).collect();
    let attributes = written
        .attributes
        .iter()
        .map(|(name, value)| Attribute::new(leak_str(name), value.as_deref().map(leak_str)))
        .collect();
    let kind = match written.kind {
        Kind::Normal => ElementKind::Normal,
        Kind::Void => ElementKind::Void,
        Kind::SelfClosing => ElementKind::SelfClosing,
        Kind::Container => ElementKind::Container,
    };
    let element = Element::new(leak_str(&written.name), leak_slice(attributes), kind);
    let element = if written.paths.is_empty() {
        element
    } else {
        element.with_paths(leak_slice(written.paths.iter().map(path_attribute).collect()))
    };
    let element = match &written.label_for {
        Some(label) => element.with_label_for(label_for(label)),
        None => element,
    };
    if messages.is_empty() {
        element
    } else {
        element.with_messages(leak_slice(messages))
    }
}

/// The `PathAttribute` of a `bails:href` (#331), or of a `bails:asset` (#1814).
fn path_attribute(attribute: &bails_template::template::PathAttribute) -> PathAttribute {
    match &attribute.asset {
        Some(asset) => PathAttribute::asset(
            attribute.name,
            crate::asset::of_template(&asset.file).expect("found when the template was read"),
        ),
        None => PathAttribute::new(attribute.name, leak_str(&attribute.path)),
    }
}

/// The `PageAttribute` of a `bails:page` (#159).
fn page_attribute(attribute: &bails_template::template::PageAttribute) -> PageAttribute {
    PageAttribute::new(
        leak_str(&attribute.page),
        leak_str(&attribute.query),
        attribute.class.as_deref().map(leak_str),
        leak_str(&attribute.current_class),
        attribute.current_disabled,
        leak_str(&format!("{}:{}:{}", attribute.label, attribute.line, attribute.column)),
    )
    .with_fragment(leak_str(&attribute.fragment))
}

/// The `LabelFor` of a `bails:for` (#316).
fn label_for(label: &bails_template::template::LabelFor) -> LabelFor {
    let read = LabelFor::new(
        leak_slice(label.target.iter().map(|id| leak_str(id)).collect()),
        leak_str(&format!("{}:{}:{}", label.label, label.line, label.column)),
    );
    match &label.class {
        Some(class) => read.with_class(leak_str(class)),
        None => read,
    }
}

/// The `MessageAttribute` of a `bails:message-…` attribute (#242).
fn message_attribute(attribute: &bails_template::template::MessageAttribute) -> MessageAttribute {
    MessageAttribute::new(
        leak_str(&attribute.name),
        leak_str(&attribute.key),
        leak_str(&format!("{}:{}:{}", attribute.label, attribute.line, attribute.column)),
    )
}

/// Whether `new` has the components of `old`: the same ids at each level, in any order since a component is found by
/// its id (#990), of kinds that render alike, in the same enclosures. `at` is the path of their level; the error says what changed.
fn same_components(old: &Markup, new: &Markup, at: &str) -> std::result::Result<(), String> {
    shape::compare_in_any_order(&shapes(old), &shapes(new), at)
}

/// The components `markup` holds.
fn shapes(markup: &Markup) -> Vec<Shape> {
    markup
        .children()
        .map(|child| Shape {
            id: child.id().to_owned(),
            kind: match child.element().map(Element::kind) {
                Some(ElementKind::Void) => ShapeKind::Void,
                Some(ElementKind::Container) => ShapeKind::Container,
                Some(ElementKind::Normal | ElementKind::SelfClosing) | None => ShapeKind::Body,
            },
            enclosures: enclosures(child)
                .into_iter()
                .map(|path| path.iter().map(|segment| (*segment).to_owned()).collect())
                .collect(),
            children: shapes(child),
        })
        .collect()
}

/// The paths of the enclosures a markup sits in, the innermost first.
fn enclosures(markup: &Markup) -> Vec<&'static [&'static str]> {
    let mut found = Vec::new();
    let mut enclosure = markup.enclosure();
    while let Some(around) = enclosure {
        found.push(around.child());
        enclosure = around.outer();
    }
    found
}

/// Whether `a` and `b` are the same markup, written alike: the same ids, elements, attributes, texts, messages,
/// enclosures and heads, at the same places of the same files. An error says where they differ; for the tests that
/// check the macro and the reader agree.
pub fn same(a: &Markup, b: &Markup) -> std::result::Result<(), String> {
    let at = a.location();
    let differ = |what: &str| Err(format!("{what} differ at {at}"));
    if a.id() != b.id() || a.location() != b.location() || a.template_file() != b.template_file() {
        return differ("the ids or locations");
    }
    if format!("{:?}", a.element()) != format!("{:?}", b.element()) {
        return differ("the elements");
    }
    if format!("{:?}", a.head()) != format!("{:?}", b.head()) {
        return differ("the heads");
    }
    if a.template().map(TemplateInfo::layouts) != b.template().map(TemplateInfo::layouts) {
        return differ("the layouts");
    }
    if a.is_labelled() != b.is_labelled() {
        return differ("the labels");
    }
    if enclosures(a) != enclosures(b) {
        return differ("the enclosures around");
    }
    let (ids_a, ids_b): (Vec<&str>, Vec<&str>) = (
        a.children().map(|markup| markup.id()).collect(),
        b.children().map(|markup| markup.id()).collect(),
    );
    if ids_a != ids_b {
        return differ("the children");
    }
    same_bodies(a.body(), b.body(), at)
}

fn same_bodies(a: &[Node], b: &[Node], at: &str) -> std::result::Result<(), String> {
    if a.len() != b.len() {
        return Err(format!(
            "the bodies differ in length at {at}: {} and {}",
            a.len(),
            b.len()
        ));
    }
    for (a, b) in a.iter().zip(b) {
        match (a, b) {
            (Node::Child(a), Node::Child(b)) => same(a, b)?,
            (Node::Enclosure(a), Node::Enclosure(b)) => {
                if a.child() != b.child()
                    || a.location() != b.location()
                    || format!("{:?}", a.element()) != format!("{:?}", b.element())
                {
                    return Err(format!("the enclosures differ at {}", a.location()));
                }
                same_bodies(a.body(), b.body(), a.location())?;
            }
            (a, b) if format!("{a:?}") == format!("{b:?}") => {}
            (a, b) => return Err(format!("the bodies differ at {at}: {a:?} and {b:?}")),
        }
    }
    Ok(())
}

/// The roots built anew.
fn read_roots() -> std::sync::RwLockReadGuard<'static, HashMap<(usize, usize), &'static Markup>> {
    ROOTS.read().unwrap_or_else(PoisonError::into_inner)
}

/// The address of a source, which names it.
fn address(source: &'static Source) -> usize {
    std::ptr::from_ref(source) as usize
}

fn leak_str(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

fn leak_slice<T>(items: Vec<T>) -> &'static [T] {
    Box::leak(items.into_boxed_slice())
}

#[cfg(test)]
pub(crate) mod tests;

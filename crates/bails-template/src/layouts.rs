//! A template and the layouts it extends (#36): read one after the other, then merged into one body, the outermost
//! layout's with each template's where the layout it extends holds `<bails:child/>`.
//!
//! The macro reads the files when the crate compiles; `bails` reads them again in development (#255). Each gives the
//! way it reads a file and finds a layout, so the rules of the chain and of the merge are the same for both.

use std::path::{Path, PathBuf};

use crate::html::{self, Syntax};
use crate::template::{self, Fragment, HeadPiece, Piece, Settings, Slot, Template};

/// A template file, read.
#[derive(Debug)]
pub struct Read {
    /// The file.
    pub file: PathBuf,
    /// The file as errors and locations name it: the path `#[template]` names, and each layout's next to it.
    pub label: String,
    /// What the file holds.
    pub source: String,
    /// The template it holds.
    pub template: Template,
    /// What it does with the white space of its text and with its comments, and the layouts it extends do with theirs
    /// (#184, #322).
    pub settings: Settings,
}

impl Read {
    /// Reads the template `source` of `file`, named `label`, with its white space and its comments as `settings` say
    /// (#184, #322); an error names the line and column, as `home.html:3:5: message`.
    pub fn new(file: PathBuf, label: String, source: String, settings: Settings) -> Result<Self, String> {
        let template = template::read_with(&source, &label, settings).map_err(|error| {
            let (line, column) = html::line_column(&source, error.offset);
            format!("{label}:{line}:{column}: {}", error.message)
        })?;
        let mut read = Self {
            file,
            label,
            source,
            template,
            settings,
        };
        read.find_assets()?;
        Ok(read)
    }

    /// Finds the files the markup names with `bails:asset` (#1814), next to the template.
    fn find_assets(&mut self) -> Result<(), String> {
        let folder = self.file.parent().unwrap_or(Path::new("")).to_owned();
        let missing = self.template.visit_paths(&mut |attribute| {
            let Some(asset) = &mut attribute.asset else {
                return Ok(());
            };
            asset.file = folder.join(&attribute.path);
            match asset.file.is_file() {
                true => Ok(()),
                false => Err((asset.offset, asset.file.clone())),
            }
        });
        missing.map_err(|(offset, file)| {
            self.error(
                offset,
                format_args!("cannot find the asset; looked for {}", file.display()),
            )
        })
    }

    /// An error at `offset` of the file, as `home.html:3:5: message`.
    pub fn error(&self, offset: usize, message: impl std::fmt::Display) -> String {
        let (line, column) = html::line_column(&self.source, offset);
        format!("{}:{line}:{column}: {message}", self.label)
    }
}

/// The template `first` and the layouts it extends: the one it names, then the one that one extends, and so on, each
/// with its white space and its comments as `first`'s settings say (#184, #322).
///
/// `locate` gives the file of the layout a template names, from the template's file and the path it wrote, or why
/// there is none; `read` gives what the file of a layout holds, from its file and its label, or why it cannot.
pub fn chain(
    first: Read,
    mut locate: impl FnMut(&Path, &str) -> Result<PathBuf, String>,
    read: impl FnMut(&Path, &str) -> Result<String, String>,
) -> Result<Vec<Read>, String> {
    chain_with(
        first,
        |file, layout, _| locate(file, layout).map(|file| Located { file, label: None }),
        read,
    )
}

/// A layout's file, as `locate` found it (#245).
#[derive(Debug)]
pub struct Located {
    /// The file to read.
    pub file: PathBuf,
    /// Its label; `None` for the path next to the template's label.
    pub label: Option<String>,
}

/// The chain of [`chain`], with the layouts' files given by `locate` (#245).
pub fn chain_with(
    first: Read,
    mut locate: impl FnMut(&Path, &str, usize) -> Result<Located, String>,
    mut read: impl FnMut(&Path, &str) -> Result<String, String>,
) -> Result<Vec<Read>, String> {
    let first_settings = first.settings;
    let mut chain = vec![first];
    loop {
        let current = chain.last().expect("the chain starts with the template");
        let Some((layout, offset)) = &current.template.layout else {
            break;
        };
        let located = locate(&current.file, layout, chain.len()).map_err(|message| current.error(*offset, message))?;
        let file = located.file;
        let label = located.label.unwrap_or_else(|| next_to(&current.label, layout));
        if let Some(first) = chain.iter().position(|read| read.file == file) {
            let message = if first + 1 == chain.len() {
                format!("`{}` extends itself", current.label)
            } else {
                let circle: Vec<&str> = chain[first..].iter().map(|read| read.label.as_str()).collect();
                format!(
                    "the layouts extend each other in a circle: {} extends {}",
                    circle.join(" extends "),
                    chain[first].label
                )
            };
            return Err(current.error(*offset, message));
        }
        if Syntax::of(&label) != Syntax::of(&current.label) {
            return Err(current.error(
                *offset,
                format_args!("a template of XML and one of HTML cannot extend each other: the layout is `{label}`"),
            ));
        }
        let source = read(&file, &label)?;
        let read = Read::new(file, label, source, first_settings)?;
        if read.template.child.is_none() {
            return Err(current.error(
                *offset,
                format_args!(
                    "the layout `{}` holds no <bails:child/>, where the content of the templates that extend it goes",
                    read.label
                ),
            ));
        }
        chain.push(read);
    }
    Ok(chain)
}

/// The label of the file at `relative` next to the file labelled `label`: `templates/layout.html` next to
/// `templates/home.html`.
pub fn next_to(label: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = label.split(['/', '\\']).collect();
    parts.pop();
    for part in relative.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| !last.is_empty() && *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// A template merged with the layouts it extends: what its markup is made of.
#[derive(Debug)]
pub struct Merged {
    /// The root of the merged markup: no element, the body of the outermost layout with each template's where the
    /// layout it extends holds `<bails:child/>`, labelled after the template.
    pub root: Slot,
    /// What the `<bails:head>`s of the layouts and of the template add to the page's head, from the outermost layout
    /// in.
    pub head: Vec<HeadPiece>,
    /// The labels of the layouts, from the one the template names out.
    pub layouts: Vec<String>,
    /// The files of the template and of its layouts, in the order of the chain.
    pub files: Vec<PathBuf>,
    /// The fragments of the template's own file (#157); a layout's are the layout's struct's.
    pub fragments: Vec<Fragment>,
    /// Whether the layouts have ids.
    pub layouts_have_ids: bool,
}

/// Merges the template `chain` starts with and its layouts.
pub fn merge(mut chain: Vec<Read>) -> Result<Merged, String> {
    let fragments = std::mem::take(&mut chain[0].template.fragments);
    let (body, layouts_have_ids) = merge_bodies(&mut chain)?;
    let label = chain[0].label.clone();
    let root = Slot {
        id: String::new(),
        element: None,
        body,
        labelled: false,
        label: label.as_str().into(),
        line: 1,
        column: 1,
    };
    let head = heads(&mut chain)?;
    Ok(Merged {
        root,
        head,
        layouts: chain[1..].iter().map(|read| read.label.clone()).collect(),
        files: chain.into_iter().map(|read| read.file).collect(),
        fragments,
        layouts_have_ids,
    })
}

/// What the `<bails:head>`s of the template `chain` starts with and of its layouts add to the page's head, from the
/// outermost layout in, each `bails:asset` with the file of its template (#255). A file that is not there, and one path
/// that names two files, are errors.
fn heads(chain: &mut [Read]) -> Result<Vec<HeadPiece>, String> {
    let mut head = Vec::new();
    let mut assets: Vec<(String, PathBuf, String)> = Vec::new();
    for read in chain.iter_mut().rev() {
        for mut piece in std::mem::take(&mut read.template.head) {
            if let HeadPiece::Asset {
                path, template, offset, ..
            } = &mut piece
            {
                let file = read.file.parent().unwrap_or(Path::new("")).join(&*path);
                if !file.is_file() {
                    return Err(read.error(
                        *offset,
                        format_args!("cannot find the asset; looked for {}", file.display()),
                    ));
                }
                match assets.iter().find(|(named, _, _)| named == path) {
                    Some((_, other, label)) if *other != file => {
                        return Err(read.error(
                            *offset,
                            format_args!(
                                "`{path}` names another file in `{label}`: a template and its layouts name their assets by their paths, \
                                 so give each file a path of its own"
                            ),
                        ));
                    }
                    Some(_) => {}
                    None => assets.push((path.clone(), file, read.label.clone())),
                }
                *template = Some(read.file.clone());
            }
            head.push(piece);
        }
    }
    Ok(head)
}

/// The body of the template `chain` starts with: the body of its outermost layout, with each template's body where
/// the layout it extends holds `<bails:child/>`. Gives the body, and whether the layouts have ids.
fn merge_bodies(chain: &mut [Read]) -> Result<(Vec<Piece>, bool), String> {
    let (outermost, extending) = chain.split_last_mut().expect("the chain starts with the template");
    let mut body = std::mem::take(&mut outermost.template.root.body);
    let mut layouts_have_ids = false;
    for read in extending.iter_mut().rev() {
        let layout_ids = template::slots(&body);
        layouts_have_ids = !layout_ids.is_empty();
        let own = std::mem::take(&mut read.template.root.body);
        for slot in template::slots(&own) {
            if let Some(other) = layout_ids.iter().find(|other| other.id == slot.id) {
                return Err(format!(
                    "{}:{}:{}: bails:id `{}` is the layout's too, at {}:{}:{}: a template and the layouts it extends \
                     have ids of their own",
                    slot.label, slot.line, slot.column, slot.id, other.label, other.line, other.column
                ));
            }
        }
        let layout_places = template::head_places(&body);
        for place in template::head_places(&own) {
            if let Some(other) = layout_places.iter().find(|other| other.name == place.name) {
                return Err(format!(
                    "{}:{}:{}: {} is the layout's too, at {}:{}:{}: a page holds at most one",
                    place.label,
                    place.line,
                    place.column,
                    place.shown(),
                    other.label,
                    other.line,
                    other.column
                ));
            }
        }
        let at = body
            .iter()
            .position(|piece| matches!(piece, Piece::Child))
            .expect("a layout holds <bails:child/>");
        body.splice(at..=at, own);
        body = join_texts(body);
    }
    Ok((body, layouts_have_ids))
}

/// `pieces` with the texts next to each other joined.
fn join_texts(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match (joined.last_mut(), piece) {
            (Some(Piece::Text(last)), Piece::Text(text)) => last.push_str(&text),
            (_, piece) => joined.push(piece),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::{Comments, Whitespace};

    #[test]
    fn a_layouts_label_is_next_to_its_template() {
        assert_eq!(next_to("templates/home.html", "layout.html"), "templates/layout.html");
        assert_eq!(next_to("templates/home.html", "../layout.html"), "layout.html");
        assert_eq!(next_to("home.html", "./base/layout.html"), "base/layout.html");
        assert_eq!(next_to("home.html", "../layout.html"), "../layout.html");
    }

    fn read(file: &str, source: &str) -> Read {
        Read::new(
            PathBuf::from(file),
            file.to_owned(),
            source.to_owned(),
            Settings {
                whitespace: Whitespace::Keep,
                comments: Comments::Keep,
            },
        )
        .unwrap()
    }

    #[test]
    fn a_template_is_merged_with_its_layouts() {
        let files = [
            (
                "layout.html",
                "<html><bails:head><title>T</title></bails:head><p bails:id=\"user\"></p><bails:child/></html>",
            ),
            (
                "page.html",
                "<bails:extend layout=\"layout.html\"><h1 bails:id=\"heading\">H</h1></bails:extend>",
            ),
        ];
        let source = |file: &Path| {
            files
                .iter()
                .find(|(name, _)| Path::new(name) == file)
                .map(|(_, s)| s.to_string())
        };
        let chain = chain(
            read("page.html", files[1].1),
            |_, layout| Ok(PathBuf::from(layout)),
            |file, _| source(file).ok_or_else(|| "missing".to_owned()),
        )
        .unwrap();
        assert_eq!(chain.len(), 2);
        let merged = merge(chain).unwrap();
        assert_eq!(merged.layouts, ["layout.html"]);
        assert_eq!(merged.files, [PathBuf::from("page.html"), PathBuf::from("layout.html")]);
        assert!(merged.layouts_have_ids);
        let ids: Vec<&str> = merged.root.children().map(|slot| slot.id.as_str()).collect();
        assert_eq!(ids, ["user", "heading"]);
        assert_eq!(merged.head.len(), 1);
        assert_eq!(&*merged.root.label, "page.html");
    }

    #[test]
    fn a_layout_and_its_page_hold_one_of_each_head_items() {
        let merged = |page: &str| {
            let layout = "<html><head><bails:head-items/></head><bails:head-items place=\"a\"/><bails:child/></html>";
            let page = format!("<bails:extend layout=\"layout.html\">{page}</bails:extend>");
            let chain = chain(
                read("page.html", &page),
                |_, layout| Ok(PathBuf::from(layout)),
                |_, _| Ok(layout.to_owned()),
            );
            merge(chain.unwrap())
        };

        let places = merged("<bails:head-items place=\"b\"/>").unwrap();
        assert_eq!(template::head_places(&places.root.body).len(), 3);
        assert_eq!(
            merged("<bails:head-items place=\"a\"/>").unwrap_err(),
            "page.html:1:36: <bails:head-items place=\"a\"/> is the layout's too, at layout.html:1:39: a page holds at \
             most one"
        );
        assert!(
            merged("<head><bails:head-items/></head>")
                .unwrap_err()
                .starts_with("page.html:1:42: <bails:head-items/> is the layout's too")
        );
    }

    #[test]
    fn a_layout_strips_its_comments_as_the_template_that_extends_it_says() {
        let layout = "<div><!-- The layout's note. --><bails:child/></div>";
        let page = "<bails:extend layout=\"layout.html\"><!-- The page's note. --><p>x</p></bails:extend>";
        let merged = |comments| {
            let settings = Settings {
                whitespace: Whitespace::Compress,
                comments,
            };
            let first = Read::new(PathBuf::from("page.html"), "page.html".into(), page.into(), settings).unwrap();
            let chain = chain(
                first,
                |_, layout| Ok(PathBuf::from(layout)),
                |_, _| Ok(layout.to_owned()),
            )
            .unwrap();
            assert!(chain.iter().all(|read| read.settings == settings));
            let root = merge(chain).unwrap().root;
            root.body
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) => text.as_str(),
                    _ => panic!("text alone"),
                })
                .collect::<String>()
        };
        assert_eq!(merged(Comments::Strip), "<div><p>x</p></div>");
        assert_eq!(
            merged(Comments::Keep),
            "<div><!-- The layout's note. --><!-- The page's note. --><p>x</p></div>"
        );
    }

    #[test]
    fn a_layout_that_cannot_be_found_or_read_or_extends_itself_is_an_error() {
        let page = || {
            read(
                "page.html",
                "<bails:extend layout=\"layout.html\"><p>x</p></bails:extend>",
            )
        };
        let error = chain(page(), |_, _| Err("nowhere".to_owned()), |_, _| unreachable!()).unwrap_err();
        assert_eq!(error, "page.html:1:15: nowhere");
        let error = chain(
            page(),
            |_, layout| Ok(PathBuf::from(layout)),
            |_, label| Err(format!("cannot read {label}")),
        )
        .unwrap_err();
        assert_eq!(error, "cannot read layout.html");
        let error = chain(page(), |_, _| Ok(PathBuf::from("page.html")), |_, _| unreachable!()).unwrap_err();
        assert_eq!(error, "page.html:1:15: `page.html` extends itself");
        let error = chain(
            page(),
            |_, layout| Ok(PathBuf::from(layout)),
            |_, _| Ok("<p>no child</p>".to_owned()),
        )
        .unwrap_err();
        assert!(error.contains("holds no <bails:child/>"), "{error}");
    }
}

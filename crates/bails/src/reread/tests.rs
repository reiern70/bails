//! Templates read again in development (#255): from files in a directory of their own, made for each test as the macro
//! would have read them, and rendered by an application in each mode.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::AtomicUsize;

use bytes::Bytes;
use http::Request;
use http_body_util::{BodyExt, Full};
use serde::{Deserialize, Serialize};
use tower_service::Service;

use super::*;
use crate::app::live_reload::LOOKING_AGAIN;
use crate::asset::Asset;
use crate::{App, Children, Component, Label, Page, PageContext, Template};

/// A crate's directory of its own for one test, removed after it.
pub(crate) struct Crate {
    pub(crate) dir: PathBuf,
}

impl Crate {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "bails-reread-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir: dir.canonicalize().unwrap(),
        }
    }

    pub(crate) fn write(&self, file: &str, source: &str) {
        let path = self.dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, source).unwrap();
    }

    /// The template at `files[0]` and its layouts, the next files, labelled `label`, with the fragments `fragments`,
    /// read as the macro reads them: its source, and its roots.
    fn template(
        &self,
        label: &str,
        files: &[&str],
        fragments: &[&'static str],
    ) -> (&'static Source, Vec<&'static Markup>) {
        self.template_with(label, files, fragments, Settings::default())
    }

    /// The form in another language (#245) at `files[0]`, labelled `labels`, of the template whose files are `named`.
    fn form(
        &self,
        labels: &[&'static str],
        files: &[&str],
        named: &[&str],
        fragments: &[&'static str],
    ) -> (&'static Source, Vec<&'static Markup>) {
        let named: Vec<&'static str> = named
            .iter()
            .map(|file| leak_str(self.dir.join(file).canonicalize().unwrap().to_str().unwrap()))
            .collect();
        let form = (leak_slice(labels.to_vec()), leak_slice(named));
        self.source(labels, files, fragments, Settings::default(), Some(form))
    }

    /// [`Self::template`], its white space and its comments as `settings` say (#184, #322).
    fn template_with(
        &self,
        label: &str,
        files: &[&str],
        fragments: &[&'static str],
        settings: Settings,
    ) -> (&'static Source, Vec<&'static Markup>) {
        self.source(&[label], files, fragments, settings, None)
    }

    /// The source of the files `files`, labelled `labels`, as [`Self::template_with`] and [`Self::form`] make it.
    fn source(
        &self,
        labels: &[&str],
        files: &[&str],
        fragments: &[&'static str],
        settings: Settings,
        form: Option<(&'static [&'static str], &'static [&'static str])>,
    ) -> (&'static Source, Vec<&'static Markup>) {
        let paths: Vec<&'static str> = files
            .iter()
            .map(|file| leak_str(self.dir.join(file).canonicalize().unwrap().to_str().unwrap()))
            .collect();
        let contents: Vec<String> = paths
            .iter()
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect();
        let hashes = contents
            .iter()
            .map(|content| bails_template::content_hash(content.as_bytes()))
            .collect();
        let later: &'static OnceLock<&'static [&'static Markup]> = Box::leak(Box::new(OnceLock::new()));
        let source: &'static Source = Box::leak(Box::new(Source {
            files: leak_slice(paths),
            hashes: leak_slice(hashes),
            crate_dir: leak_str(self.dir.to_str().unwrap()),
            roots: &[],
            fragments: leak_slice(fragments.to_vec()),
            keep_whitespace: settings.whitespace == Whitespace::Keep,
            strip_comments: settings.comments == Comments::Strip,
            form,
            later: Some(later),
        }));
        let roots = build(source, labels, &contents).unwrap();
        later.set(leak_slice(roots.clone())).unwrap();
        (source, roots)
    }
}

impl Drop for Crate {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Whether development mode looked at the files of `source`.
fn looked_at(source: &'static Source) -> bool {
    SOURCES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(&address(source))
}

/// The HTML `markup` renders, its texts and children's text alike: its nodes written out, ids as `[id]`.
fn written(markup: &Markup) -> String {
    let mut out = String::new();
    write_body(markup.body(), &mut out);
    out
}

fn write_body(body: &[Node], out: &mut String) {
    for node in body {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Child(child) => {
                out.push_str(&format!("[{}", child.id()));
                for attribute in child.element().map(|element| element.messages()).unwrap_or_default() {
                    out.push_str(&format!(" {}={{{}}}", attribute.name(), attribute.message().key()));
                }
                write_body(child.body(), out);
                out.push(']');
            }
            Node::Message(message) => out.push_str(&format!("{{{}}}", message.key())),
            Node::MessageAttribute(attribute) => {
                out.push_str(&format!(" {}={{{}}}", attribute.name(), attribute.message().key()));
            }
            Node::Enclosure(enclosure) => {
                out.push('(');
                write_body(enclosure.body(), out);
                out.push(')');
            }
            Node::PathAttribute(attribute) => {
                out.push_str(&format!(" {}=<{}>", attribute.name(), attribute.path()));
            }
            Node::PageAttribute(attribute) => {
                out.push_str(&format!(" page=<{}?{}>", attribute.page(), attribute.query()));
            }
            Node::Body => out.push_str("<body>"),
            Node::HeadItems(place) => out.push_str(&format!("<head-items {:?}>", place.name())),
            Node::LabelText(label) => out.push_str(&format!("<label {}>", label.target().join(":"))),
            Node::LabelName(name) => {
                out.push_str(&format!("<name {} {:?}>", name.field().target().join(":"), name.body()))
            }
            Node::LabelFor(_) | Node::Nonce => {}
        }
    }
}

/// What rendering the root `k` of `source` in development gives, as [`written`].
fn checked(source: &'static Source, k: usize, poll: Duration) -> std::result::Result<String, String> {
    check(source.roots()[k], poll)
        .map(written)
        .map_err(|error| error.to_string())
}

#[test]
fn a_changed_link_to_a_page_is_read_on_the_next_render() {
    let dir = Crate::new();
    dir.write("home.html", "<a bails:page=\"orders\">Orders</a>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "<a page=<orders?>>Orders</a>"
    );

    dir.write("home.html", "<a bails:page=\"orders?tab=open\">Open orders</a>");
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "<a page=<orders?tab=open>>Open orders</a>"
    );
}

#[test]
fn a_changed_text_is_read_on_the_next_render() {
    let dir = Crate::new();
    dir.write("home.html", "<p>Hello <b bails:id=\"name\">x</b></p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);

    assert_eq!(checked(source, 0, Duration::ZERO).unwrap(), "<p>Hello [namex]</p>");
    dir.write(
        "home.html",
        "<p class=\"greeting\">Good morning <i bails:id=\"name\">y</i>!</p>",
    );
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "<p class=\"greeting\">Good morning [namey]!</p>"
    );
}

#[test]
fn a_form_in_another_language_is_read_again_from_its_own_files_only() {
    let dir = Crate::new();
    dir.write("layout.html", "<nav bails:id=\"user\"></nav><bails:child/>");
    dir.write(
        "layout.es.html",
        "<nav bails:id=\"user\"></nav><h1>Tienda</h1><bails:child/>",
    );
    dir.write(
        "page.html",
        "<bails:extend layout=\"layout.html\"><p>Hello <b bails:id=\"name\">x</b></p></bails:extend>",
    );
    dir.write(
        "page.es.html",
        "<bails:extend layout=\"layout.html\"><p>Hola <b bails:id=\"name\">x</b></p></bails:extend>",
    );
    // The form of page.html in Spanish, whose layout is the form of layout.html in Spanish.
    let (source, _) = dir.form(
        &["page.es.html", "layout.es.html"],
        &["page.es.html", "layout.es.html"],
        &["page.html", "layout.html"],
        &[],
    );
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "[user]<h1>Tienda</h1><p>Hola [namex]</p>"
    );

    // Its own files are read again; the template's, which the <bails:extend>s name, are not.
    dir.write(
        "page.es.html",
        "<bails:extend layout=\"layout.html\"><p>Buenos días <b bails:id=\"name\">x</b></p></bails:extend>",
    );
    dir.write(
        "layout.es.html",
        "<nav bails:id=\"user\"></nav><h1>La tienda</h1><bails:child/>",
    );
    dir.write("layout.html", "<p>broken</b>");
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "[user]<h1>La tienda</h1><p>Buenos días [namex]</p>"
    );
    assert_eq!(source.files.len(), 2);
    assert!(
        source.files.iter().all(|file| file.contains(".es.")),
        "{:?}",
        source.files
    );

    // An error names the form's own file.
    dir.write(
        "page.es.html",
        "<bails:extend layout=\"layout.html\"><p>Hola <b bails:id=\"nombre\">x</b></p></bails:extend>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("page.es.html changed its components: at its root, added `nombre` and removed `name`; rebuild"),
        "{error}"
    );
    dir.write(
        "page.es.html",
        "<bails:extend layout=\"layout.es.html\"><p>Hola <b bails:id=\"name\">x</b></p></bails:extend>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("extends the layout `layout.es.html`, which it did not when the application was built"),
        "{error}"
    );
}

#[test]
fn a_border_is_read_again_around_its_body_and_stays_one() {
    let dir = Crate::new();
    dir.write(
        "box.html",
        "<bails:border><b bails:id=\"title\">T</b> <bails:body/></bails:border>",
    );
    let (source, _) = dir.template("box.html", &["box.html"], &[]);
    assert_eq!(checked(source, 0, Duration::ZERO).unwrap(), "[titleT] <body>");

    dir.write(
        "box.html",
        "<bails:border><bails:body/><hr><b bails:id=\"title\">T</b></bails:border>",
    );
    assert_eq!(checked(source, 0, Duration::ZERO).unwrap(), "<body><hr>[titleT]");

    dir.write("box.html", "<b bails:id=\"title\">T</b>");
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("box.html was a <bails:border> when the application was built"),
        "{error}"
    );
}

#[test]
fn the_texts_of_attributes_are_read_again() {
    let dir = Crate::new();
    dir.write("home.html", "<p>Hello <b bails:id=\"name\">x</b></p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);
    assert_eq!(checked(source, 0, Duration::ZERO).unwrap(), "<p>Hello [namex]</p>");

    dir.write(
        "home.html",
        "<p bails:message-title=\"greeting\">Hello <b bails:id=\"name\" bails:message-aria-label=\"who\">x</b></p>",
    );
    assert_eq!(
        checked(source, 0, Duration::ZERO).unwrap(),
        "<p title={greeting}>Hello [name aria-label={who}x]</p>"
    );
    let markup = current_root(source, 0).find("name").unwrap();
    assert_eq!(
        markup.element().unwrap().messages()[0].message().location(),
        "home.html:1:60"
    );

    dir.write(
        "home.html",
        "<p bails:message-onclick=\"go\">Hello <b bails:id=\"name\">x</b></p>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("a text is never code, and `onclick` holds a script"),
        "{error}"
    );
}

#[test]
fn the_white_space_is_read_again_as_the_macro_reads_it() {
    let dir = Crate::new();
    dir.write("home.html", "<p>One <b bails:id=\"name\">x</b></p>");
    dir.write("kept.html", "<p>One <b bails:id=\"name\">x</b></p>");
    let (compressed, _) = dir.template("home.html", &["home.html"], &[]);
    let settings = Settings {
        whitespace: Whitespace::Keep,
        comments: Comments::Keep,
    };
    let (kept, _) = dir.template_with("kept.html", &["kept.html"], &[], settings);
    let changed = "<div>\n    <p>Two,   <b bails:id=\"name\">  x  </b></p>\n\n    <pre>  a\n\n  b</pre>\n\
                   <p bails:keep-whitespace>  c  </p>\n</div>";
    dir.write("home.html", changed);
    dir.write("kept.html", changed);

    // Compressed, as the macro compresses it (#184).
    assert_eq!(
        checked(compressed, 0, Duration::ZERO).unwrap(),
        "<div>\n<p>Two, [name x ]</p>\n<pre>  a\n\n  b</pre>\n<p>  c  </p>\n</div>"
    );
    assert_eq!(
        checked(kept, 0, Duration::ZERO).unwrap(),
        "<div>\n    <p>Two,   [name  x  ]</p>\n\n    <pre>  a\n\n  b</pre>\n<p>  c  </p>\n</div>"
    );
}

#[test]
fn the_comments_are_read_again_as_the_macro_reads_them() {
    let dir = Crate::new();
    dir.write("kept.html", "<p>One <b bails:id=\"name\">x</b></p>");
    dir.write("stripped.html", "<p>One <b bails:id=\"name\">x</b></p>");
    let (kept, _) = dir.template("kept.html", &["kept.html"], &[]);
    let settings = Settings {
        whitespace: Whitespace::Compress,
        comments: Comments::Strip,
    };
    let (stripped, _) = dir.template_with("stripped.html", &["stripped.html"], &[], settings);
    let changed = "<div>\n  <!-- A note. -->\n  <p title=\"<!-- a -->\">Two <!-- b --> <b bails:id=\"name\"><!-- c -->x</b></p>\n\
                   <script>'<!-- d -->'</script><p bails:keep-comments><!-- e --></p>\n</div>";
    dir.write("kept.html", changed);
    dir.write("stripped.html", changed);

    // Stripped, as the macro strips them (#322).
    assert_eq!(
        checked(stripped, 0, Duration::ZERO).unwrap(),
        "<div>\n<p title=\"<!-- a -->\">Two [namex]</p>\n<script>'<!-- d -->'</script><p><!-- e --></p>\n</div>"
    );
    assert_eq!(
        checked(kept, 0, Duration::ZERO).unwrap(),
        "<div>\n<!-- A note. -->\n<p title=\"<!-- a -->\">Two <!-- b --> [name<!-- c -->x]</p>\n\
         <script>'<!-- d -->'</script><p><!-- e --></p>\n</div>"
    );

    // A comment a browser ends elsewhere is refused, as the macro refuses it.
    dir.write("stripped.html", "<p>One <!--> <b bails:id=\"name\">x</b> --></p>");
    let error = checked(stripped, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("stripped.html:1:8: a browser ends a comment written `<!-->`"),
        "{error}"
    );
}

#[test]
fn the_files_are_looked_at_once_per_poll_interval() {
    let _alone = LOOKING_AGAIN.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = Crate::new();
    dir.write("home.html", "<p>One</p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);
    let hour = Duration::from_secs(3600);

    assert_eq!(checked(source, 0, hour).unwrap(), "<p>One</p>");
    dir.write("home.html", "<p>Two, longer</p>");
    assert_eq!(
        checked(source, 0, hour).unwrap(),
        "<p>One</p>",
        "looked at within the hour"
    );
    assert_eq!(checked(source, 0, Duration::ZERO).unwrap(), "<p>Two, longer</p>");
}

#[test]
fn a_file_written_again_unchanged_builds_nothing() {
    let dir = Crate::new();
    dir.write("home.html", "<p>Same</p>");
    let (source, roots) = dir.template("home.html", &["home.html"], &[]);

    assert!(std::ptr::eq(check(roots[0], Duration::ZERO).unwrap(), roots[0]));
    dir.write("home.html", "<p>Same</p>");
    assert!(std::ptr::eq(check(roots[0], Duration::ZERO).unwrap(), roots[0]));
    assert!(looked_at(source));
}

#[test]
fn changed_components_are_an_error_that_names_the_ids_and_says_to_rebuild() {
    let dir = Crate::new();
    dir.write(
        "form.html",
        "<form bails:id=\"form\"><input bails:id=\"name\"><button bails:id=\"save\">Save</button></form>",
    );
    let (source, _) = dir.template("form.html", &["form.html"], &[]);

    let refused = |source_text: &str| {
        dir.write("form.html", source_text);
        checked(source, 0, Duration::ZERO).unwrap_err()
    };
    let error =
        refused("<form bails:id=\"form\"><input bails:id=\"email\"><button bails:id=\"save\">Save</button></form>");
    assert!(
        error.contains("form.html changed its components: in `form`, added `email` and removed `name`; rebuild"),
        "{error}"
    );
    // A reorder renders as written, without a rebuild (#990).
    dir.write(
        "form.html",
        "<form bails:id=\"form\"><button bails:id=\"save\">S</button><input bails:id=\"name\"></form>",
    );
    let rendered = checked(source, 0, Duration::ZERO).unwrap();
    assert!(
        rendered.find("save").unwrap() < rendered.find("name").unwrap(),
        "{rendered}"
    );
    let error =
        refused("<form bails:id=\"form\"><span bails:id=\"name\"></span><button bails:id=\"save\">S</button></form>");
    assert!(
        error.contains("`name` became an element with a body where it was a void element"),
        "{error}"
    );
    let error = refused("<div bails:id=\"form\"></div>");
    assert!(error.contains("in `form`, removed `name`, `save`"), "{error}");
    let error = refused("<form bails:id=\"form\"><input bails:id=\"name\"></form>");
    assert!(error.contains("removed `save`"), "{error}");
    let error = refused("<p>broken</b>");
    assert!(
        error.starts_with("form.html:1:"),
        "the reader's error, at its line: {error}"
    );
    // No absolute path in what a page may show.
    assert!(!error.contains(dir.dir.to_str().unwrap()), "{error}");

    // Element names, attributes and texts change freely; the ids written alike render again.
    dir.write(
        "form.html",
        "<section><form bails:id=\"form\" class=\"wide\"><input bails:id=\"name\" type=\"email\"/><button \
         bails:id=\"save\"/></form></section>",
    );
    let rendered = checked(source, 0, Duration::ZERO).unwrap();
    assert!(rendered.starts_with("<section>[form"), "{rendered}");
}

#[test]
fn layouts_fragments_heads_and_enclosures_are_read_again() {
    let dir = Crate::new();
    dir.write(
        "layouts/base.html",
        "<html><head><bails:head><title>Base</title></bails:head></head><body><nav bails:id=\"user\"></nav>\
         <bails:child/></body></html>",
    );
    dir.write(
        "pages/people.html",
        "<bails:extend layout=\"../layouts/base.html\"><h1>People</h1>\
         <p bails:enclosure=\"phone\">Call <span bails:id=\"phone\"></span></p><div bails:id=\"slot\"></div>\
         </bails:extend><bails:fragment name=\"show\"><b bails:id=\"name\">Ana</b></bails:fragment>",
    );
    let (source, roots) = dir.template(
        "pages/people.html",
        &["pages/people.html", "layouts/base.html"],
        &["show"],
    );
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].template().unwrap().layouts(), ["layouts/base.html"]);

    dir.write(
        "layouts/base.html",
        "<html><head><bails:head><title>Base, again</title></bails:head></head><body><nav bails:id=\"user\"></nav>\
         <main><bails:child/></main></body></html>",
    );
    dir.write(
        "pages/people.html",
        "<bails:extend layout=\"../layouts/base.html\"><h1>All the people</h1>\
         <p class=\"call\" bails:enclosure=\"phone\">Phone <span bails:id=\"phone\"></span></p><div bails:id=\"slot\"></div>\
         </bails:extend><bails:fragment name=\"show\"><i>Name:</i> <b bails:id=\"name\">Ana</b></bails:fragment>",
    );
    let page = checked(source, 0, Duration::ZERO).unwrap();
    assert!(page.contains("<main><h1>All the people</h1>(Phone [phone])"), "{page}");
    let read = current_root(source, 0);
    assert!(
        format!("{:?}", read.head()).contains("Base, again"),
        "the layout's head: {:?}",
        read.head()
    );
    assert_eq!(read.template().unwrap().layouts(), ["layouts/base.html"]);
    // The fragment, read with its template.
    assert_eq!(checked(source, 1, Duration::ZERO).unwrap(), "<i>Name:</i> [nameAna]");
    // Its markup knows its enclosure, whose body was set.
    let phone = read.find("phone").unwrap();
    assert_eq!(phone.enclosure().unwrap().child(), ["phone"]);
    assert!(!phone.enclosure().unwrap().body().is_empty());

    // A fragment renamed, or a layout changed, needs a rebuild.
    dir.write(
        "pages/people.html",
        "<bails:extend layout=\"../layouts/base.html\"><p bails:enclosure=\"phone\"><span bails:id=\"phone\"></span></p>\
         <div bails:id=\"slot\"></div></bails:extend><bails:fragment name=\"view\"><b bails:id=\"name\"></b></bails:fragment>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("changed its fragments, which were `show` and are `view`"),
        "{error}"
    );
    dir.write("layouts/other.html", "<div><bails:child/></div>");
    dir.write(
        "pages/people.html",
        "<bails:extend layout=\"../layouts/other.html\"><p bails:enclosure=\"phone\"><span bails:id=\"phone\"></span></p>\
         <div bails:id=\"slot\"></div></bails:extend><bails:fragment name=\"show\"><b bails:id=\"name\"></b></bails:fragment>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("extends the layout `../layouts/other.html`, which it did not"),
        "{error}"
    );
    // An enclosure around another child needs one too.
    dir.write(
        "pages/people.html",
        "<bails:extend layout=\"../layouts/base.html\"><p bails:enclosure=\"phone\"><span bails:id=\"phone\"></span>\
         <div bails:id=\"slot\"></div></p></bails:extend>\
         <bails:fragment name=\"show\"><b bails:id=\"name\"></b></bails:fragment>",
    );
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(error.contains("the enclosures around `slot` changed"), "{error}");
}

/// The root `k` of `source` as development mode renders it now.
fn current_root(source: &'static Source, k: usize) -> &'static Markup {
    read_roots()
        .get(&(address(source), k))
        .copied()
        .unwrap_or(source.roots()[k])
}

#[test]
fn a_file_outside_the_crate_is_never_read_again() {
    let dir = Crate::new();
    let outside = Crate::new();
    dir.write("home.html", "<p>Inside</p>");
    let (source, roots) = dir.template("home.html", &["home.html"], &[]);
    outside.write("secret.html", "<p>Outside</p>");
    std::fs::remove_file(dir.dir.join("home.html")).unwrap();
    std::os::unix::fs::symlink(outside.dir.join("secret.html"), dir.dir.join("home.html")).unwrap();

    let rendered = check(roots[0], Duration::ZERO).unwrap();
    assert!(std::ptr::eq(rendered, roots[0]), "as it was built");
    assert_eq!(written(rendered), "<p>Inside</p>");
    assert!(read_roots().get(&(address(source), 0)).is_none());
}

#[test]
fn files_are_read_only_inside_their_directory_and_up_to_a_limit() {
    let dir = Crate::new();
    let outside = Crate::new();
    dir.write("a.html", "<p>a</p>");
    dir.write("sub/b.html", "<p>b</p>");
    outside.write("c.html", "<p>c</p>");
    std::os::unix::fs::symlink(dir.dir.join("sub/b.html"), dir.dir.join("link.html")).unwrap();
    std::os::unix::fs::symlink(outside.dir.join("c.html"), dir.dir.join("out.html")).unwrap();

    assert_eq!(
        read_confined(&dir.dir.join("a.html"), &dir.dir, 1024).unwrap(),
        b"<p>a</p>"
    );
    assert_eq!(
        read_confined(&dir.dir.join("link.html"), &dir.dir, 1024).unwrap(),
        b"<p>b</p>"
    );
    assert_eq!(
        read_confined(&dir.dir.join("out.html"), &dir.dir, 1024),
        Err(Refused::Outside)
    );
    assert_eq!(
        read_confined(&dir.dir.join("sub/../../x.html"), &dir.dir, 1024),
        Err(Refused::Because("entity not found".into()))
    );
    assert_eq!(
        read_confined(&outside.dir.join("c.html"), &dir.dir, 1024),
        Err(Refused::Outside)
    );
    assert_eq!(
        read_confined(&dir.dir.join("sub"), &dir.dir, 1024),
        Err(Refused::Because("it is not a file".into()))
    );
    assert_eq!(
        read_confined(&dir.dir.join("a.html"), &dir.dir, 4),
        Err(Refused::Because("it is larger than 0 KiB".into()))
    );
}

#[test]
fn a_template_too_large_is_an_error() {
    let dir = Crate::new();
    dir.write("home.html", "<p>Small</p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);
    dir.write("home.html", &format!("<p>{}</p>", "x".repeat(LIMIT as usize)));
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("home.html cannot be read again: it is larger than 1024 KiB"),
        "{error}"
    );
}

// Rendered by an application: in development as read again, in production as built, without a look at the files.

#[derive(Default, Serialize, Deserialize)]
struct Visit;

macro_rules! page {
    ($page:ident, $view:ident) => {
        struct $view<C> {
            name: C,
        }

        impl $view<()> {
            fn root() -> &'static OnceLock<&'static Markup> {
                static ROOT: OnceLock<&'static Markup> = OnceLock::new();
                &ROOT
            }
        }

        impl<C> Template for $view<C> {
            fn markup() -> &'static Markup {
                current($view::<()>::root().get().expect("the test sets the root"))
            }
        }

        impl<S, C: Component<S>> Children<S> for $view<C> {
            fn get(&self, id: &str) -> Option<&dyn Component<S>> {
                (id == "name").then_some(&self.name as &dyn Component<S>)
            }
        }

        struct $page;

        impl Page for $page {
            type Params = ();
            type State = Visit;

            async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
                Ok(Visit)
            }

            fn build(_state: &Visit) -> Box<dyn Component<Visit>> {
                Box::new($view {
                    name: Label::new(|_: &Visit| "Ana"),
                })
            }
        }
    };
}

page!(DevelopmentPage, DevelopmentView);
page!(ProductionPage, ProductionView);
page!(LivePage, LiveView);

/// The status and body of `app`'s answer to a `GET` of `/`.
async fn get(app: &App) -> (u16, String) {
    let request = Request::get("/").body(Full::new(Bytes::new())).unwrap();
    let response = app.clone().call(request).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_development_application_renders_the_template_as_its_file_is_now() {
    let dir = Crate::new();
    dir.write(
        "home.html",
        "<html><body><p>Hello <b bails:id=\"name\">x</b></p></body></html>",
    );
    let (_, roots) = dir.template("home.html", &["home.html"], &[]);
    DevelopmentView::root().set(roots[0]).unwrap();
    let app = App::builder()
        .mount::<DevelopmentPage>("/")
        .mode(Mode::Development)
        .poll_interval(Duration::ZERO)
        .build();

    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<p>Hello <b bails:id=\"name\""), "{page}");

    dir.write(
        "home.html",
        "<html><body><h1>Good morning, <em bails:id=\"name\">x</em>!</h1></body></html>",
    );
    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<h1>Good morning, <em bails:id=\"name\""), "{page}");
    assert!(page.contains(">Ana</em>!</h1>"), "{page}");

    dir.write(
        "home.html",
        "<html><body><h1>Hi <em bails:id=\"who\">x</em></h1></body></html>",
    );
    let (status, page) = get(&app).await;
    assert_eq!(status, 500, "{page}");
    assert!(
        page.contains("home.html changed its components: at its root, added `who` and removed `name`"),
        "{page}"
    );
    assert!(!page.contains(dir.dir.to_str().unwrap()), "no absolute path: {page}");

    // Changed back, it renders again.
    dir.write(
        "home.html",
        "<html><body><h1>Back, <em bails:id=\"name\">x</em></h1></body></html>",
    );
    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<h1>Back, <em"), "{page}");
}

/// The value of `name="…"` in `html`.
fn value<'h>(html: &'h str, name: &str) -> &'h str {
    let start = html
        .find(&format!("{name}=\""))
        .unwrap_or_else(|| panic!("no {name}: {html}"))
        + name.len()
        + 2;
    html[start..].split('"').next().unwrap()
}

/// `app`'s answer to a `GET` of `url` with `cookie`.
async fn ask(app: &App, url: &str, cookie: &str) -> http::Response<crate::Body> {
    let timer = crate::push::Timer::new(|duration| Box::pin(tokio::time::sleep(duration)));
    let request = Request::get(url)
        .header("cookie", cookie)
        .extension(timer)
        .body(Full::new(Bytes::new()))
        .unwrap();
    app.clone().call(request).await.unwrap()
}

/// Waits for the reload pushed to the page `html`, on its connection.
async fn reloaded(app: &App, html: &str, cookie: &str, change: impl FnOnce()) {
    let mark = html
        .split("name=\"bails-push-mark\"")
        .nth(1)
        .expect("the page has its mark");
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("t", value(html, "data-bails-push"))
        .append_pair("mark", value(mark, "content"))
        .finish();
    let response = ask(app, &format!("{}?{query}", crate::push::PUSH_PATH), cookie).await;
    assert_eq!(response.status(), 200);
    change();
    let mut body = response.into_body();
    let wait = async {
        loop {
            let frame = body.frame().await.expect("the connection stays open").unwrap();
            if String::from_utf8_lossy(&frame.into_data().unwrap()).contains("\"reload\":true") {
                break;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("a reload is pushed");
}

#[tokio::test]
async fn a_template_that_breaks_reloads_to_the_error_page_which_reloads_once_mended() {
    let dir = Crate::new();
    let good = "<html><body><p>Hello <b bails:id=\"name\">x</b></p></body></html>";
    dir.write("home.html", good);
    let (_, roots) = dir.template("home.html", &["home.html"], &[]);
    LiveView::root().set(roots[0]).unwrap();
    let app = App::builder()
        .mount::<LivePage>("/")
        .mode(Mode::Development)
        .poll_interval(Duration::ZERO)
        .live_reload(true)
        .build();
    let text = async |response: http::Response<crate::Body>| {
        let body = response.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8(body.to_vec()).unwrap()
    };

    let response = ask(&app, "/", "").await;
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let page = text(response).await;
    reloaded(&app, &page, &cookie, || {
        dir.write(
            "home.html",
            "<html><body><p>Hello <b bails:id=\"renamed\">x</b></p></body></html>",
        );
    })
    .await;

    let response = ask(&app, "/", &cookie).await;
    assert_eq!(response.status(), 500);
    let error = text(response).await;
    assert!(error.contains("added `renamed` and removed `name`"), "{error}");
    reloaded(&app, &error, &cookie, || dir.write("home.html", good)).await;

    let response = ask(&app, "/", &cookie).await;
    assert_eq!(response.status(), 200);
}

#[tokio::test]
async fn a_production_application_never_looks_at_the_files() {
    let dir = Crate::new();
    dir.write(
        "home.html",
        "<html><body><p>Built <b bails:id=\"name\">x</b></p></body></html>",
    );
    let (source, roots) = dir.template("home.html", &["home.html"], &[]);
    ProductionView::root().set(roots[0]).unwrap();
    let app = App::builder()
        .mount::<ProductionPage>("/")
        .mode(Mode::Production)
        .poll_interval(Duration::ZERO)
        .build();

    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<p>Built <b>Ana</b></p>"), "{page}");

    dir.write(
        "home.html",
        "<html><body><p>Changed <i bails:id=\"other\">x</i></p></body></html>",
    );
    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<p>Built <b>Ana</b></p>"), "as built: {page}");
    std::fs::remove_dir_all(&dir.dir).unwrap();
    let (status, page) = get(&app).await;
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("<p>Built <b>Ana</b></p>"), "as built: {page}");
    assert!(!looked_at(source), "no file of the template was looked at, nor read");
}

#[test]
fn a_source_shows_no_path_in_its_debug_form() {
    let dir = Crate::new();
    dir.write("home.html", "<p>x</p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);
    let debug = format!("{source:?}");
    assert!(!debug.contains('/'), "{debug}");
}

#[test]
fn a_head_asset_the_build_did_not_compile_is_an_error() {
    use bails_template::template::AssetKind;

    let piece = HeadPiece::Asset {
        kind: AssetKind::Style,
        path: "new.css".into(),
        template: None,
        offset: 0,
    };
    let error = head(&[piece], &[], "home.html").unwrap_err();
    assert_eq!(
        error,
        "home.html asks for the asset `new.css` in its head, which it did not when the application was built; rebuild \
         the application to use it"
    );
}

/// A picture, as a template named it when the application was built.
pub(crate) static LOGO: Asset = Asset::__in_package("", "bails/logo.svg", "image/svg+xml", b"<svg/>", Some(&LOGO_FILE));
static LOGO_FILE: crate::asset::__private::File = crate::asset::__private::File::new(
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/templates/body_assets/img/logo.svg"),
    env!("CARGO_MANIFEST_DIR"),
);

#[cfg(unix)]
#[test]
fn a_file_of_the_markup_is_the_compiled_asset_and_a_new_one_needs_a_rebuild() {
    let dir = Crate::new();
    std::os::unix::fs::symlink(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/templates/body_assets/img/logo.svg"),
        dir.dir.join("logo.svg"),
    )
    .unwrap();
    dir.write("new.svg", "<svg/>");
    dir.write("home.html", "<p>x</p>");
    let (source, _) = dir.template("home.html", &["home.html"], &[]);

    dir.write("home.html", "<p><img bails:asset=\"logo.svg\"></p>");
    let roots = checked(source, 0, Duration::ZERO).unwrap();
    assert!(
        format!("{roots:?}").contains("bails/logo.svg"),
        "the compiled asset: {roots:?}"
    );

    dir.write("home.html", "<p>A new one: <img bails:asset=\"new.svg\"></p>");
    let error = checked(source, 0, Duration::ZERO).unwrap_err();
    assert!(
        error.contains("home.html names the file `new.svg`, which it did not when the application was built"),
        "{error}"
    );
}

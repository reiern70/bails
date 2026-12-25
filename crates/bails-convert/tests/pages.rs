//! The skeletons of a small clinic: `tests/clinic/src` holds what the converter writes from `tests/clinic/java`, and is
//! compiled here, which proves that it does compile.

use std::fs;
use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use bails::{App, Mode};
use bails_convert::cli::{self, Command};
use bails_test::Tester;

// As the command says to declare them; `rustfmt` leaves them as they are written.
#[rustfmt::skip]
#[allow(dead_code, reason = "some are only compiled")]
#[allow(clippy::module_inception, clippy::type_complexity, reason = "it is written by the command")]
#[path = "clinic/src/mod.rs"]
mod clinic;

use clinic::main_page::{MainPage, MainParams};
use clinic::pets::pet::{PetPage, PetParams};
use clinic::pets::pets::PetsPage;

/// A folder of the test's own, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("bails-convert-pages-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// One with `files`, each with what it holds.
    fn of(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = Self::new(name);
        for (file, holds) in files {
            folder.write(file, holds);
        }
        folder
    }

    fn write(&self, file: &str, holds: &str) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, holds).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }

    /// What the command says of the skeletons, each line without this folder.
    fn pages(&self, out: Option<&str>) -> Result<Vec<String>, String> {
        let command = Command::Pages {
            folders: vec![self.0.join("java")],
            out: out.map(|out| self.0.join(out)),
        };
        let report = cli::run(&command)?.replace(&format!("{}/", self.0.display()), "");
        Ok(report.lines().map(str::to_owned).collect())
    }

    fn templates(&self, out: &str) {
        let command = Command::Templates {
            folders: vec![self.0.join("java")],
            out: Some(self.0.join(out)),
        };
        cli::run(&command).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clinic_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/clinic")
}

/// The files in `folder` and in the folders in it, with their paths.
fn files(folder: &Path, path: &str, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{path}{}", entry.file_name().to_str().unwrap());
        if entry.path().is_dir() {
            files(&entry.path(), &format!("{path}/"), found);
        } else {
            found.push((path, fs::read_to_string(entry.path()).unwrap()));
        }
    }
    found.sort();
}

/// The files compiled here are those the two commands write. After a change of what they write,
/// `BAILS_CLINIC=write cargo test -p bails-convert --test pages` writes them anew.
#[test]
fn the_skeletons_compiled_are_those_written() {
    let new = Folder::new("clinic");
    let java = clinic_folder().join("java");
    for command in [
        Command::Templates {
            folders: vec![java.clone()],
            out: Some(new.0.join("src")),
        },
        Command::Pages {
            folders: vec![java.clone()],
            out: Some(new.0.join("src")),
        },
    ] {
        let report = cli::run(&command).unwrap();
        if let Some((notes, modules)) = report.split_once("Declare their modules, in main.rs or lib.rs") {
            let modules: Vec<&str> = modules.lines().skip(1).collect();
            new.write("src/mod.rs", &format!("{}\n", modules.join("\n")));
            let notes = notes.replace(&format!("{}/", java.display()), "");
            new.write("src/notes.txt", &notes.replace(&format!("{}/", new.0.display()), ""));
        }
    }
    let kept = clinic_folder().join("src");
    if std::env::var("BAILS_CLINIC").is_ok_and(|does| does == "write") {
        let _ = fs::remove_dir_all(&kept);
        let mut written = Vec::new();
        files(&new.0.join("src"), "", &mut written);
        for (file, holds) in written {
            let file = kept.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, holds).unwrap();
        }
    }
    let (mut written, mut expected) = (Vec::new(), Vec::new());
    files(&new.0.join("src"), "", &mut written);
    files(&kept, "", &mut expected);
    let names = |files: &[(String, String)]| files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&written), names(&expected));
    for ((name, written), (_, expected)) in written.iter().zip(&expected) {
        assert_eq!(written, expected, "{name}");
    }
}

/// The pages are mounted where the skeletons say, and each says what to write first.
#[tokio::test]
async fn the_pages_are_mounted_and_say_what_is_to_do() {
    let app = App::builder()
        .mount::<PetsPage>("/")
        .mount::<PetPage>("/pets/{id}")
        .mount::<MainPage>("/visits/{day?}")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<PetsPage>(()).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.assert_contains("PetsPage.java:");
    tester.start::<PetPage>(PetParams { id: 1 }).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    // Who may open the page is asked before anything else, and nobody may until it is written.
    let params = MainParams {
        day: Some("today".to_owned()),
        shown: None,
    };
    tester.start::<MainPage>(params).await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    tester.assert_contains("AuthorizeInstantiation");
}

const ONE: &[(&str, &str)] = &[
    (
        "java/shop/OrderPage.java",
        "package shop;\nclass OrderPage extends WebPage {\n    OrderPage() {\n        add(new Label(\"total\", \"9\"));\n    }\n}\n",
    ),
    ("java/shop/OrderPage.html", "<p wicket:id=\"total\"></p>\n"),
];

/// Without `--out` it says what it would write, and writes nothing.
#[test]
fn nothing_is_written_without_a_folder() {
    let folder = Folder::of("dry", ONE);
    let said = folder.pages(None).unwrap();
    assert!(said.last().unwrap().contains("1 skeletons can be written"), "{said:#?}");
    let mut found = Vec::new();
    files(&folder.0, "", &mut found);
    assert_eq!(found.len(), ONE.len(), "{found:#?}");
}

/// One file that is there already stops the whole of it, before anything is written.
#[test]
fn a_file_that_is_there_is_never_written_over() {
    let folder = Folder::of("kept", ONE);
    folder.write(
        "java/shop/BillPage.java",
        "package shop; class BillPage extends WebPage {}",
    );
    folder.write("java/shop/BillPage.html", "<p></p>");
    folder.templates("src");
    folder.write("src/order.rs", "// mine");
    let said = folder.pages(Some("src")).unwrap_err();
    assert!(said.contains("src/order.rs"), "{said}");
    assert_eq!(folder.read("src/order.rs"), "// mine");
    assert!(!folder.0.join("src/bill.rs").exists());
}

/// A template a person changed in the folder of the new files is the one the skeleton is for.
#[test]
fn a_changed_template_is_read_where_it_is() {
    let folder = Folder::of("changed", ONE);
    folder.templates("src");
    folder.write("src/order.html", "<p bails:id=\"total\"></p><p bails:id=\"tax\"></p>\n");
    let said = folder.pages(Some("src")).unwrap();
    assert!(
        said.iter().any(|line| line.contains("nothing creates `tax`")),
        "{said:#?}"
    );
    let rust = folder.read("src/order.rs");
    assert!(
        rust.contains("total: Label::new(") && rust.contains("tax: Container::empty()"),
        "{rust}"
    );
}

/// Java that is not Java, is too deep or too large is said, and the other pages are written.
#[test]
fn hostile_java_is_a_note() {
    let folder = Folder::of("hostile", ONE);
    let hostile = [
        (
            "Open",
            "class OpenPage extends WebPage { OpenPage() { add(new Label(\"a\"".to_owned(),
        ),
        (
            "Text",
            "class TextPage extends WebPage { String a = \"never closed; }".to_owned(),
        ),
        (
            "Deep",
            format!("class DeepPage extends WebPage {{ int a = {}; }}", "(".repeat(100_000)),
        ),
        (
            "Huge",
            format!("class HugePage extends WebPage {{ /*{}*/ }}", "x".repeat(2 << 20)),
        ),
        ("Bytes", "\0\u{1}\u{fffd}}}}{{{ class class class".to_owned()),
        ("Empty", String::new()),
    ];
    for (name, java) in &hostile {
        folder.write(&format!("java/shop/{name}Page.java"), java);
        folder.write(&format!("java/shop/{name}Page.html"), "<p wicket:id=\"a\"></p>");
    }
    folder.write("java/shop/NestedPage.java", "class NestedPage extends WebPage {}");
    folder.write("java/shop/NestedPage.html", &"<div wicket:id=\"a\">".repeat(20_000));
    let begun = std::time::Instant::now();
    let said = folder.pages(Some("src")).unwrap();
    assert!(begun.elapsed().as_secs() < 20, "it took {:?}", begun.elapsed());
    for (name, _) in &hostile {
        assert!(
            said.iter().any(|line| line.contains(&format!("{name}Page."))),
            "{name}: {said:#?}"
        );
    }
    assert!(
        said.iter().any(|line| line.contains("nested.html:1:1: no skeleton")),
        "{said:#?}"
    );
    assert!(folder.0.join("src/order.rs").exists());
}

/// Names that Rust or the folder has a use for already.
#[test]
fn odd_names_become_names_of_rust() {
    let page = |class: &str| format!("class {class} extends WebPage {{}}");
    let folder = Folder::new("names");
    for (path, class) in [
        ("main/MainPage", "MainPage"),
        ("mod/TypePage", "TypePage"),
        ("shop-2/ModPage", "ModPage"),
        ("x/LibPage", "LibPage"),
    ] {
        folder.write(&format!("java/{path}.java"), &page(class));
        folder.write(&format!("java/{path}.html"), "<p></p>");
    }
    let said = folder.pages(Some("src")).unwrap();
    let modules = [
        "#[path = \"main/mod.rs\"]",
        "pub mod main;",
        "pub mod r#mod;",
        "#[path = \"shop-2/mod.rs\"]",
        "pub mod shop_2;",
        "pub mod x;",
    ];
    assert!(said.ends_with(&modules.map(str::to_owned)), "{said:#?}");
    assert_eq!(folder.read("src/main/mod.rs"), "pub mod main_page;\n");
    assert_eq!(folder.read("src/mod/mod.rs"), "pub mod type_page;\n");
    assert_eq!(folder.read("src/shop-2/mod.rs"), "pub mod mod_page;\n");
    assert_eq!(folder.read("src/x/mod.rs"), "pub mod lib_page;\n");
}

/// The state of a panel that only fields of Java are in is read by no component yet, which Rust warns of (#35).
#[test]
fn a_state_that_no_component_reads_yet_is_no_warning() {
    let folder = Folder::of(
        "state-not-read",
        &[
            (
                "java/a/CountPanel.java",
                "public class CountPanel extends Panel { private int count;\n public CountPanel(String id) { super(id); } }",
            ),
            ("java/a/CountPanel.html", "<wicket:panel>x</wicket:panel>"),
        ],
    );
    folder.templates("src");
    folder.pages(Some("src")).unwrap();
    let written = folder.read("src/count_panel.rs");
    assert!(
        written.contains("    _state: impl Lens<S, Target = CountPanelState>"),
        "{written}"
    );
}

/// What a skeleton has no place for is said, and is behind a `todo!()` where a component would be.
#[test]
fn what_is_not_known_is_never_guessed() {
    let folder = Folder::of(
        "unknown",
        &[
            (
                "java/a/FramePage.java",
                "class FramePage extends WebPage { FramePage() { add(new Table(\"menu\")); } }",
            ),
            ("java/a/FramePage.html", "<p wicket:id=\"menu\"></p><wicket:child/>"),
            (
                "java/a/HomePage.java",
                "class HomePage extends FramePage { static final String ID = \"b\";\n HomePage() { add(new Label(ID, \"b\"));\n add(new BookmarkablePageLink<Void>(\"go\", GonePage.class)); } }",
            ),
            (
                "java/a/HomePage.html",
                "<wicket:extend><p wicket:id=\"b\"></p><a wicket:id=\"go\"></a></wicket:extend>",
            ),
            ("java/a/EdgeBorder.java", "class EdgeBorder extends Border {}"),
            (
                "java/a/EdgeBorder.html",
                "<wicket:border><wicket:body/></wicket:border>",
            ),
            ("java/a/OwnPage.java", "class OwnPage extends Base {}"),
            ("java/a/OwnPage.html", "<p></p>"),
            ("java/a/LostPage.html", "<p wicket:id=\"a\"></p>"),
        ],
    );
    let said = folder.pages(None).unwrap();
    for part in [
        "java/a/FramePage.java:1:53: the Table `menu` has no skeleton",
        "nothing creates `b`, with its id written as a string, in `HomePage`",
        "java/a/HomePage.java:3:6: the BookmarkablePageLink `go` links to `GonePage`, which has no skeleton",
        "java/a/EdgeBorder.java:1:",
        "java/a/OwnPage.java:1:",
        "java/a/LostPage.html:1:1: no skeleton",
    ] {
        assert!(said.iter().any(|line| line.contains(part)), "{part}: {said:#?}");
    }
}

/// `docs/converting-an-application.md` shows what the command says and writes of the application it converts.
#[test]
fn the_skeleton_of_the_document_is_the_one_written() {
    let document = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/converting-an-application.md");
    let document = fs::read_to_string(document).unwrap();
    let blocks = |start: &str| -> Vec<String> {
        let start = format!("```{start}");
        let blocks = document.split(&start).skip(1);
        blocks
            .map(|block| block.split("```").next().unwrap().to_owned())
            .collect()
    };
    let folder = Folder::new("document");
    for template in blocks("xml\n<!-- ") {
        let (name, html) = template.split_once(" -->\n").unwrap();
        folder.write(&format!("java/{name}"), html);
    }
    for java in blocks("java\n") {
        let (_, class) = java.split_once("class ").unwrap();
        let class = class.split(' ').next().unwrap();
        folder.write(&format!("java/com/acme/helpdesk/{class}.java"), &java);
    }
    folder.templates("src");
    let said = folder.pages(Some("src")).unwrap().join("\n") + "\n";
    let said = said.replace("java/com", "../helpdesk-wicket/src/main/java/com");
    assert!(document.contains(&format!("```text\n{said}```")), "{said}");
    let shown = blocks("rust,ignore,generated\nimpl Page for ");
    assert_eq!(shown.len(), 1);
    let written = folder.read("src/ticket.rs");
    assert!(written.ends_with(&format!("impl Page for {}", shown[0])), "{written}");
}

/// What the command says and writes of `files`, each a class of the package `shop` by its name; a template holds `ids`.
struct Shop {
    folder: Folder,
    said: String,
}

impl Shop {
    fn of(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = Folder::new(name);
        for (file, holds) in files {
            folder.write(&format!("java/shop/{file}"), holds);
        }
        folder.templates("src");
        let said = folder.pages(Some("src")).unwrap().join("\n");
        Self { folder, said }
    }

    /// The page `TwoPage` with a link `del` that `constructor` makes, in a class whose other members are `more`.
    fn link(name: &str, constructor: &str, more: &str) -> String {
        let java = format!("class TwoPage extends WebPage {{\nTwoPage() {{\n{constructor}\n}}\n{more}\n}}");
        let html = r##"<a wicket:id="del" href="#">x</a>"##;
        let shop = Self::of(name, &[("TwoPage.java", &java), ("TwoPage.html", html)]);
        shop.two()
    }

    fn two(&self) -> String {
        self.folder.read("src/two.rs")
    }

    /// What the `access` of `TwoPage` says.
    fn access(&self) -> String {
        let two = self.two();
        two.split_once("fn access(")
            .map_or_else(String::new, |(_, access)| access.to_owned())
    }
}

/// What the closures given to `call` say in `rust`.
fn closed(rust: &str, call: &str) -> String {
    let call = format!(".{call}(");
    let calls = rust.split(&call).skip(1);
    let todos = calls.map(|call| call.split("\")").next().unwrap());
    todos.collect::<Vec<_>>().join("\n")
}

#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part}: {text}");
    }
}

const TWO: (&str, &str) = ("TwoPage.html", "<p>x</p>");

/// A class without a template of its own restricts the pages that extend it.
#[test]
fn a_restriction_of_a_parent_without_a_template_is_asked() {
    let parent = "@RolesAllowed(\"ADMIN\") @Audited\nabstract class RolePage extends WebPage {}";
    let two = ("TwoPage.java", "class TwoPage extends RolePage {}");
    let shop = Shop::of("parent", &[("RolePage.java", parent), two, TWO]);
    has(&shop.access(), &["RolePage.java:1: `@RolesAllowed` of `RolePage`"]);
    has(&shop.said, &["RolePage.java:1:24: `@Audited` of `RolePage`"]);
}

#[test]
fn whatever_restricts_a_page_is_its_access() {
    for annotation in [
        "RolesAllowed(\"A\")",
        "Secured(\"A\")",
        "PreAuthorize(\"hasRole('A')\")",
        "DenyAll",
        "RequiresRoles(\"A\")",
        "RequiresPermissions(\"a\")",
        "javax.annotation.security.RolesAllowed(\"A\")",
        "Bosses",
    ] {
        let java = format!("@{annotation} class TwoPage extends WebPage {{}}");
        // An annotation of the application's own, by what it is annotated with itself.
        let own = ("Bosses.java", "@RolesAllowed(\"BOSS\") public @interface Bosses {}");
        let shop = Shop::of("restricts", &[("TwoPage.java", &java), own, TWO]);
        let name = annotation.split('(').next().unwrap();
        has(&shop.access(), &[&format!("TwoPage.java:1: `@{name}` of `TwoPage`")]);
    }
    let java = "class TwoPage extends WebPage { @Secured(\"A\") TwoPage() {} @Secured(\"B\") void save() {} }";
    let shop = Shop::of("restricts", &[("TwoPage.java", java), TWO]);
    has(&shop.access(), &["`@Secured` of the constructor of `TwoPage`"]);
    has(&shop.said, &["TwoPage.java:1:60: `@Secured` of save"]);
}

#[test]
fn a_restriction_of_a_package_is_that_of_its_pages() {
    let package = ("package-info.java", "@AuthorizeInstantiation(\"ADMIN\")\npackage shop;");
    let two = ("TwoPage.java", "package shop; class TwoPage extends WebPage {}");
    let shop = Shop::of("package", &[package, two, TWO]);
    let expected = "package-info.java:1: `@AuthorizeInstantiation` of the package of `TwoPage`";
    has(&shop.access(), &[expected]);
    // A panel of a restricted package, in a page of another.
    let shop = Shop::of(
        "package-panel",
        &[
            (
                "boss/package-info.java",
                "@AuthorizeInstantiation(\"ADMIN\") package shop.boss;",
            ),
            (
                "boss/PayPanel.java",
                "package shop.boss; class PayPanel extends Panel {}",
            ),
            ("boss/PayPanel.html", "<wicket:panel>x</wicket:panel>"),
            (
                "TwoPage.java",
                "package shop; import shop.boss.PayPanel; class TwoPage extends WebPage { TwoPage() { add(new PayPanel(\"pay\")); } }",
            ),
            ("TwoPage.html", "<p wicket:id=\"pay\"></p>"),
        ],
    );
    has(&closed(&shop.two(), "visible_when"), &["of the package of `PayPanel`"]);
}

#[test]
fn every_restriction_of_a_page_and_its_parents_is_named() {
    let shop = Shop::of(
        "all",
        &[
            (
                "RolePage.java",
                "@AuthorizeInstantiation(\"A\") class RolePage extends WebPage {}",
            ),
            (
                "TwoPage.java",
                "@AuthorizeInstantiation(\"B\") class TwoPage extends RolePage {}",
            ),
            TWO,
        ],
    );
    has(&shop.access(), &["of `TwoPage`", "of `RolePage`"]);
}

#[test]
fn every_reason_to_hide_or_disable_a_component_is_named() {
    let link = "@AuthorizeAction(action = Action.RENDER, roles = \"A\") class DelLink extends Link<Void> {
        DelLink(String id) { super(id); setVisible(isBoss()); }
        public boolean isVisible() { return a(); }
        protected void onConfigure() { b(); }
        public boolean isEnabled() { return c(); }
    }";
    let two = "class TwoPage extends WebPage { TwoPage() {
        DelLink del = new DelLink(\"del\") { public boolean isVisible() { return super.isVisible() && d(); } };
        add(del.setVisibilityAllowed(isAdmin()));
        del.setEnabled(isOpen());
        del.setEnabled(isDay());
    } }";
    let html = "<a wicket:id=\"del\" href=\"#\">x</a>";
    let shop = Shop::of(
        "reasons",
        &[("DelLink.java", link), ("TwoPage.java", two), ("TwoPage.html", html)],
    );
    has(
        &closed(&shop.two(), "visible_when"),
        &[
            "TwoPage.java:2: isVisible of",
            "DelLink.java:3: isVisible of",
            "DelLink.java:4: onConfigure of",
            "TwoPage.java:3: `setVisibilityAllowed(isAdmin())`",
            "DelLink.java:2: `setVisible(isBoss())`",
            "DelLink.java:1: `@AuthorizeAction` of",
        ],
    );
    has(
        &closed(&shop.two(), "enabled_when"),
        &[
            "DelLink.java:5: isEnabled of",
            "`setEnabled(isOpen())`",
            "`setEnabled(isDay())`",
        ],
    );
}

/// A component that is not always there says when; each of these showed it to all once.
#[test]
fn a_component_made_or_added_under_a_condition_is_not_shown() {
    let made = "new Link<Void>(\"del\") { public void onClick() { if (x) return; } }";
    let field = format!("Link<Void> del = {made};");
    let method = format!("void boss() {{ add({made}); }}");
    for (constructor, more, line, word) in [
        (format!("if (isAdmin()) {{\nadd({made}); }}"), "", 3, "if"),
        (format!("if (isAdmin())\nadd({made});"), "", 3, "if"),
        (format!("if (a) {{ b(); }}\nelse {{ add({made}); }}"), "", 4, "else"),
        (format!("switch (role) {{ case 1: add({made}); }}"), "", 3, "switch"),
        (format!("if (!isAdmin()) return;\nadd({made});"), "", 3, "return"),
        (format!("if (!isAdmin()) {{ return; }}\nadd({made});"), "", 3, "return"),
        (format!("add(isAdmin() ? {made} : null);"), "", 3, "?"),
        (format!("{field}\nif (isAdmin()) add(del);"), "", 4, "if"),
        (
            format!("{field}\nif (isAdmin()) add(del.setOutputMarkupId(true));"),
            "",
            4,
            "if",
        ),
        (format!("{field}\nadd(isAdmin() ? del : null);"), "", 4, "?"),
        ("if (isAdmin()) add(del);".to_owned(), field.as_str(), 3, "if"),
        ("if (isAdmin()) this.add(this.del);".to_owned(), field.as_str(), 3, "if"),
        ("if (isAdmin()) boss();".to_owned(), method.as_str(), 3, "if"),
        (
            "if (isAdmin()) more(); } void more() { boss();".to_owned(),
            method.as_str(),
            3,
            "if",
        ),
        (format!("user.ifPresent(u -> add({made}));"), "", 3, "ifPresent"),
    ] {
        let two = Shop::link("condition", &constructor, more);
        let when = if word == "return" { "after" } else { "under" };
        let expected = format!("TwoPage.java:{line}: `del` is added {when} this `{word}`");
        assert!(
            closed(&two, "visible_when").contains(&expected),
            "{constructor}\n{more}\n{two}"
        );
    }
    // Those around it too, each.
    let two = Shop::link("condition", &format!("if (a)\nif (b)\nadd({made});"), "");
    has(&closed(&two, "visible_when"), &["TwoPage.java:3:", "TwoPage.java:4:"]);
    // One taken out again.
    for (taken, more) in [
        ("if (!isAdmin()) remove(del);", ""),
        ("if (!isAdmin()) remove(\"del\");", ""),
        ("if (!isAdmin()) del.remove();", ""),
        ("if (!isAdmin()) del.replaceWith(other);", ""),
    ] {
        let two = Shop::link("condition", &format!("{field} add(del);\n{taken}"), more);
        has(&closed(&two, "visible_when"), &["TwoPage.java:4: `re"]);
    }
}

/// A second `visible_when` would take the place of the first, and show the component once only that is written.
#[test]
fn a_component_without_a_skeleton_names_its_restrictions_with_it() {
    let two = Shop::link(
        "one",
        "if (isAdmin())\nadd(new Clock(\"del\").setVisible(isDay()));",
        "",
    );
    assert_eq!(two.matches("visible_when").count(), 1, "{two}");
    has(
        &closed(&two, "visible_when"),
        &[
            "the Clock `del` has no skeleton",
            "`setVisible(isDay())`",
            "under this `if`",
        ],
    );
}

#[test]
fn a_component_that_is_always_there_is_shown() {
    let made = "new Link<Void>(\"del\") { public void onClick() { if (x) { return; } y(); } }";
    for constructor in [
        format!("if (a) {{ b(); }} add({made});"),
        format!("if (a) b(); add({made});"),
        format!("if (a) {{ b(); }} else {{ c(); }}\nadd({made});"),
        format!("int a = b ? 1 : 2; add({made});"),
        format!("for (int i = 0; i < 3; i++) {{ b(i); }} add({made});"),
        format!("Class<? extends Page> a = b(c ? 1 : 2, d); add(new Label(\"no\", a ? \"b\" : \"c\"), {made});"),
        format!("List<?> a = b(); Map<String, ?> c = d(); add({made});"),
        format!("run(() -> {{ if (a) return; b(); }}); add({made});"),
        format!("if (a) throw new AbortWithHttpErrorCodeException(404); add({made});"),
    ] {
        let two = Shop::link("always", &constructor, "");
        assert_eq!(closed(&two, "visible_when"), "", "{constructor}\n{two}");
    }
}

/// Rights that no class of a page tells are said once for each file that gives them.
#[test]
fn rights_given_elsewhere_are_a_note() {
    let two = ("TwoPage.java", "class TwoPage extends WebPage {}");
    for (java, at) in [
        (
            "import a.MetaDataRoleAuthorizationStrategy;\nclass App { void init() {\nMetaDataRoleAuthorizationStrategy.authorize(TwoPage.class, \"A\"); } }",
            "3:1: `MetaDataRoleAuthorizationStrategy`",
        ),
        (
            "class App { void init() {\ngetSecuritySettings().setAuthorizationStrategy(s); } }",
            "2:23: `setAuthorizationStrategy`",
        ),
        (
            "class App implements IAuthorizationStrategy {}",
            "1:22: `IAuthorizationStrategy`",
        ),
    ] {
        let shop = Shop::of("elsewhere", &[("App.java", java), two, TWO]);
        has(
            &shop.said,
            &[&format!("App.java:{at}: the rights it gives are in no skeleton")],
        );
    }
}

/// What a page extends says what it may, and may not be there or not be read.
#[test]
fn a_parent_that_is_not_read_is_a_note() {
    let two = ("TwoPage.java", "class TwoPage extends RolePage {}");
    let shop = Shop::of("away", &[two, TWO]);
    has(
        &shop.said,
        &["TwoPage.java:1:7: it extends `RolePage`, which is not in these folders"],
    );
    let shop = Shop::of(
        "unread",
        &[
            ("RolePage.java", "@DenyAll class RolePage extends WebPage { ( }"),
            two,
            TWO,
        ],
    );
    has(
        &shop.said,
        &["RolePage.java:1:", "what it says, of rights too, is in no skeleton"],
    );
    // A layout without components has no file, and what it does is said still.
    let base = "class BasePage extends WebPage {\n@Override protected void onConfigure() { check(); } }";
    let html = "<wicket:child/>";
    let two = ("TwoPage.java", "class TwoPage extends BasePage {}");
    let extends = ("TwoPage.html", "<wicket:extend>x</wicket:extend>");
    let shop = Shop::of(
        "layout",
        &[("BasePage.java", base), ("BasePage.html", html), two, extends],
    );
    has(&shop.said, &["BasePage.java:2:26: onConfigure of `BasePage`"]);
}

/// What Wicket's own fields do without the page saying so: a password is required, and is not kept, and the fields of an
/// address check it.
#[test]
fn what_a_field_does_by_itself_is_not_lost() {
    let java = "class TwoPage extends WebPage { TwoPage() {
        add(new PasswordTextField(\"secret\"));
        add(new PasswordTextField(\"again\").setRequired(false));
        add(new EmailTextField(\"mail\"));
        add(new UrlTextField(\"site\", Model.of(\"\")));
        add(new LocalDateTextField(\"day\", \"yyyy-MM-dd\"));
    } }";
    let ids = ["secret", "again", "mail", "site", "day"];
    let html: String = ids.iter().map(|id| format!("<input wicket:id=\"{id}\">")).collect();
    let shop = Shop::of("fields", &[("TwoPage.java", java), ("TwoPage.html", &html)]);
    has(
        &shop.two(),
        &[
            "#[serde(skip)]\n    pub secret: String,",
            "#[serde(skip)]\n    pub again: String,",
            "    pub mail: String,",
            "secret: PasswordField::new(lens!(TwoState => secret)),",
            "again: PasswordField::new(lens!(TwoState => again)).optional(),",
        ],
    );
    assert!(!shop.two().contains("#[serde(skip)]\n    pub mail"), "{}", shop.two());
    has(
        &shop.said,
        &[
            "Wicket's `EmailTextField` checks its value: add the validator `Email`",
            "Wicket's `UrlTextField` checks its value: add the validator `Url`",
            "write a `TextField` of a `chrono::NaiveDate`",
        ],
    );
}

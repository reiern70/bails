//! A small shop, converted: its layout found through its classes, its templates and texts named and written, and what
//! is left told.

use std::fs;
use std::path::{Path, PathBuf};

use bails_convert::cli::{self, Command};
use bails_convert::templates;

/// A folder of the test's own, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("bails-convert-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, file: &str, content: impl AsRef<[u8]>) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shop(name: &str) -> Folder {
    let shop = Folder::new(name);
    shop.write(
        "java/com/shop/BasePage.java",
        "public class BasePage extends WebPage {}",
    );
    shop.write(
        "java/com/shop/orders/OrderPage.java",
        "import com.shop.BasePage; public class OrderPage extends SignedIn { }",
    );
    shop.write(
        "java/com/shop/orders/SignedIn.java",
        "import com.shop.BasePage; abstract class SignedIn extends BasePage { }",
    );
    shop.write(
        "resources/com/shop/BasePage.html",
        "<!DOCTYPE html>\n<html><head><title>Shop</title></head><body>\n<wicket:child/>\n</body></html>\n",
    );
    shop.write(
        "resources/com/shop/orders/OrderPage.html",
        "<html><body>\n<wicket:extend>\n<h1 wicket:id=\"name\">A</h1>\n</wicket:extend>\n</body></html>\n",
    );
    shop.write("resources/com/shop/static/about.html", "<p>About</p>");
    shop.write("resources/target/Old.html", "<b wicket:id=\"old\"></b>");
    shop
}

fn templates_of(shop: &Folder, out: Option<&PathBuf>) -> Command {
    Command::Templates {
        folders: vec![shop.0.join("java"), shop.0.join("resources")],
        out: out.cloned(),
    }
}

/// Runs the converter of texts on `shop`, and gives the lines of its report, each file without the shop's folder.
fn texts_of(shop: &Folder, out: Option<&str>) -> Result<Vec<String>, String> {
    let report = cli::run(&Command::Texts {
        folders: vec![shop.0.join("java"), shop.0.join("resources")],
        out: out.map(|out| shop.0.join(out)),
        language: "en".to_owned(),
    })?;
    let folder = format!("{}/", shop.0.display());
    Ok(report.lines().map(|line| line.replace(&folder, "")).collect())
}

fn assert_lines(lines: &[String], expected: &[&str]) {
    assert_eq!(lines.len(), expected.len(), "{lines:#?}");
    for (line, expected) in lines.iter().zip(expected) {
        assert!(line.contains(expected), "{line}\n{expected}");
    }
}

#[test]
fn a_page_extends_the_layout_of_its_class_and_bails_reads_both() {
    let shop = shop("layout");
    let out = shop.0.join("templates");
    let report = cli::run(&templates_of(&shop, Some(&out))).unwrap();
    assert_eq!(
        report,
        format!(
            "Wrote 2 templates into {}, 2 of them with nothing left to do; 1 other .html files are no templates.\n",
            out.display()
        )
    );
    assert_eq!(
        shop.read("templates/orders/order.html"),
        "<html><body>\n<bails:extend layout=\"../base.html\">\n<h1 bails:id=\"name\">A</h1>\n</bails:extend>\n\
         </body></html>\n"
    );
    assert!(shop.read("templates/base.html").contains("<bails:child/>"));

    let again = cli::run(&templates_of(&shop, Some(&out))).unwrap_err();
    assert!(again.contains("already there: nothing was written"), "{again}");
}

#[test]
fn what_is_left_is_told_with_its_file_and_place_and_nothing_is_written_without_out() {
    let shop = shop("left");
    shop.write("java/com/shop/Bad.html", "<b wicket:id=\"a\"");
    shop.write("java/com/shop/Latin.html", b"<b wicket:id=\"a\">\xf1</b>");
    shop.write(
        "java/com/shop/BasePage_es.html",
        "<body>\n<p wicket:id=\"a\">x\n</body>",
    );
    let report = cli::run(&templates_of(&shop, None)).unwrap();
    let lines: Vec<&str> = report.lines().collect();
    let expected = [
        "Bad.html:1:1: not converted: ",
        "Latin.html:1:1: not converted: it is not UTF-8",
        "BasePage_es.html:1:1: it is `base.html` for a language",
        "base_page_es.html:3:1: #[template] refuses it: </body> closes <p> of line 2",
        "3 templates can be converted, 2 of them with nothing left to do; 2 cannot; 1 other",
    ];
    assert_eq!(lines.len(), expected.len(), "{report}");
    for (line, expected) in lines.iter().zip(expected) {
        assert!(line.contains(expected), "{line}\n{expected}");
    }
    assert!(!shop.0.join("templates").exists());
}

#[test]
fn a_folder_that_is_not_there_is_an_error() {
    let error = templates::convert(&[Path::new("/no/such/folder").to_owned()]).unwrap_err();
    assert!(error.contains("cannot read /no/such/folder"), "{error}");
}

#[cfg(unix)]
#[test]
fn links_are_neither_followed_nor_written_through() {
    let shop = shop("links");
    shop.write("secret.txt", "secret");
    std::os::unix::fs::symlink(shop.0.join("java"), shop.0.join("resources/loop")).unwrap();
    let out = shop.0.join("templates");
    fs::create_dir_all(&out).unwrap();
    std::os::unix::fs::symlink(shop.0.join("nowhere"), out.join("base.html")).unwrap();
    assert!(
        cli::run(&templates_of(&shop, Some(&out)))
            .unwrap_err()
            .contains("already there")
    );
    assert!(!shop.0.join("nowhere").exists());
}

#[test]
fn texts_are_named_after_their_templates_and_the_application_s_after_their_language() {
    let shop = shop("texts");
    shop.write(
        "java/com/shop/ShopApplication.java",
        "public class ShopApplication extends WebApplication {}",
    );
    shop.write(
        "java/com/shop/ShopApplication.properties",
        "Required=${label} is needed.\n",
    );
    shop.write(
        "java/com/shop/ShopApplication_es.properties",
        b"Required=Falta ${label}, se\xf1or.\n",
    );
    shop.write(
        "java/com/shop/orders/OrderPage.properties",
        "# Shown first\npage.title=Order\n\nform.name.Required=Your \\\n    name?\n",
    );
    shop.write(
        "resources/com/shop/orders/OrderPage_pt_BR.utf8.properties",
        "page.title=Pedido é\n",
    );
    shop.write(
        "resources/com/shop/orders/OrderPage_iw.properties.xml",
        "<properties><entry key=\"page.title\">\u{5d4}</entry></properties>",
    );
    shop.write("resources/log4j.properties", "a=b");

    let lines = texts_of(&shop, Some("texts")).unwrap();
    assert_eq!(
        lines,
        [
            "Wrote 5 files of texts into texts, 5 of them with nothing left to do; 6 texts in all; 1 other .properties files are of no class."
        ]
    );
    for (file, expected) in [
        ("en.ftl", "required = { $label } is needed.\n"),
        ("es.ftl", "required = Falta { $label }, señor.\n"),
        (
            "en/order.ftl",
            "# Shown first\npage-title = Order\n\nform-name-required = Your name?\n",
        ),
        ("pt-BR/order.ftl", "page-title = Pedido é\n"),
        ("he/order.ftl", "page-title = \u{5d4}\n"),
    ] {
        assert_eq!(shop.read(&format!("texts/{file}")), expected, "{file}");
    }

    let again = texts_of(&shop, Some("texts")).unwrap_err();
    assert!(again.contains("already there: nothing was written"), "{again}");
}

#[test]
fn texts_left_to_do_are_told_with_their_file_and_place() {
    let shop = shop("texts-left");
    let page = "java/com/shop/orders/OrderPage";
    shop.write(
        &format!("{page}.properties"),
        "a.b=One\na-b=Two\na_b=By {0}\na_b=By ${who}\nc=Three\n",
    );
    shop.write(&format!("{page}.properties.xml"), "<properties/>");
    shop.write(&format!("{page}_en.properties"), "c=3\n");
    shop.write(&format!("{page}_en_CA.properties"), "c=3, eh\n");
    shop.write(&format!("{page}_mobile_es.properties"), "c=3\n");
    shop.write("java/com/shop/BasePage.properties", "a=\\u12\n");
    shop.write(
        "java/com/shop/orders/SignedIn.properties",
        "user=Your name\nañejo=Aged\n",
    );
    shop.write("java/ValidationMessages.properties", "a=b\n");
    // Another template of the same name, in another folder.
    shop.write("java/com/shop/returns/OrderPage.html", "<b wicket:id=\"a\"></b>");
    shop.write("java/com/shop/returns/OrderPage.properties", "c=Return\n");

    let lines = texts_of(&shop, Some("texts")).unwrap();
    let expected = [
        "java/ValidationMessages.properties:1:1: not converted: no Java class nor template of its name",
        "java/com/shop/BasePage.properties:1:3: not converted: `\\u` without its four digits",
        "OrderPage.properties.xml:1:1: not converted: Wicket reads ",
        "OrderPage_mobile_es.properties:1:1: not converted: `_mobile_es` is no language alone",
        "OrderPage_en_CA.properties:1:1: a text that `en-CA` lacks is looked up in the default language, not in `en`",
        "OrderPage.properties:2:1: `a-b` is `a-b` in Bails, and so is `a.b` of line 1, another text",
        "OrderPage.properties:3:1: `a_b` is in line 4 again, which Java takes",
        "OrderPage.properties:5:1: `c` is another text in ",
        "returns/OrderPage.properties:1:1: Bails finds texts by the name of the template's file alone",
        "SignedIn.properties:1:1: its class has no template",
        "SignedIn.properties:2:1: `añejo` is `a-ejo`: a key has the letters and digits of ASCII alone",
        "Wrote 4 files of texts into ",
    ];
    assert_lines(&lines, &expected);
    assert_eq!(
        shop.read("texts/en/order.ftl"),
        "c = 3\n\na-b = One\na_b = By { $who }\n"
    );
    assert_eq!(shop.read("texts/en/returns_order.ftl"), "c = Return\n");
    assert_eq!(shop.read("texts/en/signed_in.ftl"), "user = Your name\na-ejo = Aged\n");
    assert_eq!(shop.read("texts/en-CA/order.ftl"), "c = 3, eh\n");
}

#[cfg(unix)]
#[test]
fn texts_are_neither_read_nor_written_through_links() {
    let shop = shop("texts-links");
    shop.write("java/com/shop/BasePage.properties", "a=b\n");
    shop.write("elsewhere/BasePage_es.properties", "a=secret\n");
    std::os::unix::fs::symlink(
        shop.0.join("elsewhere/BasePage_es.properties"),
        shop.0.join("java/com/shop/BasePage_es.properties"),
    )
    .unwrap();
    fs::create_dir_all(shop.0.join("texts")).unwrap();
    std::os::unix::fs::symlink(shop.0.join("elsewhere"), shop.0.join("texts/en")).unwrap();
    let error = texts_of(&shop, Some("texts")).unwrap_err();
    assert!(error.contains("texts/en is a link: nothing was written"), "{error}");
    assert!(!shop.0.join("elsewhere/base.ftl").exists());
    assert_eq!(texts_of(&shop, None).unwrap().len(), 1);
}

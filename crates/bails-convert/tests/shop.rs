//! A small shop, converted: its layout found through its classes, its files named and written, and what is left told.

use std::fs;
use std::path::{Path, PathBuf};

use bails_convert::{cli, templates};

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

fn folders(shop: &Folder) -> [PathBuf; 2] {
    [shop.0.join("java"), shop.0.join("resources")]
}

#[test]
fn a_page_extends_the_layout_of_its_class_and_bails_reads_both() {
    let shop = shop("layout");
    let out = shop.0.join("templates");
    let report = cli::run(&folders(&shop), Some(&out)).unwrap();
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

    let again = cli::run(&folders(&shop), Some(&out)).unwrap_err();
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
    let report = cli::run(&folders(&shop), None).unwrap();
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
        cli::run(&folders(&shop), Some(&out))
            .unwrap_err()
            .contains("already there")
    );
    assert!(!shop.0.join("nowhere").exists());
}

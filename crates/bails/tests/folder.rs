//! The files of a folder served by the rest of a path (#1129), and nothing else of the disk.

use std::fs;
use std::path::PathBuf;

use bails::folder::Folder;
use bails::{Answer, App, ErrorKind, Mode, Resource, ResourceContext, Result};
use bails_test::{StatusCode, Tester};
use http::header::{IF_MODIFIED_SINCE, LAST_MODIFIED};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct FilePath {
    path: String,
}

struct Files;

impl Resource for Files {
    type Params = FilePath;

    async fn respond(params: FilePath, cx: &ResourceContext<'_>) -> Result<Answer> {
        cx.extension::<Folder>()
            .expect("the test gives one")
            .answer(&params.path)
    }
}

/// A folder `served` of the test's own, next to a file that is not to be served, deleted at the end.
struct Disk(PathBuf);

impl Disk {
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("bails-folder-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let served = root.join("served");
        fs::create_dir_all(served.join("guide/.git")).unwrap();
        fs::write(root.join("secret.txt"), "secret").unwrap();
        fs::write(served.join("guide/a b.html"), "<p>guide</p>").unwrap();
        fs::write(served.join("guide/.git/config"), "hidden").unwrap();
        fs::write(served.join(".env"), "hidden").unwrap();
        fs::write(served.join("data.XYZ"), "bytes").unwrap();
        Self(root)
    }

    fn folder(&self) -> Folder {
        Folder::new(self.0.join("served"))
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tester(folder: Folder) -> Tester {
    let app = App::builder()
        .mode(Mode::Production)
        .mount_resource::<Files>("/files/{path*}")
        .build();
    Tester::new(app).with_extension(folder)
}

#[tokio::test]
async fn a_file_is_answered_with_its_type_and_its_date() {
    let disk = Disk::new("answer");
    let mut tester = tester(disk.folder());
    let page = tester.fetch_url("/files/guide/a%20b.html").await;
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.content_type(), Some("text/html; charset=utf-8"));
    assert_eq!(page.text(), "<p>guide</p>");
    let date = page.header(LAST_MODIFIED).expect("the file's date").to_owned();

    let data = tester.fetch_url("/files/data.XYZ").await;
    assert_eq!(data.content_type(), Some("application/octet-stream"));

    tester.set_header(IF_MODIFIED_SINCE, &date);
    let same = tester.fetch_url("/files/guide/a%20b.html").await;
    assert_eq!(same.status(), StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn what_is_no_file_below_the_folder_is_not_found() {
    let disk = Disk::new("missing");
    let mut tester = tester(disk.folder());
    for path in [
        "",
        "missing.txt",
        "guide",
        "guide/",
        "guide/a%20b.html/more",
        ".env",
        "guide/.git/config",
        "../secret.txt",
        "%2e%2e/secret.txt",
        "guide/..%2f..%2fsecret.txt",
        "guide%5c..%5c..%5csecret.txt",
        "%2fetc%2fpasswd",
        "data.XYZ%00.txt",
    ] {
        let answer = tester.fetch_url(format!("/files/{path}")).await;
        assert_eq!(answer.status(), StatusCode::NOT_FOUND, "`{path}`");
    }
}

#[test]
fn a_path_given_as_text_never_leaves_the_folder() {
    let disk = Disk::new("text");
    let folder = disk.folder();
    let secret = disk.0.join("secret.txt");
    let absolute = secret.to_str().unwrap();
    for path in [
        "../secret.txt",
        "guide/../../secret.txt",
        "./data.XYZ",
        "guide//a b.html",
        "/data.XYZ",
        absolute,
    ] {
        let error = folder.find(path).expect_err(path);
        assert_eq!(error.kind(), ErrorKind::NotFound, "`{path}`");
    }
    assert!(folder.find("data.XYZ").is_ok());
    assert!(folder.find(".env").is_err());
    assert!(folder.clone().with_hidden().find(".env").is_ok());
    assert!(folder.with_hidden().find("..").is_err());

    let gone = Folder::new(disk.0.join("gone"))
        .find("data.XYZ")
        .expect_err("no folder");
    assert_eq!(gone.kind(), ErrorKind::Internal);
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_is_followed_only_inside_the_folder() {
    use std::os::unix::fs::symlink;

    let disk = Disk::new("links");
    let served = disk.0.join("served");
    symlink("../secret.txt", served.join("out.txt")).unwrap();
    symlink(&disk.0, served.join("up")).unwrap();
    symlink("guide", served.join("manual")).unwrap();
    symlink("loop", served.join("loop")).unwrap();
    symlink("served", disk.0.join("alias")).unwrap();
    // A folder whose name starts with the served one's.
    fs::create_dir(disk.0.join("served-not")).unwrap();
    fs::write(disk.0.join("served-not/x.txt"), "x").unwrap();
    symlink("../served-not/x.txt", served.join("near.txt")).unwrap();

    let folder = Folder::new(disk.0.join("alias"));
    for path in ["out.txt", "up/secret.txt", "loop", "near.txt"] {
        assert_eq!(
            folder.find(path).expect_err(path).kind(),
            ErrorKind::NotFound,
            "`{path}`"
        );
    }
    assert!(folder.find("manual/a b.html").is_ok());
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_to_a_hidden_file_is_found_only_when_asked() {
    use std::os::unix::fs::symlink;

    let disk = Disk::new("hidden-links");
    let served = disk.0.join("served");
    symlink(".env", served.join("shown.txt")).unwrap();
    symlink("guide/.git", served.join("history")).unwrap();
    // The folder itself may be below a hidden one.
    fs::create_dir(disk.0.join(".private")).unwrap();
    fs::write(disk.0.join(".private/page.txt"), "page").unwrap();

    for path in ["shown.txt", "history/config"] {
        let error = disk.folder().find(path).expect_err(path);
        assert_eq!(error.kind(), ErrorKind::NotFound, "`{path}`");
        assert!(disk.folder().with_hidden().find(path).is_ok(), "`{path}`");
    }
    assert!(Folder::new(disk.0.join(".private")).find("page.txt").is_ok());
}

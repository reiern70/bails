//! The answers whose body is a file on disk or a stream (#470): a file sent with its length, a temporary one deleted
//! once sent, as Wicket's `DownloadLink` sends a report it wrote, and a stream sent as it comes.

use std::path::PathBuf;

use bails::{Answer, App, Resource, ResourceContext, Result};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, IF_NONE_MATCH, IF_RANGE, RANGE};
use serde::{Deserialize, Serialize};

/// The file of `name` in the temporary directory, apart for each run.
fn path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bails-file-answers-{}-{name}", std::process::id()))
}

#[derive(Serialize, Deserialize)]
struct Named {
    name: String,
}

/// A file kept on disk.
struct Kept;

impl Resource for Kept {
    type Params = Named;

    async fn respond(params: Named, _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::file("text/plain; charset=utf-8", path(&params.name)))
    }
}

/// A report written to a temporary file when asked for, and deleted once sent.
struct Report;

impl Resource for Report {
    type Params = Named;

    async fn respond(params: Named, _cx: &ResourceContext<'_>) -> Result<Answer> {
        let file = path(&params.name);
        std::fs::write(&file, "country,capital\nUruguay,Montevideo\n")
            .map_err(|error| bails::Error::internal("cannot write", error))?;
        Ok(Answer::temporary_file("text/csv; charset=utf-8", file).download("countries.csv"))
    }
}

/// Ten bytes in memory, of a version.
struct Digits;

impl Resource for Digits {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        Ok(Answer::text("0123456789").etag("v1"))
    }
}

/// Rows sent as they are made.
struct Rows;

impl Resource for Rows {
    type Params = ();

    async fn respond(_params: (), _cx: &ResourceContext<'_>) -> Result<Answer> {
        let rows = (1..=3).map(|n| Ok::<_, std::io::Error>(Bytes::from(format!("row {n}\n"))));
        Ok(Answer::stream(
            "text/plain; charset=utf-8",
            futures_util::stream::iter(rows),
        ))
    }
}

fn tester() -> Tester {
    Tester::new(
        App::builder()
            .mount_resource::<Kept>("/kept/{name}")
            .mount_resource::<Report>("/reports/{name}")
            .mount_resource::<Digits>("/digits")
            .mount_resource::<Rows>("/rows")
            .build(),
    )
}

#[tokio::test]
async fn a_file_goes_with_its_length_and_stays() {
    let file = path("notes.txt");
    std::fs::write(&file, "Panamá & Spain").unwrap();
    let mut tester = tester();
    tester.get("/kept/notes.txt").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "Panamá & Spain");
    assert_eq!(tester.headers()[CONTENT_LENGTH], "15");
    assert!(file.exists());
    std::fs::remove_file(file).unwrap();

    tester.get("/kept/missing.txt").await;
    tester.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_temporary_file_is_deleted_once_sent() {
    let mut tester = tester();
    tester.get("/reports/countries.csv").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "country,capital\nUruguay,Montevideo\n");
    assert_eq!(tester.headers()[CONTENT_TYPE], "text/csv; charset=utf-8");
    assert!(!path("countries.csv").exists());
}

#[tokio::test]
async fn a_stream_goes_as_it_comes() {
    let mut tester = tester();
    tester.get("/rows").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "row 1\nrow 2\nrow 3\n");
    assert!(tester.headers().get(CONTENT_LENGTH).is_none());
}

#[tokio::test]
async fn a_range_gets_its_part_of_a_file() {
    let file = path("video.txt");
    std::fs::write(&file, "0123456789".repeat(20_000)).unwrap();
    let mut tester = tester();
    tester.get("/kept/video.txt").await;
    assert_eq!(tester.headers()[ACCEPT_RANGES], "bytes");

    tester.set_header(RANGE, "bytes=100003-100006");
    tester.get("/kept/video.txt").await;
    tester.assert_status(StatusCode::PARTIAL_CONTENT);
    assert_eq!(tester.html(), "3456");
    assert_eq!(tester.headers()[CONTENT_RANGE], "bytes 100003-100006/200000");
    assert_eq!(tester.headers()[CONTENT_LENGTH], "4");

    tester.set_header(RANGE, "bytes=5-");
    tester.get("/kept/video.txt").await;
    assert_eq!(tester.html().len(), 199_995);

    tester.set_header(RANGE, "bytes=200000-");
    tester.get("/kept/video.txt").await;
    tester.assert_status(StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(tester.headers()[CONTENT_RANGE], "bytes */200000");
    assert_eq!(tester.html(), "");
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn a_range_gets_its_part_of_the_version_it_names() {
    let mut tester = tester();
    tester.set_header(RANGE, "bytes=-3").set_header(IF_RANGE, "\"v1\"");
    tester.get("/digits").await;
    tester.assert_status(StatusCode::PARTIAL_CONTENT);
    assert_eq!(tester.html(), "789");

    tester.set_header(IF_RANGE, "\"v0\"");
    tester.get("/digits").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "0123456789");
    assert!(tester.headers().get(CONTENT_RANGE).is_none());

    tester.set_header(IF_NONE_MATCH, "\"v1\"");
    tester.get("/digits").await;
    tester.assert_status(StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn what_is_made_for_each_request_goes_whole() {
    let mut tester = tester();
    tester.set_header(RANGE, "bytes=0-3");
    tester.get("/reports/whole.csv").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "country,capital\nUruguay,Montevideo\n");
    assert!(tester.headers().get(ACCEPT_RANGES).is_none());
    assert!(!path("whole.csv").exists());

    tester.get("/rows").await;
    tester.assert_status(StatusCode::OK);
    assert_eq!(tester.html(), "row 1\nrow 2\nrow 3\n");
}

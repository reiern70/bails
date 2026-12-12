//! The answers whose body is a file on disk or a stream (#470): a file sent with its length, a temporary one deleted
//! once sent, as Wicket's `DownloadLink` sends a report it wrote, and a stream sent as it comes.

use std::path::PathBuf;

use bails::{Answer, App, Resource, ResourceContext, Result};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE};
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

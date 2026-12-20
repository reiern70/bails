//! Pages and resources mounted with optional and rest segments (#1120): an event keeps the URL, links write it, and the
//! segments never lead out of where the resource is mounted.

use bails::{
    Answer, App, Component, Error, ErrorKind, Label, Link, Mode, Page, PageContext, Resource, ResourceContext, Result,
    template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/path_segments.html")]
struct DocsView;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Docs {
    path: Option<String>,
}

struct DocsPage;

impl Page for DocsPage {
    type Params = Docs;
    type State = Docs;

    async fn init(params: Docs, _cx: &PageContext<'_>) -> Result<Docs> {
        Ok(params)
    }

    fn build(_state: &Docs) -> Box<dyn Component<Docs>> {
        Box::new(DocsView {
            shown: Label::new(|docs: &Docs| docs.path.clone().unwrap_or_else(|| "contents".to_owned())),
            next: Link::new(|docs: &mut Docs, _| docs.path = Some("guide/forms".to_owned())),
        })
    }

    fn params(state: &Docs) -> Option<Docs> {
        Some(state.clone())
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    name: String,
}

struct Files;

impl Resource for Files {
    type Params = File;

    async fn respond(params: File, _cx: &ResourceContext<'_>) -> Result<Answer> {
        if params.name == "secret" {
            return Err(Error::new(ErrorKind::NotFound, "no such file"));
        }
        Ok(Answer::text(params.name))
    }
}

fn tester() -> Tester {
    Tester::new(
        App::builder()
            .mount::<DocsPage>("/docs/{path*}")
            .mount_resource::<Files>("/files/{name*}")
            .mode(Mode::Development)
            .build(),
    )
}

#[tokio::test]
async fn a_page_takes_the_rest_of_its_path_and_writes_it_back() {
    let mut tester = tester();

    tester.start::<DocsPage>(Docs::default()).await;
    assert_eq!(tester.url(), "/docs");
    tester.assert_text("shown", "contents");

    tester.click("next").await;
    tester.assert_text("shown", "guide/forms");
    assert!(tester.url().starts_with("/docs/guide/forms?s="), "{}", tester.url());
    assert_eq!(tester.params::<DocsPage>().path.as_deref(), Some("guide/forms"));

    tester.reload().await;
    tester.assert_text("shown", "guide/forms");
}

#[tokio::test]
async fn a_resource_takes_the_rest_of_its_path() {
    let mut tester = tester();

    let file = tester
        .fetch::<Files>(File {
            name: "2026/a b.txt".to_owned(),
        })
        .await;
    assert_eq!((file.url(), file.text()), ("/files/2026/a%20b.txt", "2026/a b.txt"));

    for url in ["/files/a/%2e%2e/b", "/files/..%2Fb", "/files/a%5Cb"] {
        assert_eq!(tester.fetch_url(url).await.status(), StatusCode::NOT_FOUND, "{url}");
    }
    assert_eq!(tester.fetch_url("/files").await.status(), StatusCode::BAD_REQUEST);
}

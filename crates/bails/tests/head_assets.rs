//! The style sheets and modules of files next to a template, `bails:asset="…"` in its `<bails:head>` (#255), and in the
//! heads of the layouts it extends: compiled into the binary as assets, named below the template's module, and served
//! by every application without being added to it.

use bails::head::HeadKind;
use bails::{App, Component, Label, Mode, Page, PageContext, Result, template};
use bails_test::{StatusCode, Tester};
use serde::{Deserialize, Serialize};

#[template("templates/head_assets/page.html")]
struct PageView;

#[derive(Serialize, Deserialize)]
struct Visit;

struct HeadAssetsPage;

impl Page for HeadAssetsPage {
    type Params = ();
    type State = Visit;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Visit> {
        Ok(Visit)
    }

    fn build(_visit: &Visit) -> Box<dyn Component<Visit>> {
        Box::new(PageView {
            name: Label::new(|_: &Visit| "Ana"),
        })
    }
}

async fn started(mode: Mode) -> Tester {
    let app = App::builder().mount::<HeadAssetsPage>("/").mode(mode).build();
    let mut tester = Tester::new(app);
    tester.start::<HeadAssetsPage>(()).await;
    tester
}

#[tokio::test]
async fn a_template_asks_for_the_files_next_to_it_and_to_its_layouts() {
    for mode in [Mode::Development, Mode::Production] {
        let mut tester = started(mode).await;
        assert!(tester.html().contains("Ana"), "{}", tester.html());

        let items: Vec<(HeadKind, String)> = tester
            .head()
            .into_iter()
            .filter(|item| item.url.contains("/head_assets/"))
            .map(|item| (item.kind, item.url))
            .collect();
        let expected = [
            (
                HeadKind::Style,
                "/_bails/head_assets/frame-",
                ".css",
                ".frame { margin: 0 }\n",
            ),
            (
                HeadKind::Style,
                "/_bails/head_assets/page-",
                ".css",
                ".page { color: teal }\n",
            ),
            (
                HeadKind::Script,
                "/_bails/head_assets/scripts/page-",
                ".js",
                "export const page = 1;\n",
            ),
        ];
        assert_eq!(items.len(), expected.len(), "{items:?}");
        for ((kind, url), (expected_kind, start, end, content)) in items.iter().zip(expected) {
            assert_eq!(*kind, expected_kind, "{url}");
            assert!(url.starts_with(start) && url.ends_with(end), "{url}");
            let fetched = tester.fetch_url(url.clone()).await;
            assert_eq!(fetched.status(), StatusCode::OK, "{url}");
            assert_eq!(fetched.bytes(), content.as_bytes(), "{url}");
        }
    }
}

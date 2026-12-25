//! The download button (#1172): the page holds no state of its being busy, and its hooks hear how the download ended.

use antilia_widgets::{ButtonOptions, DownloadButton, WidgetsExt};
use bails::{
    Answer, App, Component, ComponentExt, Container, Download, Error, ErrorKind, Handle, Label, Mode, Page,
    PageContext, Result, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

const HEARD: Handle = Handle::new();

#[template("templates/download_button.html")]
struct ExportsView;

#[derive(Default, Serialize, Deserialize)]
struct Exports {
    broken: bool,
    heard: String,
}

#[derive(Serialize, Deserialize)]
struct Table {
    broken: bool,
}

struct ExportsPage;

impl Page for ExportsPage {
    type Params = Table;
    type State = Exports;

    async fn init(Table { broken }: Table, _cx: &PageContext<'_>) -> Result<Exports> {
        Ok(Exports {
            broken,
            heard: String::new(),
        })
    }

    fn build(_exports: &Exports) -> Box<dyn Component<Exports>> {
        let export = || {
            DownloadButton::new(
                |_: &Exports| ButtonOptions::new("Export"),
                |exports: &mut Exports, _| {
                    exports.heard.push_str("ordered ");
                    Download::resource("table", "csv")
                },
            )
        };
        Box::new(ExportsView {
            table: Container::empty().with_resource("csv", |_params, exports: &mut Exports, _cx| {
                if exports.broken {
                    return Err(Error::new(ErrorKind::NotFound, "no rows"));
                }
                Ok(Answer::bytes("text/csv", "1,10").download("orders.csv"))
            }),
            export: export()
                .on_success(|exports: &mut Exports, _| exports.heard.push_str("came "))
                .on_failure(|exports: &mut Exports, _, failure| {
                    exports.heard.push_str(&format!("failed {} ", failure.status()));
                })
                .on_completed(|exports: &mut Exports, cx| {
                    exports.heard.push_str("completed");
                    cx.add(&HEARD);
                }),
            plain: export(),
            off: export().enabled_when(|_: &Exports| false),
            heard: Label::new(|exports: &Exports| exports.heard.clone()).handle(HEARD),
        })
    }
}

async fn page(broken: bool) -> Tester {
    let app = App::builder()
        .mount::<ExportsPage>("/exports/{broken}")
        .widgets()
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app);
    tester.start::<ExportsPage>(Table { broken }).await;
    tester.assert_status(StatusCode::OK);
    tester
}

#[tokio::test]
async fn the_button_is_busy_while_calling_and_hears_only_what_it_has_hooks_for() {
    let tester = page(false).await;
    tester
        .assert_attribute("export", "data-antilia-busy", "call")
        .assert_no_attribute("export", "aria-busy")
        .assert_no_attribute("plain", "data-bails-on-downloaded")
        .assert_no_attribute("plain", "data-bails-on-download-failed")
        .assert_attribute("off", "disabled", "disabled")
        .assert_no_attribute("off", "data-bails-on-click");
    assert!(tester.html().contains("/widgets/modules/button-"));
}

#[tokio::test]
async fn a_download_that_came_runs_success_then_completed() {
    let mut tester = page(false).await;
    tester.click("export").await;
    let file = tester.downloaded().expect("the file");
    assert_eq!(file.file_name().as_deref(), Some("orders.csv"));
    tester.assert_text("heard", "ordered came completed");
}

#[tokio::test]
async fn a_download_that_failed_runs_failure_then_completed() {
    let mut tester = page(true).await;
    tester.click("export").await;
    tester.assert_text("heard", "ordered failed 404 completed");
}

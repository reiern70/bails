//! A page opened on a state a handler gives, and back to the page it came from, as it was (#1136).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bails::access::{Access, AccessContext};
use bails::lifecycle::{PageListener, PageStart};
use bails::{
    App, AppBuilder, Component, Error, Label, Link, Mode, Page, PageContext, PageReference, Result, SealedStore,
    SealingKey, template,
};
use bails_test::Tester;
use http::StatusCode;
use serde::{Deserialize, Serialize};

#[template("templates/open_search.html")]
struct SearchView;

#[derive(Serialize, Deserialize)]
struct Area {
    area: String,
}

#[derive(Serialize, Deserialize)]
struct Search {
    area: String,
    query: String,
}

struct SearchPage;

impl Page for SearchPage {
    type Params = Area;
    type State = Search;

    async fn init(params: Area, _cx: &PageContext<'_>) -> Result<Search> {
        Ok(Search {
            area: params.area,
            query: String::new(),
        })
    }

    fn build(_search: &Search) -> Box<dyn Component<Search>> {
        Box::new(SearchView {
            query: Label::new(|search: &Search| format!("{}:{}", search.area, search.query)),
            search: Link::new(|search: &mut Search, _| search.query = "tea".to_owned()),
            edit: Link::new(|search: &mut Search, cx| {
                search.query = "lost".to_owned();
                let back = Some(cx.page_reference());
                let name = "Green".to_owned();
                cx.redirect_with_state::<EditPage>(Id { id: 7 }, Edit { name, back })
                    .expect("the page is mounted");
            }),
            hidden: Link::new(|_: &mut Search, cx| {
                cx.redirect_with_state::<HiddenPage>((), ())
                    .expect("the page is mounted");
            }),
            forged: Link::new(|_: &mut Search, cx| {
                for (url, version) in [
                    ("//evil.example/", "\"1.0\""),
                    ("https://evil.example/", "null"),
                    ("/edit/7", "\"1.0&e=back.click\""),
                    ("/edit/7#x", "\"1.0\""),
                ] {
                    let forged = format!("{{\"url\":\"{url}\",\"version\":{version}}}");
                    let forged: PageReference = serde_json::from_str(&forged).expect("a reference");
                    assert!(cx.redirect_back_to(&forged).is_err(), "{url} {version}");
                }
            }),
        })
    }
}

#[template("templates/open_edit.html")]
struct EditView;

#[derive(Serialize, Deserialize)]
struct Id {
    id: u32,
}

#[derive(Serialize, Deserialize)]
struct Edit {
    name: String,
    back: Option<PageReference>,
}

struct EditPage;

impl Page for EditPage {
    type Params = Id;
    type State = Edit;

    async fn init(params: Id, _cx: &PageContext<'_>) -> Result<Edit> {
        Ok(Edit {
            name: format!("#{}", params.id),
            back: None,
        })
    }

    fn build(_edit: &Edit) -> Box<dyn Component<Edit>> {
        Box::new(EditView {
            name: Label::new(|edit: &Edit| edit.name.clone()),
            rename: Link::new(|edit: &mut Edit, _| edit.name.push('!')),
            renew: Link::new(|_: &mut Edit, cx| cx.renew_session()),
            back: Link::new(|edit: &mut Edit, cx| {
                let back = edit.back.as_ref().expect("opened from the search");
                cx.redirect_back_to(back).expect("a page of the application's");
            }),
        })
    }
}

/// A page nobody may see.
struct HiddenPage;

#[template("templates/open_hidden.html")]
struct HiddenView;

impl Page for HiddenPage {
    type Params = ();
    type State = ();

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<()> {
        Ok(())
    }

    fn access(_params: Option<&()>, _cx: &AccessContext<'_>) -> Access {
        Access::Deny
    }

    fn build(_state: &()) -> Box<dyn Component<()>> {
        Box::new(HiddenView)
    }
}

/// Counts the pages made, and refuses an edit past the first `limit`.
#[derive(Clone)]
struct Edits {
    made: Arc<AtomicUsize>,
    limit: usize,
}

impl PageListener for Edits {
    fn making(&self, page: &PageStart<'_>) -> Result<()> {
        match page.params::<EditPage>() {
            Some(id) if self.made.fetch_add(1, Ordering::SeqCst) >= self.limit => {
                Err(Error::forbidden(format!("no more edits, {} neither", id.id)))
            }
            _ => Ok(()),
        }
    }
}

fn builder() -> AppBuilder {
    App::builder()
        .mount::<SearchPage>("/search/{area}")
        .mount::<EditPage>("/edit/{id}")
        .mount::<HiddenPage>("/hidden")
        .mode(Mode::Development)
}

/// An application for each way its state is kept, and whether the client runs.
fn testers() -> Vec<Tester> {
    let mut testers = Vec::new();
    for sealed in [false, true] {
        for javascript in [false, true] {
            let app = match sealed {
                false => builder(),
                true => builder().store(SealedStore::encrypted(vec![SealingKey::generate(1)])),
            };
            let mut tester = Tester::new(app.build());
            tester.set_javascript(javascript);
            testers.push(tester);
        }
    }
    testers
}

#[tokio::test]
async fn a_page_opens_on_the_state_given_and_goes_back_to_the_one_it_came_from() {
    for mut tester in testers() {
        tester.get("/search/drinks").await;
        tester.click("search").await;
        tester.click("edit").await;

        tester.assert_page::<EditPage>().assert_text("name", "Green");
        assert!(tester.url().starts_with("/edit/7?s="), "{}", tester.url());
        tester.click("rename").await;
        tester.assert_text("name", "Green!");

        tester.click("back").await;
        tester.assert_page::<SearchPage>().assert_text("query", "drinks:tea");
        assert!(tester.url().starts_with("/search/drinks?s="), "{}", tester.url());
        tester.click("edit").await;
        tester.assert_page::<EditPage>();
    }
}

#[tokio::test]
async fn the_url_of_a_page_opened_on_a_state_starts_it_from_its_parameters() {
    let mut tester = Tester::new(builder().build());

    tester.get("/edit/7").await;

    tester.assert_text("name", "#7");
}

#[tokio::test]
async fn the_access_of_a_page_opened_on_a_state_is_asked() {
    let mut tester = Tester::new(builder().build());
    tester.get("/search/drinks").await;

    tester.click("hidden").await;

    tester.assert_status(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_page_listeners_may_refuse_a_page_opened_on_a_state() {
    let edits = Edits {
        made: Arc::default(),
        limit: 1,
    };
    let mut tester = Tester::new(builder().page_listener(edits.clone()).build());
    tester.set_javascript(false);
    tester.get("/search/drinks").await;
    tester.click("edit").await;
    tester.assert_page::<EditPage>();
    tester.get("/search/drinks").await;

    tester.click("edit").await;

    tester.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(edits.made.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_page_of_the_session_before_it_was_renewed_is_gone() {
    let mut tester = Tester::new(builder().build());
    tester.set_javascript(false);
    tester.get("/search/drinks").await;
    tester.click("edit").await;
    tester.click("renew").await;
    tester.assert_page::<EditPage>();

    tester.click("back").await;

    tester.assert_status(StatusCode::GONE);
}

#[tokio::test]
async fn a_reference_that_is_not_to_a_page_of_the_application_s_is_refused() {
    let mut tester = Tester::new(builder().build());
    tester.get("/search/drinks").await;

    tester.click("forged").await;

    tester.assert_page::<SearchPage>().assert_status(StatusCode::OK);
}

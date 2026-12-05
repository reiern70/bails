//! Data providers (#62, #32): the rows of a table of a thousand people read a page at a time, sorted and filtered, by
//! one provider in a page's `load`, in a component's resource and in an event's handler; and a row the browser names
//! by its key found only when the user may see it. Driven with the tester (#8).

use std::sync::Arc;

use bails::data::{DataProvider, Query, Sort, SortOrder};
use bails::{
    Answer, App, BoxFuture, Component, DataPage, Error, ErrorKind, Event, EventContext, InState, Keyed, Label, Link,
    ListView, Loaded, Markup, Mode, PageContext, Params, RenderContext, ResourceContext, Result, lens, template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

// The database: a thousand people, every tenth of them hidden from the users.

#[derive(Clone, Debug)]
struct Person {
    id: u32,
    name: String,
    hidden: bool,
}

impl Keyed for Person {
    type Key = u32;

    fn key(&self) -> u32 {
        self.id
    }
}

/// The people, which the application puts into the requests' extensions, as it would a database pool.
#[derive(Clone)]
struct Db(Arc<Vec<Person>>);

impl Db {
    /// Person `id` is called `Person <id * 37 % 1000>`, so the names are all different, and sorting by them is not
    /// sorting by id: `Person 001` is person 973, `Person 999` person 27. The people whose id ends in 0 are hidden;
    /// their names end in 0 too.
    fn new() -> Self {
        let people = (1..=1000)
            .map(|id| Person {
                id,
                name: format!("Person {:03}", id * 37 % 1000),
                hidden: id % 10 == 0,
            })
            .collect();
        Self(Arc::new(people))
    }
}

/// The people the users may see, whose names hold the filter's text, sorted by name or else by id.
struct People;

impl People {
    fn db<'r>(cx: &PageContext<'r>) -> Result<&'r Db> {
        cx.extension::<Db>()
            .ok_or_else(|| Error::new(ErrorKind::Internal, "the application adds the database"))
    }

    fn kept(db: &Db, filter: &str) -> Vec<Person> {
        db.0.iter()
            .filter(|person| !person.hidden && person.name.contains(filter))
            .cloned()
            .collect()
    }
}

impl DataProvider for People {
    type Row = Person;
    type Filter = String;

    async fn count(&self, filter: &String, cx: &PageContext<'_>) -> Result<u64> {
        Ok(u64::try_from(Self::kept(Self::db(cx)?, filter).len()).expect("a thousand fits"))
    }

    async fn rows(&self, query: &Query<'_, String>, cx: &PageContext<'_>) -> Result<Vec<Person>> {
        let mut rows = Self::kept(Self::db(cx)?, query.filter);
        if let Some(Sort { key, order }) = query.sort
            && key == "name"
        {
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            if *order == SortOrder::Descending {
                rows.reverse();
            }
        }
        Ok(query.slice(&rows).to_vec())
    }

    async fn row(&self, id: &u32, cx: &PageContext<'_>) -> Result<Option<Person>> {
        let db = Self::db(cx)?;
        Ok(db.0.iter().find(|person| person.id == *id && !person.hidden).cloned())
    }
}

// The page, which keeps the page shown, the sort and the filter, and loads the rows of the page for each request.

const PER_PAGE: u64 = 20;

#[template("templates/people_pages.html")]
struct PeoplePagesView;

#[derive(Serialize, Deserialize)]
struct Listing {
    page: u64,
    sort: Option<Sort>,
    filter: String,
    picked: Option<String>,
}

/// What the page loads: how many people the filter keeps, and those of the page shown.
struct Shown {
    count: u64,
    rows: Vec<Person>,
}

type View = Loaded<Listing, Shown>;

fn query(listing: &Listing) -> Query<'_, String> {
    Query::new(
        listing.page * PER_PAGE,
        PER_PAGE,
        listing.sort.as_ref(),
        &listing.filter,
    )
}

struct PeoplePage;

impl DataPage for PeoplePage {
    type Params = ();
    type State = Listing;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Listing> {
        Ok(Listing {
            page: 0,
            sort: None,
            filter: String::new(),
            picked: None,
        })
    }

    async fn load(listing: &Listing, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            count: People.count(&listing.filter, cx).await?,
            rows: People.rows(&query(listing), cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PeoplePagesView {
            count: Label::new(|page: &View| page.data().count),
            page: Label::new(|page: &View| page.page + 1),
            rows: ListView::new(
                |page: &View| page.data().rows.iter().map(Keyed::key).collect::<Vec<_>>(),
                |id: u32| people_pages_view::Rows {
                    name: Label::new(move |page: &View| {
                        let person = page.data().rows.iter().find(|person| person.id == id);
                        person.map(|person| person.name.clone()).unwrap_or_default()
                    }),
                },
            ),
            next: Link::new(|page: &mut View, _| page.page += 1),
            sort: Link::new(|page: &mut View, _| page.sort = Some(Sort::toggled(page.sort.as_ref(), "name"))),
            search: Link::new(|page: &mut View, _| {
                page.filter = "7".into();
                page.page = 0;
            }),
            keys: InState(Keys),
            pick: InState(Pick { key: "973" }),
            hidden: InState(Pick { key: "10" }),
            picked: Label::new(InState(lens!(Listing => picked?))),
        })
    }
}

/// The keys of the page's rows as JSON, at its resource `rows`, read by the provider for the version of the state
/// the URL names, as a table drawn in the browser reads its rows (#62).
struct Keys;

impl Component<Listing> for Keys {
    fn render(&self, markup: &Markup, listing: &Listing, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = cx.resource_url("rows");
        cx.set_attribute("data-rows-url", &url);
        cx.render_element(markup, &(), listing)
    }

    fn on_resource<'a>(
        &'a self,
        name: &'a str,
        _params: &'a Params,
        listing: &'a mut Listing,
        cx: &'a ResourceContext<'_>,
    ) -> BoxFuture<'a, Result<Answer>> {
        Box::pin(async move {
            if name != "rows" {
                return Err(Error::new(ErrorKind::NotFound, format!("no resource {name}")));
            }
            let rows = People.rows(&query(listing), &cx.page_context()).await?;
            Answer::json(&rows.iter().map(Keyed::key).collect::<Vec<_>>())
        })
    }
}

/// A link whose click names a person by key, as a row's action in the browser would, and keeps the name of the person
/// found by the provider.
struct Pick {
    key: &'static str,
}

impl Component<Listing> for Pick {
    fn render(&self, markup: &Markup, listing: &Listing, cx: &mut RenderContext<'_>) -> Result<()> {
        let url = format!("{}&key={}", cx.event_url("click"), self.key);
        cx.set_attribute("data-bails-on-click", &url);
        cx.render_element(markup, &(), listing)
    }

    fn on_event<'a>(
        &'a self,
        event: &'a Event,
        listing: &'a mut Listing,
        cx: &'a mut EventContext<'_>,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            // The page's URL keeps the query of the event before, so the key this link sent comes last.
            let key: u32 = event
                .params()
                .get_all("key")
                .last()
                .and_then(|key| key.parse().ok())
                .ok_or_else(|| Error::new(ErrorKind::BadRequest, "no key"))?;
            let person = People.row(&key, &cx.page_context()).await?;
            listing.picked = Some(person.map_or_else(|| format!("No person {key}"), |person| person.name));
            Ok(())
        })
    }
}

fn tester() -> Tester {
    let app = App::builder()
        .mount::<PeoplePage>("/people")
        .mode(Mode::Development)
        .build();
    Tester::new(app).with_extension(Db::new())
}

/// The keys of the rows the page's resource gives now.
async fn keys(tester: &mut Tester) -> Vec<u32> {
    let url = tester
        .element("keys")
        .and_then(|keys| keys.attribute("data-rows-url").map(str::to_owned))
        .expect("the page writes the URL of the rows");
    tester.fetch_url(url).await.json()
}

// The tests.

#[tokio::test]
async fn a_page_loads_the_rows_of_the_page_it_shows_and_counts_those_the_users_may_see() {
    let mut tester = tester();

    tester.start::<PeoplePage>(()).await;

    tester
        .assert_text("count", "900")
        .assert_text("page", "1")
        .assert_text("rows:1:name", "Person 037")
        .assert_text("rows:22:name", "Person 814")
        .assert_invisible("rows:10")
        .assert_invisible("rows:23");

    tester.click("next").await;

    tester
        .assert_text("page", "2")
        .assert_text("rows:23:name", "Person 851")
        .assert_invisible("rows:22");
    assert_eq!(keys(&mut tester).await[..3], [23, 24, 25]);
}

#[tokio::test]
async fn the_rows_come_sorted_and_filtered_as_the_state_asks() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;

    tester.click("sort").await;
    tester.assert_text("rows:973:name", "Person 001");
    assert_eq!(keys(&mut tester).await[..3], [973, 946, 919], "Person 001, 002 and 003");

    tester.click("sort").await;
    tester.assert_text("rows:27:name", "Person 999");
    assert_eq!(keys(&mut tester).await[..2], [27, 54], "Person 999 and 998");

    tester.click("search").await;
    // Of the numbers 000 to 999, 271 hold a 7; 19 of them end in 0, the hidden people's.
    tester.assert_text("count", "252").assert_text("page", "1");
    let shown = keys(&mut tester).await;
    assert_eq!(shown.len(), 20);
    assert_eq!(shown[0], 81, "Person 997, sorted down");
    for id in shown {
        let name = format!("Person {:03}", id * 37 % 1000);
        assert!(name.contains('7'), "{name}");
        tester.assert_text(&format!("rows:{id}:name"), &name);
    }
}

#[tokio::test]
async fn a_resource_reads_the_version_of_the_state_its_url_names() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;
    let first = tester
        .element("keys")
        .unwrap()
        .attribute("data-rows-url")
        .unwrap()
        .to_owned();

    tester.click("next").await;

    assert_eq!(
        tester.fetch_url(first).await.json::<Vec<u32>>()[0],
        1,
        "the first page, as that version had it"
    );
    assert_eq!(keys(&mut tester).await[0], 23);
}

#[tokio::test]
async fn an_event_finds_the_row_the_browser_names_only_when_the_user_may_see_it() {
    let mut tester = tester();
    tester.start::<PeoplePage>(()).await;

    tester.click("pick").await;
    tester.assert_text("picked", "Person 001");

    tester.click("hidden").await;
    tester.assert_text("picked", "No person 10");
}

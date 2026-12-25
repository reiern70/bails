//! Per-request data (#29): a page that keeps only an id in its state and shows the customer it loads from a database
//! for each request; changes in the database shown on reload; a stored state that does not grow with the data; an
//! event handler that reads the data; an Ajax answer that shows the data loaded again for the changed state (#10); and
//! "not found" when the data is gone; a version of a newer format, which has expired (#233). Driven with the tester (#8).

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bails::{
    App, BoxFuture, Child, Component, ComponentExt, Container, DataPage, Error, ErrorKind, InState, Label, Link,
    ListView, Loaded, MemoryStore, Mode, PageContext, RenderKey, Result, SessionId, Spend, StateKey, StateStore,
    StateToken, StoredState, lens, template,
};
use bails_test::{StatusCode, Tester};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

// The database.

#[derive(Clone)]
struct Customer {
    name: String,
    orders: Vec<Order>,
}

#[derive(Clone)]
struct Order {
    id: u32,
    product: String,
}

/// A database the application puts into the requests' extensions, as a pool would be; it counts the times a
/// customer is read.
#[derive(Clone, Default)]
struct Db {
    customers: Arc<Mutex<BTreeMap<u64, Customer>>>,
    reads: Arc<AtomicUsize>,
}

impl Db {
    async fn customer(&self, id: u64) -> Option<Customer> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.customers.lock().unwrap().get(&id).cloned()
    }

    fn put(&self, id: u64, name: &str, orders: usize) {
        let orders = (1..=orders)
            .map(|id| Order {
                id: u32::try_from(id).unwrap(),
                product: format!("Product {id}"),
            })
            .collect();
        let customer = Customer {
            name: name.into(),
            orders,
        };
        self.customers.lock().unwrap().insert(id, customer);
    }

    fn change(&self, id: u64, change: impl FnOnce(&mut Customer)) {
        change(self.customers.lock().unwrap().get_mut(&id).unwrap());
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

// The page.

#[template("templates/seen.html")]
struct SeenView;

#[derive(Serialize, Deserialize)]
struct CustomerId {
    id: u64,
}

/// All the page keeps: which customer, how many of its orders the user has seen, and a note.
#[derive(Serialize, Deserialize)]
struct Shown {
    id: u64,
    seen: usize,
    note: Option<String>,
}

type View = Loaded<Shown, Customer>;

struct CustomerPage;

impl DataPage for CustomerPage {
    type Params = CustomerId;
    type State = Shown;
    type Data = Customer;

    async fn init(params: CustomerId, _cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            id: params.id,
            seen: 0,
            note: None,
        })
    }

    async fn load(state: &Shown, cx: &PageContext<'_>) -> Result<Customer> {
        let db = cx.extension::<Db>().expect("the application adds the database");
        db.customer(state.id)
            .await
            .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("there is no customer {}", state.id)))
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(Link::new(|page: &mut View, _| {
            page.seen = page.data().orders.len();
            page.note = Some(format!("{} seen", page.data().name));
        }))
    }
}

/// The same page, whose link goes on to the next customer by Ajax (#10).
struct BrowsePage;

impl DataPage for BrowsePage {
    type Params = CustomerId;
    type State = Shown;
    type Data = Customer;

    async fn init(params: CustomerId, cx: &PageContext<'_>) -> Result<Shown> {
        CustomerPage::init(params, cx).await
    }

    async fn load(state: &Shown, cx: &PageContext<'_>) -> Result<Customer> {
        CustomerPage::load(state, cx).await
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        view(Link::new(|page: &mut View, cx| {
            page.note = Some(format!("Left {}", page.data().name));
            page.id += 1;
            for label in ["name", "unseen", "total", "seen"] {
                cx.add_beside(label);
            }
        }))
    }
}

/// The customer's page, with `mark` as its link.
fn view(mark: impl Component<View> + 'static) -> Box<dyn Component<View>> {
    Box::new(SeenView {
        name: Label::new(|page: &View| page.data().name.clone()).with_markup_id(),
        unseen: Label::new(|page: &View| page.data().orders.len().saturating_sub(page.seen)).with_markup_id(),
        total: Label::new(|page: &View| page.data().orders.len()).with_markup_id(),
        seen: Label::new(InState(lens!(Shown => seen))).with_markup_id(),
        orders: ListView::new(
            |page: &View| page.data().orders.iter().map(|order| order.id).collect::<Vec<_>>(),
            |id: u32| seen_view::Orders {
                product: Label::new(move |page: &View| {
                    let order = page.data().orders.iter().find(|order| order.id == id);
                    order.map(|order| order.product.clone()).unwrap_or_default()
                }),
            },
        ),
        notes: InState(
            Container::new(seen_view::Notes {
                note: Label::new(lens!(Shown => note?)),
                clear: Link::new(|shown: &mut Shown, _| shown.note = None),
            })
            .visible_when(|shown: &Shown| shown.note.is_some()),
        ),
        mark,
    })
}

// A store that keeps what it is given, as a `MemoryStore` does, and the size of each state; and gives the states back
// as of a newer format when asked to.

#[derive(Clone, Default)]
struct Sizes(Arc<Mutex<Vec<Bytes>>>, Arc<AtomicBool>);

impl Sizes {
    fn saved(&self) -> Vec<Bytes> {
        self.0.lock().unwrap().clone()
    }
}

struct Recording {
    store: MemoryStore,
    states: Sizes,
}

impl StateStore for Recording {
    fn save<'a>(&'a self, key: &'a StateKey, state: Bytes, ttl: Duration) -> BoxFuture<'a, Result<StateToken>> {
        self.states.0.lock().unwrap().push(state.clone());
        self.store.save(key, state, ttl)
    }

    fn load<'a>(&'a self, session: &'a SessionId, token: &'a StateToken) -> BoxFuture<'a, Result<Option<StoredState>>> {
        let newer = self.states.1.load(Ordering::Relaxed);
        Box::pin(async move {
            let mut stored = self.store.load(session, token).await?;
            if let Some(stored) = stored.as_mut().filter(|_| newer) {
                // As a server of a newer version writes it (#233).
                let mut state = stored.state.to_vec();
                state[0] = bails::state::PAGE_STATE_FORMAT + 1;
                stored.state = Bytes::from(state);
            }
            Ok(stored)
        })
    }

    fn spends_renders(&self) -> bool {
        self.store.spends_renders()
    }

    fn spend<'a>(&'a self, render: &'a RenderKey, ttl: Duration) -> BoxFuture<'a, Result<Spend>> {
        self.store.spend(render, ttl)
    }
}

/// A tester of an application whose states may take `limit` bytes, with the database in every request's extensions,
/// as a `tower` layer would put it there; and the states the application stores.
fn tester(db: &Db, limit: usize) -> (Tester, Sizes) {
    let states = Sizes::default();
    let store = Recording {
        store: MemoryStore::new(),
        states: states.clone(),
    };
    let app = App::builder()
        .mount::<CustomerPage>("/customers/{id}")
        .store(store)
        .state_limit(limit)
        .mode(Mode::Development)
        .build();
    (Tester::new(app).with_extension(db.clone()), states)
}

fn customer(id: u64) -> CustomerId {
    CustomerId { id }
}

// The tests.

#[tokio::test]
async fn the_page_keeps_the_id_and_shows_the_customer_it_loads_for_each_request() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 2);
    let (mut tester, states) = tester(&db, 64 * 1024);

    tester.start::<CustomerPage>(customer(42)).await;

    tester
        .assert_page::<CustomerPage>()
        .assert_text("name", "Ana Gómez")
        .assert_text("unseen", "2")
        .assert_text("total", "2")
        .assert_text("seen", "0")
        .assert_text("orders:2:product", "Product 2");
    assert_eq!(db.reads(), 1, "loaded once for the fresh visit");
    let stored = states.saved();
    assert_eq!(stored.len(), 1);
    assert!(
        !stored[0].windows(3).any(|bytes| bytes == b"Ana"),
        "the customer is not stored: {:?}",
        stored[0]
    );

    tester.click("mark").await;
    assert_eq!(db.reads(), 3, "and once for the event, once for the new version");
    tester.reload().await;
    tester.assert_text("name", "Ana Gómez");
    assert_eq!(db.reads(), 4, "and once for a reload");
    assert_eq!(states.saved().len(), 2, "a reload stores nothing");
}

#[tokio::test]
async fn the_application_puts_a_value_into_every_requests_extensions_unless_a_layer_did() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 2);
    let app = App::builder()
        .mount::<CustomerPage>("/customers/{id}")
        .extension(db.clone())
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app.clone());
    tester
        .start::<CustomerPage>(customer(42))
        .await
        .assert_text("name", "Ana Gómez");
    assert_eq!(db.reads(), 1);

    let layered = Db::default();
    layered.put(42, "Luis Pérez", 1);
    let mut tester = Tester::new(app).with_extension(layered.clone());
    tester
        .start::<CustomerPage>(customer(42))
        .await
        .assert_text("name", "Luis Pérez");
    assert_eq!((db.reads(), layered.reads()), (1, 1), "the layer's value wins");
}

#[tokio::test]
async fn a_change_in_the_database_between_two_requests_shows_on_reload() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 2);
    let (mut tester, _) = tester(&db, 64 * 1024);
    tester.start::<CustomerPage>(customer(42)).await;
    tester.click("mark").await;
    let version = tester.url().to_owned();

    db.change(42, |customer| {
        customer.name = "Ana Gómez de Ruiz".into();
        customer.orders.remove(0);
        customer.orders.push(Order {
            id: 9,
            product: "Pears".into(),
        });
    });
    tester.reload().await;

    assert_eq!(tester.url(), version, "the same version of the state");
    tester
        .assert_text("name", "Ana Gómez de Ruiz")
        .assert_text("orders:9:product", "Pears")
        .assert_invisible("orders:1");
}

#[tokio::test]
async fn an_event_handler_reads_the_data_and_changes_the_state() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 3);
    let (mut tester, _) = tester(&db, 64 * 1024);
    tester.start::<CustomerPage>(customer(42)).await;
    tester.assert_invisible("notes");

    tester.click("mark").await;

    tester
        .assert_text("unseen", "0")
        .assert_text("seen", "3")
        .assert_text("notes:note", "Ana Gómez seen");

    db.change(42, |customer| {
        customer.orders.push(Order {
            id: 4,
            product: "Plums".into(),
        });
    });
    tester.reload().await;
    tester.assert_text("unseen", "1").assert_text("total", "4");

    tester.click("notes:clear").await;
    tester.assert_invisible("notes").assert_text("seen", "3");
}

#[tokio::test]
async fn an_ajax_answer_shows_the_data_loaded_again_for_the_changed_state() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 3);
    db.put(43, "Luis Pérez", 1);
    let app = App::builder()
        .mount::<BrowsePage>("/browse/{id}")
        .mode(Mode::Development)
        .build();
    let mut tester = Tester::new(app).with_extension(db.clone());
    tester.start::<BrowsePage>(customer(42)).await;
    tester.assert_text("name", "Ana Gómez").assert_text("total", "3");
    let reads = db.reads();

    tester.click("mark").await;

    tester
        .assert_updated("name")
        .assert_updated("total")
        .assert_text("name", "Luis Pérez")
        .assert_text("total", "1")
        .assert_text("unseen", "1");
    assert_eq!(
        db.reads() - reads,
        2,
        "once for the handler, which reads Ana, and once for the answer, which shows Luis"
    );
    tester.reload().await;
    tester
        .assert_text("name", "Luis Pérez")
        .assert_text("notes:note", "Left Ana Gómez");
}

#[tokio::test]
async fn the_stored_state_does_not_grow_with_the_data() {
    let db = Db::default();
    db.put(42, "Ana", 1);
    db.put(43, "Luis", 5000);
    // 33 bytes, the format's (#233), the empty list of the components that left (#766), the empty list of the rows
    // that hear their presence (#782) and that of the components that do (#842).
    let (mut tester, states) = tester(&db, 37);

    tester.start::<CustomerPage>(customer(42)).await;
    tester.assert_status(StatusCode::OK);
    tester.start::<CustomerPage>(customer(43)).await;
    tester.assert_status(StatusCode::OK).assert_text("total", "5000");

    assert!(
        tester.html().len() > 100_000,
        "the page shows the data: {} bytes",
        tester.html().len()
    );
    let sizes: Vec<usize> = states.saved().iter().map(Bytes::len).collect();
    assert_eq!(sizes[0], sizes[1], "{sizes:?}");
    assert!(sizes[1] <= 36, "{sizes:?}");

    tester.click("mark").await;
    tester.assert_text("seen", "5000");
    assert!(states.saved().iter().all(|state| state.len() <= 37));
}

#[tokio::test]
async fn data_that_is_not_there_is_not_found() {
    let db = Db::default();
    let (mut tester, states) = tester(&db, 64 * 1024);

    tester.start::<CustomerPage>(customer(42)).await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert!(states.saved().is_empty(), "nothing stored for a page that is not there");

    db.put(42, "Ana", 1);
    tester.start::<CustomerPage>(customer(42)).await;
    db.customers.lock().unwrap().remove(&42);
    tester.click("mark").await;
    tester.assert_status(StatusCode::NOT_FOUND);

    db.put(42, "Ana", 1);
    tester.start::<CustomerPage>(customer(42)).await;
    tester.click("mark").await;
    db.customers.lock().unwrap().remove(&42);
    tester.reload().await;
    tester.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(
        states.saved().len(),
        3,
        "the two fresh visits and the click, none for the deleted customer"
    );
}

// The tree of a page with data, walked as events and Ajax updates walk it.

#[test]
fn components_over_the_state_alone_are_found_and_walked_inside_a_tree_over_the_data() {
    let page = Loaded::new(
        Shown {
            id: 42,
            seen: 1,
            note: Some("a note".into()),
        },
        Customer {
            name: "Ana".into(),
            orders: Vec::new(),
        },
    );
    let root = CustomerPage::build(&page);

    let html = common::render(root.as_ref(), &page, Mode::Production);
    assert!(html.contains("<h1 id=\"bails-name\">Ana</h1>"), "{html}");
    assert!(html.contains("<span id=\"bails-seen\">1</span>"), "{html}");
    assert_eq!(
        common::render_at(root.as_ref(), "notes:note", &page).as_deref(),
        Some("<p id=\"bails-notes:note\">a note</p>")
    );
    let notes = root.child(bails::Markup::empty(), &page, "notes").expect("the notes");
    let mut ids = Vec::new();
    notes
        .component()
        .for_each_child(notes.markup(), &page, &mut |id, child: Child<'_, View>| {
            assert!(child.component().is_visible(&page));
            ids.push(id.to_owned());
            Ok(())
        })
        .unwrap();
    assert_eq!(ids, ["note", "clear"]);
}

#[tokio::test]
async fn a_version_of_a_newer_format_has_expired_and_nothing_is_written_over_it() {
    let db = Db::default();
    db.put(42, "Ana Gómez", 2);
    let (mut tester, states) = tester(&db, 64 * 1024);
    tester
        .start::<CustomerPage>(customer(42))
        .await
        .assert_status(StatusCode::OK);
    let saved = states.saved().len();

    // Its handler does not run: the page has expired, and the browser starts it again.
    states.1.store(true, Ordering::Relaxed);
    tester.click("mark").await;
    tester.assert_text("seen", "0").assert_text("unseen", "2");
    assert_eq!(
        states.saved().len(),
        saved + 1,
        "the event made no version, the page started again made one"
    );
}

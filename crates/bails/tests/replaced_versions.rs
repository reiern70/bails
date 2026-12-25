//! The version an Ajax answer replaces in the address bar (#591): the back button no longer reaches it, so the
//! application lets the store go of it, and a backed store removes it from its backing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bails::state::{BackedStore, Backing, FileBacking, Found, InstanceId, Record};
use bails::{
    App, BoxFuture, Component, ComponentExt, Handle, Label, Link, Mode, Page, PageContext, Result, SessionId, StateKey,
    template,
};
use bails_test::Tester;
use serde::{Deserialize, Serialize};

const COUNT: Handle = Handle::new();

#[template("templates/replaced.html")]
struct ReplacedView;

#[derive(Default, Serialize, Deserialize)]
struct Count {
    count: u32,
}

struct CounterPage;

impl Page for CounterPage {
    type Params = ();
    type State = Count;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Count> {
        Ok(Count::default())
    }

    fn build(_state: &Count) -> Box<dyn Component<Count>> {
        Box::new(ReplacedView {
            count: Label::new(|count: &Count| count.count).handle(COUNT),
            update: Link::new(|count: &mut Count, cx| {
                count.count += 1;
                cx.add(&COUNT);
            }),
            increment: Link::new(|count: &mut Count, _cx| count.count += 1),
            same: Link::new(|_count: &mut Count, cx| cx.add(&COUNT)),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Noted {
    Wrote(u32),
    Forgot(u32),
}

/// A backing on disk that notes the versions written and forgotten.
#[derive(Clone)]
struct Noting {
    backing: Arc<FileBacking>,
    noted: Arc<Mutex<Vec<Noted>>>,
}

impl Backing for Noting {
    fn write(&self, record: Record) -> BoxFuture<'_, Result<()>> {
        self.noted.lock().unwrap().push(Noted::Wrote(record.key.version));
        self.backing.write(record)
    }

    fn read<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<Found>> {
        self.backing.read(key)
    }

    fn forget<'a>(&'a self, key: &'a StateKey) -> BoxFuture<'a, Result<()>> {
        self.noted.lock().unwrap().push(Noted::Forgot(key.version));
        self.backing.forget(key)
    }

    fn remove_session<'a>(&'a self, session: &'a SessionId) -> BoxFuture<'a, Result<()>> {
        self.backing.remove_session(session)
    }

    fn clean_up(&self) -> BoxFuture<'_, Result<()>> {
        self.backing.clean_up()
    }
}

/// A folder of its own in the system's temporary one, removed when it goes.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(std::env::temp_dir().join(format!("bails-replaced-{name}")))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn an_ajax_answer_lets_the_backing_go_of_the_version_it_replaced_in_the_address_bar() {
    let folder = Folder::new();
    let backing = Noting {
        backing: Arc::new(FileBacking::open(&folder.0).unwrap()),
        noted: Arc::default(),
    };
    let mut tester = Tester::new(
        App::builder()
            .mount::<CounterPage>("/counter")
            .store(BackedStore::new(backing.clone()))
            .mode(Mode::Development)
            .build(),
    );
    tester.start::<CounterPage>(()).await;
    let session = tester.session_id().expect("the page made a session");

    tester.fire("update", "click").await;
    assert!(tester.ajax_answer().is_some(), "the event was answered in place");
    tester.fire("same", "click").await;
    tester.click("increment").await;
    tester.fire("update", "click").await;
    tester.assert_text("count", "3");

    let noted = backing.noted.lock().unwrap().clone();
    let [
        Noted::Wrote(opened),
        Noted::Wrote(updated),
        Noted::Forgot(replaced),
        Noted::Wrote(kept),
        Noted::Wrote(followed),
        Noted::Wrote(last),
        Noted::Forgot(replaced_again),
    ] = noted[..]
    else {
        panic!("the backing saw {noted:?}");
    };
    assert_eq!(
        (replaced, kept, replaced_again),
        (opened, updated, followed),
        "each Ajax answer that moved the address bar on forgot the version it came from, and no other: {noted:?}"
    );

    let key = |version| StateKey {
        session: session.clone(),
        instance: only_page(&folder),
        version,
        tab: None,
    };
    let found = async |version| backing.read(&key(version)).await.unwrap().version.is_some();
    assert!(!found(opened).await, "the version opened stayed in the backing");
    assert!(found(updated).await, "the version the back button reaches is gone");
    assert!(
        !found(followed).await,
        "the version a later Ajax answer replaced stayed"
    );
    assert!(found(last).await, "the version in the address bar is gone");
}

/// The page whose file is the only one of the only session's in `folder`.
fn only_page(folder: &Folder) -> InstanceId {
    let only = |path: &Path| {
        let mut entries = std::fs::read_dir(path).unwrap().flatten();
        let entry = entries.next().expect("one entry");
        assert!(entries.next().is_none(), "more than one entry in {}", path.display());
        entry.path()
    };
    let page = only(&only(&folder.0));
    let name = page.file_stem().and_then(|name| name.to_str()).unwrap();
    InstanceId(u64::from_str_radix(name, 16).unwrap())
}

//! The look of the parts the widgets' server side writes (#223): the CRUD panel's buttons, its two tables and its
//! dialogs' frames, and the wizard's buttons. Without a look, and in Antilia's, the page is written as before, byte
//! for byte; in Bootstrap's, those parts take Bootstrap's classes too, whether the widgets' own `look` gives it, a
//! component around them in it, or the application's (#301), and the widgets' own wins over the application's. Driven
//! with the tester, without the client, so each step loads the page whole.

use antilia_widgets::crud::{Columns, Crud, CrudState, DELETE_ACTION, DELETE_EVENT, EDIT_ACTION, row_event};
use antilia_widgets::table::Column;
use antilia_widgets::wizard::WizardState;
use antilia_widgets::{Look, LookExt, WidgetTextsExt, WidgetsExt, Wizard, fields};
use bails::data::{InRequest, MemoryRecords};
use bails::table::{TableRows, TableTextsExt};
use bails::{
    App, Component, Container, DataPage, InState, Keyed, Label, Loaded, Mode, PageContext, Result, TextField, Texts,
    lens, template,
};
use bails_test::{StatusCode, Tester, without_renders};
use serde::{Deserialize, Serialize};

const TEXTS: &str = "
name = Name
first = First
second = Second
";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Product {
    id: u64,
    name: String,
}

impl Keyed for Product {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

fn store() -> MemoryRecords<Product> {
    MemoryRecords::builder(|product: &mut Product, id| product.id = id)
        .filter(|product: &Product, text: &String| product.name.contains(text.as_str()))
        .sort("name", |a: &Product, b: &Product| a.name.cmp(&b.name))
        .records((1..=3).map(|id| Product {
            id,
            name: format!("Product {id}"),
        }))
        .build()
}

const PRODUCTS: InRequest<MemoryRecords<Product>> = InRequest::new();

const PER_PAGE: u64 = 10;

#[template("templates/desk.html")]
struct DeskView;

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    products: CrudState<Product>,
    wizard: WizardState,
    name: String,
    look: Look,
}

struct Shown {
    products: TableRows<Product>,
}

type View = Loaded<Desk, Shown>;

/// The panel and the wizard without a look.
const NONE: u8 = 0;
/// In the look of the page's state, Antilia's.
const ANTILIA: u8 = 1;
/// In the look of the page's state, Bootstrap's.
const BOOTSTRAP: u8 = 2;
/// Without a look, in an application whose look is Bootstrap's (#301).
const APP: u8 = 3;
/// In the look of the page's state, Antilia's, in an application whose look is Bootstrap's.
const ANTILIA_IN_APP: u8 = 4;
/// Without a look, each in a component in the look of the page's state, Bootstrap's ([`LookExt::look`]).
const AROUND: u8 = 5;

/// The desk: a CRUD panel and a wizard, built as `LOOK` says.
struct DeskPage<const LOOK: u8>;

impl<const LOOK: u8> DataPage for DeskPage<LOOK> {
    type Params = ();
    type State = Desk;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Desk> {
        Ok(Desk {
            look: if LOOK == BOOTSTRAP || LOOK == AROUND {
                Look::BOOTSTRAP
            } else {
                Look::ANTILIA
            },
            ..Desk::default()
        })
    }

    async fn load(desk: &Desk, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: desk.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        let products = Crud::new(PRODUCTS, InState(lens!(Desk => products)), |page: &View| {
            &page.data().products
        })
        .rows_per_page(PER_PAGE);
        let wizard = Wizard::new(InState(lens!(Desk => wizard)));
        let (products, wizard) = if matches!(LOOK, NONE | APP | AROUND) {
            (products, wizard)
        } else {
            (
                products.look(|page: &View| page.look),
                wizard.look(|page: &View| page.look),
            )
        };
        let products = products.with_children(desk_view::Products {
            columns: Columns::new(desk_view::products::Columns {
                name: Column::new(fields!(Product: name)).sortable("name"),
            }),
            form: Container::new(desk_view::products::Form {
                name: TextField::new(lens!(Product => name)),
            }),
        });
        let wizard = wizard.with_children(desk_view::Wizard {
            first: Container::new(desk_view::wizard::First {
                name: TextField::new(InState(lens!(Desk => name))),
            }),
            second: Container::new(desk_view::wizard::Second {
                end: Label::new(|_: &View| "The end."),
            }),
        });
        if LOOK == AROUND {
            return Box::new(DeskView {
                products: LookExt::look(products, |page: &View| page.look),
                wizard: LookExt::look(wizard, |page: &View| page.look),
            });
        }
        Box::new(DeskView { products, wizard })
    }
}

/// The application of the desk built as `LOOK` says, at the same address whatever it is.
fn app<const LOOK: u8>() -> App {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .table_texts(&["en"])
        .build()
        .expect("the texts read");
    let app = App::builder()
        .mount::<DeskPage<LOOK>>("/desk")
        .texts(texts)
        .widgets()
        .mode(Mode::Development);
    if matches!(LOOK, APP | ANTILIA_IN_APP) {
        app.default_look(|_| Look::BOOTSTRAP).build()
    } else {
        app.build()
    }
}

/// A tester of the desk built as `LOOK` says, without the client.
async fn desk<const LOOK: u8>() -> Tester {
    let mut tester = Tester::new(app::<LOOK>()).with_extension(store());
    tester.set_javascript(false);
    tester.start::<DeskPage<LOOK>>(()).await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The page as `tester` shows it, without what two pages built alike differ in: the renders' ids, the state's id,
/// the page's token, the instance's public id (#180), the links' keys and the nonce.
fn written(tester: &Tester) -> String {
    let mut html = without_renders(tester.html());
    for name in ["bails-state", "bails-token", "bails-page"] {
        let meta = format!("<meta name=\"{name}\" content=\"");
        let at = html.find(&meta).expect("the page has its meta") + meta.len();
        let value = html[at..at + html[at..].find('"').expect("the meta ends")].to_owned();
        html = html.replace(&value, name);
    }
    if let Some(nonce) = tester.nonce().filter(|nonce| !nonce.is_empty()) {
        html = html.replace(nonce, "nonce");
    }
    without_keys(&html)
}

/// `html` without the links' keys, `~` and 22 characters.
fn without_keys(html: &str) -> String {
    const KEY: usize = 22;
    let url_safe = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut from = 0;
    for (tilde, _) in html.match_indices('~') {
        let end = tilde + 1 + KEY;
        if tilde >= from
            && end <= bytes.len()
            && bytes[tilde + 1..end].iter().all(|&byte| url_safe(byte))
            && bytes.get(end).is_none_or(|&byte| !url_safe(byte))
        {
            out.push_str(&html[from..tilde]);
            from = end;
        }
    }
    out.push_str(&html[from..]);
    out
}

/// The address of the plain table's link `action` of the product `1`, whose classes are `classes`.
fn link(tester: &Tester, classes: &str, action: &str) -> String {
    let html = tester.html();
    let class = format!("class=\"{classes} {action}\" href=\"");
    let event = if action == DELETE_ACTION { DELETE_EVENT } else { "edit" };
    let target = format!("e=products.{}~", row_event(event, "1"));
    html.match_indices(&class)
        .map(|(at, _)| {
            let rest = &html[at + class.len()..];
            &rest[..rest.find('"').expect("the link's href ends")]
        })
        .find(|href| href.contains(&target))
        .unwrap_or_else(|| panic!("no link {action} of the product 1 with the classes {classes}"))
        .replace("&amp;", "&")
}

/// Shows the next step of the wizard, its first step's name filled.
async fn next(tester: &mut Tester) {
    tester
        .form("wizard:form")
        .fill("body:first:name", "Ana")
        .submit_with("next")
        .await;
    tester.assert_status(StatusCode::OK);
}

/// Each step of the desk the tests go through: as it starts, with the dialog that edits open, with the one that asks
/// before deleting open, and at the wizard's last step.
async fn steps<const LOOK: u8>(button: &str) -> Vec<String> {
    let mut tester = desk::<LOOK>().await;
    let mut shown = vec![written(&tester)];
    tester.click("products:toolbar:new").await;
    tester.assert_status(StatusCode::OK);
    shown.push(written(&tester));
    let delete = link(&tester, button, DELETE_ACTION);
    tester.get(&delete).await;
    tester.assert_status(StatusCode::OK);
    shown.push(written(&tester));
    next(&mut tester).await;
    shown.push(written(&tester));
    shown
}

#[tokio::test]
async fn without_a_look_and_in_antilias_the_page_is_written_as_before() {
    let antilia_button = "ant-button ant-button--small";
    let before = steps::<NONE>(antilia_button).await;
    let antilia = steps::<ANTILIA>(antilia_button).await;
    assert_eq!(before.len(), antilia.len());
    for (step, (before, antilia)) in before.iter().zip(&antilia).enumerate() {
        assert_eq!(before, antilia, "step {step} is written as without a look");
    }

    // The parts as they were written before the looks.
    let [start, editing, deleting, last] = &antilia[..] else {
        panic!("four steps");
    };
    for part in [
        "class=\"ant-data-table antilia-crud-table\"",
        "<div class=\"navigatorLabel\"><div data-bails-navigation=\"label\" role=\"status\"></div></div>\
         <div class=\"navigator\"><div><a class=\"first\"",
        "class=\"ant-button ant-button--small antilia-crud-edit\" href=\"",
        "class=\"ant-data-table antilia-crud-plain\"",
        "class=\"ant-button ant-button--primary antilia-wizard-next\"",
    ] {
        assert!(start.contains(part), "the page has {part}");
    }
    let frame = "<div class=\"modal-dialog-overlay\"><div class=\"modal-dialog modal-dialog-medium \
                 modal-dialog-draggable modal-dialog-foldable modal-dialog-sized\" role=\"dialog\" aria-modal=\"true\" \
                 tabindex=\"0\"><div class=\"modal-dialog-content\">";
    assert!(editing.contains(frame), "the dialog's frame is Antilia's");
    assert!(
        editing.contains("class=\"ant-button ant-button--primary\""),
        "Save is Antilia's"
    );
    assert!(
        deleting.contains("class=\"ant-button ant-button--danger\""),
        "Delete is Antilia's"
    );
    assert!(
        last.contains("class=\"ant-button antilia-wizard-previous\""),
        "Previous is Antilia's"
    );
}

#[tokio::test]
async fn the_widgets_own_look_wins_over_the_applications() {
    let antilia_button = "ant-button ant-button--small";
    let before = steps::<NONE>(antilia_button).await;
    let own = steps::<ANTILIA_IN_APP>(antilia_button).await;
    assert_eq!(before.len(), own.len());
    for (step, (before, own)) in before.iter().zip(&own).enumerate() {
        assert_eq!(before, own, "step {step} is written in Antilia's look");
    }
}

#[tokio::test]
async fn in_the_applications_look_the_page_is_written_as_in_the_widgets_own() {
    let button = "ant-button btn ant-button--small btn-sm";
    let own = steps::<BOOTSTRAP>(button).await;
    let app = steps::<APP>(button).await;
    assert_eq!(own.len(), app.len());
    for (step, (own, app)) in own.iter().zip(&app).enumerate() {
        assert_eq!(own, app, "step {step} is written as in the widgets' own Bootstrap look");
    }
}

#[tokio::test]
async fn in_bootstraps_look_the_parts_take_bootstraps_classes_too() {
    bootstraps::<BOOTSTRAP>().await;
}

#[tokio::test]
async fn in_a_component_in_bootstraps_look_the_parts_take_bootstraps_classes_too() {
    let tester = bootstraps::<AROUND>().await;
    tester.assert_attribute("wizard", "data-antilia-look", "bootstrap");
}

/// Goes through the desk built as `LOOK` says, in Bootstrap's look, and checks the parts take Bootstrap's classes.
async fn bootstraps<const LOOK: u8>() -> Tester {
    let mut tester = desk::<LOOK>().await;
    tester
        .assert_attribute(
            "products:toolbar:new",
            "class",
            "ant-button ant-button--primary antilia-crud-new btn btn-primary",
        )
        .assert_attribute("products:toolbar:search:find", "class", "ant-button btn")
        .assert_attribute(
            "products:table",
            "class",
            "ant-data-table table table-hover antilia-crud-table",
        )
        .assert_attribute(
            "products:plain",
            "class",
            "ant-data-table antilia-crud-plain table table-hover",
        )
        .assert_attribute(
            "wizard:form:next",
            "class",
            "ant-button ant-button--primary antilia-wizard-next btn btn-primary",
        )
        .assert_contains("<div class=\"navigatorLabel text-body-secondary\">")
        .assert_contains("<div class=\"pagination pagination-sm\"><a class=\"first page-link\"");
    let small = "ant-button btn ant-button--small btn-sm";
    assert!(
        tester.html().contains(&format!("{small} {EDIT_ACTION}")),
        "the rows' actions are Bootstrap's small buttons"
    );

    tester.click("products:toolbar:new").await;
    tester
        .assert_contains("<div class=\"modal-dialog-content modal-content\">")
        .assert_attribute(
            "products:edit:form:save",
            "class",
            "ant-button ant-button--primary btn btn-primary",
        )
        .assert_attribute("products:edit:form:cancel", "class", "ant-button btn");

    let delete = link(&tester, small, DELETE_ACTION);
    tester.get(&delete).await;
    tester
        .assert_attribute(
            "products:delete:confirm:yes",
            "class",
            "ant-button ant-button--danger btn btn-danger",
        )
        .assert_attribute("products:delete:confirm:no", "class", "ant-button btn");

    next(&mut tester).await;
    tester.assert_attribute(
        "wizard:form:previous",
        "class",
        "ant-button antilia-wizard-previous btn",
    );
    tester
}

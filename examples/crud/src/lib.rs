//! A shop's products in the CRUD panel of `antilia-widgets` (#155): listed a page at a time in the data table of
//! Advanced Widgets, searched by name or category, sorted by name, category, price or the day they were added; a new
//! one created and one edited in a dialog with the application's form, and one deleted after a question.
//!
//! The products are rows of a table of SQLite ([`product`]), read and written by `bails-sqlx`'s
//! [`SqlRecords`](bails_sqlx::records::SqlRecords): each at the version it was read at, so that an edit does not
//! overwrite what another user saved since. The records hold the database's pool, which the application puts into
//! every request's extensions; the page's components hold [`PRODUCTS`], an [`InRequest`] that finds them in each
//! request.
//!
//! The form is the application's own, as any form of Bails: a text field for the name, required; a text field for the
//! price, a decimal number of cents above zero; the drop-down of Advanced Widgets for the category; and its date
//! picker for the day the product was added. The panel checks the whole product too: a toy costs at most 200.00.
//!
//! Above the panel, a line counts the products the user added, saved and deleted since opening the page. It does not
//! know the panel, nor the panel it: once it wrote a product, the panel announces a [`Changed`] to the page (#185), and
//! the line hears it with [`on_announce`](bails::ComponentExt::on_announce), counts it and has itself rendered again.
//!
//! Without JavaScript, Bails' own table shows the same products, its rows' links edit and delete them, and the dialogs
//! are forms the browser posts; the line counts the same, in the page the browser loads again.
//!
//! Its texts are in English, Spanish, French and German, in Fluent bundles in `texts/`; the links at the top choose
//! one, which the session keeps, or else the browser's `Accept-Language` does.
//!
//! `main.rs` serves the application on Axum, and `tests/crud.rs` drives it with the tester.

pub mod product;

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState};
use antilia_widgets::table::{Column, TableData};
use antilia_widgets::{DatePicker, Dropdown, Notifications, WidgetTextsExt, WidgetsExt, fields};
use bails::asset::Asset;
use bails::data::InRequest;
use bails::form::{Range, ValidationError};
use bails::table::TableTextsExt;
use bails::{
    App, AppBuilder, Args, Component, ComponentExt, Container, DataPage, Head, InState, Language, Link, Loaded, Markup,
    Mode, PageContext, RenderContext, Result, TextField, Texts, lens, template,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

pub use product::{Category, Product, Products};

#[template("page.html")]
struct PageView;

/// The page's style sheet, next to the code, served by the application with a hash of its content in its URL and read
/// again in development (#255).
pub static STYLE: Asset = bails::asset!("page.css");

/// The products of the request: those the application puts into its extensions, over the database's pool.
pub const PRODUCTS: InRequest<Products> = InRequest::new();

/// How many products a page of the table shows.
pub const PER_PAGE: u64 = 10;

/// The highest price of a toy.
pub fn toy_price_limit() -> Decimal {
    Decimal::new(20_000, 2)
}

/// What the page keeps between requests: the table's page, sort and search, the product the dialog edits, and what the
/// user changed since opening the page. Never a page of products.
#[derive(Default, Serialize, Deserialize)]
pub struct Shop {
    /// The panel's state.
    pub products: CrudState<Product>,
    /// What the user changed since opening the page, as the panel announced it.
    pub changes: Changes,
}

/// How many products the user added, saved and deleted since opening the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changes {
    /// The products added.
    pub added: u32,
    /// The products saved.
    pub saved: u32,
    /// The products deleted.
    pub deleted: u32,
}

impl Changes {
    /// Counts what the panel announced it wrote.
    pub fn count(&mut self, changed: &Changed<Product>) {
        match changed {
            Changed::Added { .. } => self.added += 1,
            Changed::Saved { .. } => self.saved += 1,
            Changed::Deleted { .. } => self.deleted += 1,
            // What a later version of the panel announces, which this line does not count.
            _ => {}
        }
    }
}

/// The line that tells what the user changed since opening the page: the text `changes` of the page, with the counts.
/// The page's one component of its own, it asks for the page's style sheet too.
struct ChangesLine;

impl Component<View> for ChangesLine {
    fn render(&self, markup: &Markup, page: &View, cx: &mut RenderContext<'_>) -> Result<()> {
        let Changes { added, saved, deleted } = page.changes;
        let args = Args::new()
            .with("changes", added + saved + deleted)
            .with("added", added)
            .with("saved", saved)
            .with("deleted", deleted);
        let text = cx.text_with("changes", &args)?;
        cx.open_tag(markup);
        cx.out().text(&text);
        cx.close_tag(markup);
        Ok(())
    }

    fn head(&self, _page: &View, head: &mut Head<'_>) -> Result<()> {
        head.style(STYLE.url());
        Ok(())
    }
}

/// What the page loads for each request: the page of products its table shows.
pub struct Shown {
    /// The products of the page shown.
    pub products: TableData<Product>,
}

/// What the page's tree reads: its state, with the products loaded for it.
pub type View = Loaded<Shop, Shown>;

/// The page of the products, at `/`.
pub struct ShopPage;

impl DataPage for ShopPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), _cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop::default())
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(_page: &View) -> Box<dyn Component<View>> {
        Box::new(PageView {
            site_bar: SiteBar::new(),
            // The language the user chooses is kept in the session: it wins over the browser's `Accept-Language`.
            languages: Container::new(page_view::Languages {
                en: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("en"))),
                es: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("es"))),
                fr: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("fr"))),
                de: Link::new(|_page: &mut View, cx| cx.set_language(Language::parse("de"))),
            }),
            notifications: Notifications::new(),
            // Hears what the panel announces once it wrote a product, and has itself rendered again.
            changes: ChangesLine
                .with_markup_id()
                .on_announce(|changed: &Changed<Product>, page: &mut View, cx| {
                    page.changes.count(changed);
                    cx.add(cx.path().clone());
                }),
            products: Crud::new(PRODUCTS, InState(lens!(Shop => products)), |page: &View| {
                &page.data().products
            })
            .rows_per_page(PER_PAGE)
            .with_children(page_view::Products {
                columns: Columns::new(page_view::products::Columns {
                    name: Column::new(fields!(Product: name)).sortable("name"),
                    category: Column::new(fields!(Product: category)).sortable("category"),
                    price: Column::new(fields!(Product: price)).sortable("price"),
                    added: Column::new(fields!(Product: added)).sortable("added"),
                }),
                form: Container::new(page_view::products::Form {
                    name: TextField::new(lens!(Product => name)).required(),
                    // The price as people type it in the request's locale: 12,50 in Spain (#244).
                    price: TextField::new(lens!(Product => price))
                        .localized()
                        .required()
                        .validator(Range::between(Decimal::new(1, 2), Decimal::new(9_999_999, 2)))
                        .validator(|price: &Option<Decimal>| match price {
                            Some(price) if price.normalize().scale() > 2 => Err(ValidationError::new("cents")),
                            _ => Ok(()),
                        }),
                    category: Dropdown::new(lens!(Product => category), categories)
                        .renderer((category_name, category_name))
                        .required(),
                    added: DatePicker::new(lens!(Product => added)).required(),
                }),
            })
            .describe(|product: &Product| product.name.clone())
            .validator(|product: &Product| match (product.category, product.price) {
                (Some(Category::Toys), Some(price)) if price > toy_price_limit() => {
                    Err(ValidationError::new("toy-too-expensive")
                        .with("max", toy_price_limit())
                        .at("price"))
                }
                _ => Ok(()),
            }),
        })
    }
}

/// The choices of the category's drop-down: none, which the form refuses, then each category.
fn categories(_product: &Product) -> Vec<Option<Category>> {
    let mut categories = vec![None];
    categories.extend(Category::ALL.map(Some));
    categories
}

/// The name of a choice of the category's drop-down, its option's value and its label; empty for none.
fn category_name(category: &Option<Category>) -> String {
    category.map(Category::name).unwrap_or_default().to_owned()
}

/// The application's texts, in English, Spanish, French and German, with the widgets' and the table's.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .widget_texts(&["en", "es", "fr", "de"])
        .table_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the shop's texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It puts `products` into every request's extensions, where [`PRODUCTS`] finds them, and serves
/// the widgets' scripts and style sheets, and the page's.
pub fn app(mode: Mode, products: Products) -> App {
    builder(mode, products).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode, products: Products) -> AppBuilder {
    App::builder()
        .mount::<ShopPage>("/")
        .extension(products)
        .texts(texts())
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .asset(&STYLE)
        .mode(mode)
}

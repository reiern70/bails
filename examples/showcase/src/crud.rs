//! The CRUD panel on a shop's products in SQLite, `/crud` (#155, #456): listed a page at a time in the JSON grid of
//! Advanced Widgets (#790), its rows filled from JSON, its columns chosen, moved and resized; searched by name or
//! category, sorted by name, category, price or the day they were added; a new one created and one edited in a dialog
//! with the application's form, and one deleted after a question.
//!
//! The products are rows of a table of SQLite ([`product`](crate::product)), read and written by `bails-sqlx`'s
//! [`SqlCrud`](bails_sqlx::records::SqlCrud): each at the version it was read at, so that an edit does not
//! overwrite what another user saved since. The records hold the database's pool, which the application puts into
//! every request's extensions; the page's components hold [`PRODUCTS`], an [`InRequest`] that finds them in each
//! request.
//!
//! The form is the application's own: a text field for the name, required; a text field for the price, a decimal
//! number of cents above zero; the drop-down of Advanced Widgets for the category; and its date picker for the day the
//! product was added. The panel checks the whole product too: a toy costs at most 200.00.
//!
//! Above the panel, a line counts the products the user added, saved and deleted since opening the page: once the
//! panel wrote a product, it announces a [`Changed`] to the page (#185), and the line hears it with
//! [`on_announce`](bails::ComponentExt::on_announce), counts it and has itself rendered again.
//!
//! Without JavaScript, the server writes the same products, and the dialogs are forms the browser posts; the rows'
//! actions wait for their links (#792).

use antilia_widgets::crud::{Changed, Columns, Crud, CrudState};
use antilia_widgets::table::{Column, Resizing, TableData};
use antilia_widgets::{DatePicker, Dropdown, fields};
use bails::data::InRequest;
use bails::form::{Range, ValidationError};
use bails::{
    Args, Component, ComponentExt, Container, DataPage, InState, Loaded, Markup, PageContext, RenderContext, Result,
    TextField, lens, template,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo};
use crate::product::{Category, Product, Products};

#[template("crud.html")]
struct CrudView;

/// The products of the request: those the application puts into its extensions, over the database's pool.
pub const PRODUCTS: InRequest<Products> = InRequest::new();

/// How many products a page of the table shows.
pub const PER_PAGE: u64 = 10;

/// The products a page of the grid may show, as the user chooses them.
pub const ROWS_PER_PAGE: [u64; 3] = [10, 25, 50];

/// The highest price of a toy.
pub fn toy_price_limit() -> Decimal {
    Decimal::new(20_000, 2)
}

/// What the page keeps between requests: its frame, the table's page, sort and search, the product the dialog edits, and what the
/// user changed since opening the page. Never a page of products.
#[derive(Default, Serialize, Deserialize)]
pub struct Shop {
    /// The demo's frame.
    pub frame: Frame,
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
}

/// What the page loads for each request: the page of products its table shows.
pub struct Shown {
    /// The products of the page shown.
    pub products: TableData<Product>,
}

/// What the page's tree reads: its state, with the products loaded for it.
pub type View = Loaded<Shop, Shown>;

impl Framed for View {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The page of the products, at `/crud`.
pub struct CrudPage;

impl DataPage for CrudPage {
    type Params = ();
    type State = Shop;
    type Data = Shown;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Shop> {
        Ok(Shop {
            frame: Frame::of(cx),
            ..Shop::default()
        })
    }

    async fn load(shop: &Shop, cx: &PageContext<'_>) -> Result<Shown> {
        Ok(Shown {
            products: shop.products.rows(&PRODUCTS, PER_PAGE, cx).await?,
        })
    }

    fn build(page: &View) -> Box<dyn Component<View>> {
        Box::new(CrudView {
            layout: demo(page.frame.notifications, Demo::shown_by("crud.rs")),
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
            .with_children(crud_view::Products {
                columns: Columns::new(crud_view::products::Columns {
                    name: Column::new(fields!(Product: name))
                        .sortable("name")
                        .hideable()
                        .movable(),
                    category: Column::new(fields!(Product: category))
                        .sortable("category")
                        .hideable()
                        .movable(),
                    price: Column::new(fields!(Product: price))
                        .sortable("price")
                        .hideable()
                        .movable(),
                    added: Column::new(fields!(Product: added))
                        .sortable("added")
                        .hideable()
                        .movable(),
                }),
                form: Container::new(crud_view::products::Form {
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
            .table(|table| {
                table
                    .rows_per_page(ROWS_PER_PAGE)
                    .column_chooser()
                    .movable_columns()
                    .resizable_columns(Some(Resizing::Stretch))
            })
            .json_rows(|rows| rows)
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

//! The showcase of antilia-widgets, as Advanced Widgets' demo (#449).

mod address_book;
mod autocomplete;
mod bean_grid;
mod breadcrumbs;
mod buttons;
pub mod captcha;
pub mod catalog;
mod code_editor;
mod code_samples;
mod contacts;
pub mod crud;
mod date_picker;
mod desktop;
mod double_submit;
mod downloads;
mod dropdown;
mod errors;
#[cfg(test)]
mod event_loads;
mod fields;
mod forms;
mod frame;
mod grid_options;
mod home;
mod json_grid;
mod json_list;
mod labels;
mod lazy_panel;
mod links;
mod links_window;
mod lists;
mod logged_out;
mod looks;
mod master_detail;
mod menus;
mod modal_dialog;
mod names;
mod notifications;
mod palette;
mod panels;
mod partial_updates;
pub mod pictures;
mod popovers;
pub mod product;
pub mod progress;
mod progress_bar;
mod report;
mod resizable;
mod resumable_upload;
mod rich_text_editor;
mod rich_text_files;
mod rich_text_samples;
mod rich_text_writing;
mod scrollbar;
mod shop;
mod shop_records;
mod split_panel;
pub mod store;
mod style;
mod tabs;
mod theme_editor;
mod tree;
mod tree_grid;
mod tree_of_life;
mod units;
mod upload;
mod upload_gate;
mod user_details;
mod users;
mod users_grid;
mod validation;
mod wizard;

use std::path::Path;

use antilia_widgets::rich_text::RichTextFilesExt;
use antilia_widgets::upload::UploadsExt;
use antilia_widgets::{SplitState, WidgetTextsExt, WidgetsExt};
use bails::form::FormTextsExt;
use bails::table::TableTextsExt;
use bails::{App, AppBuilder, Mode, SessionEndGuard, Texts};
use frameworks::FrameworksExt;
use serde::{Deserialize, Serialize};

use errors::ErrorsPage;
use product::Products;

pub use address_book::AddressBookPage;
pub use autocomplete::AutocompletePage;
pub use bean_grid::BeanGridPage;
pub use breadcrumbs::{BreadcrumbsPage, SitePath};
pub use buttons::ButtonsPage;
pub use code_editor::{CodeEditorPage, KeptNotes, KeptSample, KeptSamples, KeptSettings};
pub use crud::CrudPage;
pub use date_picker::DatePickerPage;
pub use desktop::{DesktopPage, Office};
pub use double_submit::{DoubleSubmitPage, Protections};
pub use downloads::DownloadsPage;
pub use dropdown::DropdownPage;
pub use fields::FieldsPage;
pub use forms::FormsPage;
pub use home::HomePage;
pub use json_grid::JsonGridPage;
pub use json_list::JsonListPage;
pub use labels::LabelsPage;
pub use lazy_panel::LazyPanelPage;
pub use links::LinksPage;
pub use links_window::LinksWindowPage;
pub use lists::ListsPage;
pub use logged_out::LoggedOutPage;
pub use looks::{LooksPage, LooksParams};
pub use master_detail::MasterDetailPage;
pub use menus::{MenusPage, Place};
pub use modal_dialog::ModalDialogPage;
pub use notifications::{NotificationsPage, NotificationsParams};
pub use palette::PalettePage;
pub use panels::PanelsPage;
pub use partial_updates::PartialUpdatesPage;
pub use popovers::PopoversPage;
pub use progress_bar::ProgressBarPage;
pub use resizable::{KeptSizes, ResizablePage};
pub use resumable_upload::ResumableUploadPage;
pub use rich_text_editor::{KeptArticle, RichTextEditorPage};
pub use scrollbar::ScrollbarPage;
pub use shop::ShopPage;
pub use split_panel::SplitPanelPage;
pub use tabs::{Chosen, TabsPage};
pub use theme_editor::ThemeEditorPage;
pub use tree::TreePage;
pub use tree_grid::TreeGridPage;
pub use upload::UploadPage;
pub use upload_gate::AskingInDevelopment;
pub use validation::ValidationPage;
pub use wizard::WizardPage;

/// The languages.
pub const LANGUAGES: [&str; 4] = ["en", "de", "es", "fr"];

/// The application in `mode`.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// The application in `mode`, keeping its resumable uploads in `folder`.
pub fn app_keeping_uploads(mode: Mode, folder: &Path) -> App {
    builder_keeping_uploads(mode, folder).build()
}

/// The application in `mode`, its CRUD demo on `products`.
pub fn app_with_products(mode: Mode, products: Products) -> App {
    builder_with_products(mode, products).build()
}

/// The texts in English, German, Spanish and French.
pub fn texts() -> Texts {
    Texts::builder()
        .form_texts(&LANGUAGES)
        .add("en", include_str!("../texts/en.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("en", include_str!("../texts/en/names.ftl"))
        .add("de", include_str!("../texts/de/names.ftl"))
        .add("es", include_str!("../texts/es/names.ftl"))
        .add("fr", include_str!("../texts/fr/names.ftl"))
        .add("en", include_str!("../texts/en/site_examples.ftl"))
        .add("de", include_str!("../texts/de/site_examples.ftl"))
        .add("es", include_str!("../texts/es/site_examples.ftl"))
        .add("fr", include_str!("../texts/fr/site_examples.ftl"))
        .add("en", include_str!("../texts/en/tree_of_life.ftl"))
        .add("de", include_str!("../texts/de/tree_of_life.ftl"))
        .add("es", include_str!("../texts/es/tree_of_life.ftl"))
        .add("fr", include_str!("../texts/fr/tree_of_life.ftl"))
        .add_template("tree", "en", include_str!("../texts/en/tree.ftl"))
        .add_template("tree", "de", include_str!("../texts/de/tree.ftl"))
        .add_template("tree", "es", include_str!("../texts/es/tree.ftl"))
        .add_template("tree", "fr", include_str!("../texts/fr/tree.ftl"))
        .add_template("tree_grid", "en", include_str!("../texts/en/tree_grid.ftl"))
        .add_template("tree_grid", "de", include_str!("../texts/de/tree_grid.ftl"))
        .add_template("tree_grid", "es", include_str!("../texts/es/tree_grid.ftl"))
        .add_template("tree_grid", "fr", include_str!("../texts/fr/tree_grid.ftl"))
        .add_template("double_submit", "en", include_str!("../texts/en/double_submit.ftl"))
        .add_template("double_submit", "de", include_str!("../texts/de/double_submit.ftl"))
        .add_template("double_submit", "es", include_str!("../texts/es/double_submit.ftl"))
        .add_template("double_submit", "fr", include_str!("../texts/fr/double_submit.ftl"))
        .add_template("modal_dialog", "en", include_str!("../texts/en/modal_dialog.ftl"))
        .add_template("modal_dialog", "de", include_str!("../texts/de/modal_dialog.ftl"))
        .add_template("modal_dialog", "es", include_str!("../texts/es/modal_dialog.ftl"))
        .add_template("modal_dialog", "fr", include_str!("../texts/fr/modal_dialog.ftl"))
        .add_template("downloads", "en", include_str!("../texts/en/downloads.ftl"))
        .add_template("downloads", "de", include_str!("../texts/de/downloads.ftl"))
        .add_template("downloads", "es", include_str!("../texts/es/downloads.ftl"))
        .add_template("downloads", "fr", include_str!("../texts/fr/downloads.ftl"))
        .add_template("theme_editor", "en", include_str!("../texts/en/theme_editor.ftl"))
        .add_template("theme_editor", "de", include_str!("../texts/de/theme_editor.ftl"))
        .add_template("theme_editor", "es", include_str!("../texts/es/theme_editor.ftl"))
        .add_template("theme_editor", "fr", include_str!("../texts/fr/theme_editor.ftl"))
        .add_template("looks", "en", include_str!("../texts/en/looks.ftl"))
        .add_template("looks", "de", include_str!("../texts/de/looks.ftl"))
        .add_template("looks", "es", include_str!("../texts/es/looks.ftl"))
        .add_template("looks", "fr", include_str!("../texts/fr/looks.ftl"))
        .add_template("upload", "en", include_str!("../texts/en/upload.ftl"))
        .add_template("upload", "de", include_str!("../texts/de/upload.ftl"))
        .add_template("upload", "es", include_str!("../texts/es/upload.ftl"))
        .add_template("upload", "fr", include_str!("../texts/fr/upload.ftl"))
        .add_template(
            "resumable_upload",
            "en",
            include_str!("../texts/en/resumable_upload.ftl"),
        )
        .add_template(
            "resumable_upload",
            "de",
            include_str!("../texts/de/resumable_upload.ftl"),
        )
        .add_template(
            "resumable_upload",
            "es",
            include_str!("../texts/es/resumable_upload.ftl"),
        )
        .add_template(
            "resumable_upload",
            "fr",
            include_str!("../texts/fr/resumable_upload.ftl"),
        )
        .add_template("menus", "en", include_str!("../texts/en/menus.ftl"))
        .add_template("menus", "de", include_str!("../texts/de/menus.ftl"))
        .add_template("menus", "es", include_str!("../texts/es/menus.ftl"))
        .add_template("menus", "fr", include_str!("../texts/fr/menus.ftl"))
        .add_template("wizard", "en", include_str!("../texts/en/wizard.ftl"))
        .add_template("wizard", "de", include_str!("../texts/de/wizard.ftl"))
        .add_template("wizard", "es", include_str!("../texts/es/wizard.ftl"))
        .add_template("wizard", "fr", include_str!("../texts/fr/wizard.ftl"))
        .add_template("desktop", "en", include_str!("../texts/en/desktop.ftl"))
        .add_template("desktop", "de", include_str!("../texts/de/desktop.ftl"))
        .add_template("desktop", "es", include_str!("../texts/es/desktop.ftl"))
        .add_template("desktop", "fr", include_str!("../texts/fr/desktop.ftl"))
        .add_template("scrollbar", "en", include_str!("../texts/en/scrollbar.ftl"))
        .add_template("scrollbar", "de", include_str!("../texts/de/scrollbar.ftl"))
        .add_template("scrollbar", "es", include_str!("../texts/es/scrollbar.ftl"))
        .add_template("scrollbar", "fr", include_str!("../texts/fr/scrollbar.ftl"))
        .add_template("breadcrumbs", "en", include_str!("../texts/en/breadcrumbs.ftl"))
        .add_template("breadcrumbs", "de", include_str!("../texts/de/breadcrumbs.ftl"))
        .add_template("breadcrumbs", "es", include_str!("../texts/es/breadcrumbs.ftl"))
        .add_template("breadcrumbs", "fr", include_str!("../texts/fr/breadcrumbs.ftl"))
        .add_template("split_panel", "en", include_str!("../texts/en/split_panel.ftl"))
        .add_template("split_panel", "de", include_str!("../texts/de/split_panel.ftl"))
        .add_template("split_panel", "es", include_str!("../texts/es/split_panel.ftl"))
        .add_template("split_panel", "fr", include_str!("../texts/fr/split_panel.ftl"))
        .add_template("resizable", "en", include_str!("../texts/en/resizable.ftl"))
        .add_template("resizable", "de", include_str!("../texts/de/resizable.ftl"))
        .add_template("resizable", "es", include_str!("../texts/es/resizable.ftl"))
        .add_template("resizable", "fr", include_str!("../texts/fr/resizable.ftl"))
        .add_template("code_editor", "en", include_str!("../texts/en/code_editor.ftl"))
        .add_template("code_editor", "de", include_str!("../texts/de/code_editor.ftl"))
        .add_template("code_editor", "es", include_str!("../texts/es/code_editor.ftl"))
        .add_template("code_editor", "fr", include_str!("../texts/fr/code_editor.ftl"))
        .add_template(
            "rich_text_editor",
            "en",
            include_str!("../texts/en/rich_text_editor.ftl"),
        )
        .add_template(
            "rich_text_editor",
            "de",
            include_str!("../texts/de/rich_text_editor.ftl"),
        )
        .add_template(
            "rich_text_editor",
            "es",
            include_str!("../texts/es/rich_text_editor.ftl"),
        )
        .add_template(
            "rich_text_editor",
            "fr",
            include_str!("../texts/fr/rich_text_editor.ftl"),
        )
        .add_template("tabs", "en", include_str!("../texts/en/tabs.ftl"))
        .add_template("tabs", "de", include_str!("../texts/de/tabs.ftl"))
        .add_template("tabs", "es", include_str!("../texts/es/tabs.ftl"))
        .add_template("tabs", "fr", include_str!("../texts/fr/tabs.ftl"))
        .add_template("notifications", "en", include_str!("../texts/en/notifications.ftl"))
        .add_template("notifications", "de", include_str!("../texts/de/notifications.ftl"))
        .add_template("notifications", "es", include_str!("../texts/es/notifications.ftl"))
        .add_template("notifications", "fr", include_str!("../texts/fr/notifications.ftl"))
        .add_template("dropdown", "en", include_str!("../texts/en/dropdown.ftl"))
        .add_template("dropdown", "de", include_str!("../texts/de/dropdown.ftl"))
        .add_template("dropdown", "es", include_str!("../texts/es/dropdown.ftl"))
        .add_template("dropdown", "fr", include_str!("../texts/fr/dropdown.ftl"))
        .add_template("autocomplete", "en", include_str!("../texts/en/autocomplete.ftl"))
        .add_template("autocomplete", "de", include_str!("../texts/de/autocomplete.ftl"))
        .add_template("autocomplete", "es", include_str!("../texts/es/autocomplete.ftl"))
        .add_template("autocomplete", "fr", include_str!("../texts/fr/autocomplete.ftl"))
        .add_template("palette", "en", include_str!("../texts/en/palette.ftl"))
        .add_template("palette", "de", include_str!("../texts/de/palette.ftl"))
        .add_template("palette", "es", include_str!("../texts/es/palette.ftl"))
        .add_template("palette", "fr", include_str!("../texts/fr/palette.ftl"))
        .add_template("date_picker", "en", include_str!("../texts/en/date_picker.ftl"))
        .add_template("date_picker", "de", include_str!("../texts/de/date_picker.ftl"))
        .add_template("date_picker", "es", include_str!("../texts/es/date_picker.ftl"))
        .add_template("date_picker", "fr", include_str!("../texts/fr/date_picker.ftl"))
        .add_template("labels", "en", include_str!("../texts/en/labels.ftl"))
        .add_template("labels", "de", include_str!("../texts/de/labels.ftl"))
        .add_template("labels", "es", include_str!("../texts/es/labels.ftl"))
        .add_template("labels", "fr", include_str!("../texts/fr/labels.ftl"))
        .add_template("lazy_panel", "en", include_str!("../texts/en/lazy_panel.ftl"))
        .add_template("lazy_panel", "de", include_str!("../texts/de/lazy_panel.ftl"))
        .add_template("lazy_panel", "es", include_str!("../texts/es/lazy_panel.ftl"))
        .add_template("lazy_panel", "fr", include_str!("../texts/fr/lazy_panel.ftl"))
        .add_template("buttons", "en", include_str!("../texts/en/buttons.ftl"))
        .add_template("buttons", "de", include_str!("../texts/de/buttons.ftl"))
        .add_template("buttons", "es", include_str!("../texts/es/buttons.ftl"))
        .add_template("buttons", "fr", include_str!("../texts/fr/buttons.ftl"))
        .add_template("progress_bar", "en", include_str!("../texts/en/progress_bar.ftl"))
        .add_template("progress_bar", "de", include_str!("../texts/de/progress_bar.ftl"))
        .add_template("progress_bar", "es", include_str!("../texts/es/progress_bar.ftl"))
        .add_template("progress_bar", "fr", include_str!("../texts/fr/progress_bar.ftl"))
        .add_template("popovers", "en", include_str!("../texts/en/popovers.ftl"))
        .add_template("popovers", "de", include_str!("../texts/de/popovers.ftl"))
        .add_template("popovers", "es", include_str!("../texts/es/popovers.ftl"))
        .add_template("popovers", "fr", include_str!("../texts/fr/popovers.ftl"))
        .add_template("links", "en", include_str!("../texts/en/links.ftl"))
        .add_template("links", "de", include_str!("../texts/de/links.ftl"))
        .add_template("links", "es", include_str!("../texts/es/links.ftl"))
        .add_template("links", "fr", include_str!("../texts/fr/links.ftl"))
        .add_template("forms", "en", include_str!("../texts/en/forms.ftl"))
        .add_template("forms", "de", include_str!("../texts/de/forms.ftl"))
        .add_template("forms", "es", include_str!("../texts/es/forms.ftl"))
        .add_template("forms", "fr", include_str!("../texts/fr/forms.ftl"))
        .add_template("fields", "en", include_str!("../texts/en/fields.ftl"))
        .add_template("fields", "de", include_str!("../texts/de/fields.ftl"))
        .add_template("fields", "es", include_str!("../texts/es/fields.ftl"))
        .add_template("fields", "fr", include_str!("../texts/fr/fields.ftl"))
        .add_template("validation", "en", include_str!("../texts/en/validation.ftl"))
        .add_template("validation", "de", include_str!("../texts/de/validation.ftl"))
        .add_template("validation", "es", include_str!("../texts/es/validation.ftl"))
        .add_template("validation", "fr", include_str!("../texts/fr/validation.ftl"))
        .add_template("lists", "en", include_str!("../texts/en/lists.ftl"))
        .add_template("lists", "de", include_str!("../texts/de/lists.ftl"))
        .add_template("lists", "es", include_str!("../texts/es/lists.ftl"))
        .add_template("lists", "fr", include_str!("../texts/fr/lists.ftl"))
        .add_template("panels", "en", include_str!("../texts/en/panels.ftl"))
        .add_template("panels", "de", include_str!("../texts/de/panels.ftl"))
        .add_template("panels", "es", include_str!("../texts/es/panels.ftl"))
        .add_template("panels", "fr", include_str!("../texts/fr/panels.ftl"))
        .add_template("json_grid", "en", include_str!("../texts/en/json_grid.ftl"))
        .add_template("json_grid", "de", include_str!("../texts/de/json_grid.ftl"))
        .add_template("json_grid", "es", include_str!("../texts/es/json_grid.ftl"))
        .add_template("json_grid", "fr", include_str!("../texts/fr/json_grid.ftl"))
        .add_template("user_fields", "en", include_str!("../texts/en/user_fields.ftl"))
        .add_template("user_fields", "de", include_str!("../texts/de/user_fields.ftl"))
        .add_template("user_fields", "es", include_str!("../texts/es/user_fields.ftl"))
        .add_template("user_fields", "fr", include_str!("../texts/fr/user_fields.ftl"))
        .add_template("json_list", "en", include_str!("../texts/en/json_list.ftl"))
        .add_template("json_list", "de", include_str!("../texts/de/json_list.ftl"))
        .add_template("json_list", "es", include_str!("../texts/es/json_list.ftl"))
        .add_template("json_list", "fr", include_str!("../texts/fr/json_list.ftl"))
        .add_template("bean_grid", "en", include_str!("../texts/en/bean_grid.ftl"))
        .add_template("bean_grid", "de", include_str!("../texts/de/bean_grid.ftl"))
        .add_template("bean_grid", "es", include_str!("../texts/es/bean_grid.ftl"))
        .add_template("bean_grid", "fr", include_str!("../texts/fr/bean_grid.ftl"))
        .add_template("crud", "en", include_str!("../texts/en/crud.ftl"))
        .add_template("crud", "de", include_str!("../texts/de/crud.ftl"))
        .add_template("crud", "es", include_str!("../texts/es/crud.ftl"))
        .add_template("crud", "fr", include_str!("../texts/fr/crud.ftl"))
        .add_template("master_detail", "en", include_str!("../texts/en/master_detail.ftl"))
        .add_template("master_detail", "de", include_str!("../texts/de/master_detail.ftl"))
        .add_template("master_detail", "es", include_str!("../texts/es/master_detail.ftl"))
        .add_template("master_detail", "fr", include_str!("../texts/fr/master_detail.ftl"))
        .add_template("address_book", "en", include_str!("../texts/en/address_book.ftl"))
        .add_template("address_book", "de", include_str!("../texts/de/address_book.ftl"))
        .add_template("address_book", "es", include_str!("../texts/es/address_book.ftl"))
        .add_template("address_book", "fr", include_str!("../texts/fr/address_book.ftl"))
        .add_template("shop", "en", include_str!("../texts/en/shop.ftl"))
        .add_template("shop", "de", include_str!("../texts/de/shop.ftl"))
        .add_template("shop", "es", include_str!("../texts/es/shop.ftl"))
        .add_template("shop", "fr", include_str!("../texts/fr/shop.ftl"))
        .add_template("contact_card", "en", include_str!("../texts/en/contact_card.ftl"))
        .add_template("contact_card", "de", include_str!("../texts/de/contact_card.ftl"))
        .add_template("contact_card", "es", include_str!("../texts/es/contact_card.ftl"))
        .add_template("contact_card", "fr", include_str!("../texts/fr/contact_card.ftl"))
        .add_template("partial_updates", "en", include_str!("../texts/en/partial_updates.ftl"))
        .add_template("partial_updates", "de", include_str!("../texts/de/partial_updates.ftl"))
        .add_template("partial_updates", "es", include_str!("../texts/es/partial_updates.ftl"))
        .add_template("partial_updates", "fr", include_str!("../texts/fr/partial_updates.ftl"))
        .add_template("logged_out", "en", include_str!("../texts/en/logged_out.ftl"))
        .add_template("logged_out", "de", include_str!("../texts/de/logged_out.ftl"))
        .add_template("logged_out", "es", include_str!("../texts/es/logged_out.ftl"))
        .add_template("logged_out", "fr", include_str!("../texts/fr/logged_out.ftl"))
        .widget_texts(&LANGUAGES)
        .table_texts(&LANGUAGES)
        .default_language("en")
        .build()
        .expect("the showcase's texts read")
}

/// What the showcase keeps in each user's session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Kept {
    /// The sizes of the resizable page's note and side panel.
    pub sizes: KeptSizes,
    /// Where the divider of the split panel page's files is, and which pane is collapsed.
    #[serde(default)]
    pub files_split: SplitState,
    /// The code editor page's samples, as the user left them.
    pub samples: KeptSamples,
    /// The rich text editor page's article, as the user left it.
    pub article: Option<KeptArticle>,
    /// The rich text editor page's notes in Markdown, as the user left them.
    pub markdown_notes: Option<KeptArticle>,
    /// The rich text editor page's writing, as the user left it.
    pub writing: Option<KeptArticle>,
    /// The code editor page's notes in Markdown, and how they show.
    pub notes: Option<KeptNotes>,
    /// The code editor page's settings in JSON, and how they are saved.
    pub settings: Option<KeptSettings>,
    /// What the user changed of the address book's contacts.
    #[serde(default)]
    pub contacts: contacts::ContactChanges,
    /// The shop of the shop's page, once the user changed it.
    #[serde(default)]
    pub shop: Option<shop_records::ShopRecords>,
    /// The team of the modal dialog's page, once the user changed it.
    #[serde(default)]
    pub team: Option<modal_dialog::Team>,
    /// The name of the visitor, whose images and files the rich text editor page keeps apart.
    #[serde(default)]
    pub visitor: String,
    /// Whether the visitor typed the letters of an image, so that the demos take their files (#1179).
    #[serde(default)]
    pub person: bool,
}

/// The application, to be built, its CRUD demo on a database of SQLite in memory that every visitor shares.
pub fn builder(mode: Mode) -> AppBuilder {
    builder_with_products(mode, product::products(product::lazy_database()))
}

/// The application, to be built, its CRUD demo on `products`, unless a layer puts others into the request.
pub fn builder_with_products(mode: Mode, products: Products) -> AppBuilder {
    builder_of(mode, &std::env::temp_dir().join("bails-showcase-uploads"), products)
}

fn builder_keeping_uploads(mode: Mode, folder: &Path) -> AppBuilder {
    builder_of(mode, folder, product::products(product::lazy_database()))
}

fn builder_of(mode: Mode, folder: &Path, products: Products) -> AppBuilder {
    popovers::started();
    let builder = App::builder()
        .mount::<HomePage>("/")
        .mount::<AddressBookPage>("/address-book")
        .mount::<ShopPage>("/shop")
        .mount::<JsonGridPage>("/dynamic-data-table")
        .mount_resource::<antilia_widgets::table::JsonRowsResource<json_grid::UsersRows>>("/api/users")
        .mount::<BeanGridPage>("/bean-dynamic-data-table")
        .mount::<CrudPage>("/crud")
        .extension(products)
        .mount::<JsonListPage>("/json-infinite-list")
        .mount::<TreePage>("/tree")
        .mount::<TreeGridPage>("/tree-grid")
        .mount::<MasterDetailPage>("/master-detail")
        .mount::<WizardPage>("/wizard")
        .mount::<DoubleSubmitPage>("/double-submit")
        .mount::<ModalDialogPage>("/modal-dialog")
        .mount::<NotificationsPage>("/notifications")
        .mount::<ScrollbarPage>("/scrollbar")
        .mount::<BreadcrumbsPage>("/breadcrumbs")
        .mount::<SplitPanelPage>("/split-panel")
        .mount::<ResizablePage>("/resizable")
        .mount::<DesktopPage>("/desktop")
        .mount::<TabsPage>("/tabs")
        .mount::<LazyPanelPage>("/lazy-panel")
        .mount::<MenusPage>("/menus")
        .mount::<DownloadsPage>("/downloads")
        .mount_resource::<downloads::CountriesFile>("/files/{file}")
        .mount::<UploadPage>("/upload")
        .mount::<ResumableUploadPage>("/resumable-upload")
        .uploads(
            upload_gate::RESUMABLE_UPLOADS,
            resumable_upload::uploads(folder).expect("the folder of the showcase's uploads"),
        )
        .body_limit(usize::try_from(resumable_upload::CHUNK_SIZE).unwrap_or(usize::MAX) + 64 * 1024)
        .mount::<ThemeEditorPage>("/theme-editor")
        .mount::<LooksPage>("/looks")
        .mount::<DropdownPage>("/dropdown")
        .mount::<AutocompletePage>("/autocomplete")
        .mount::<PalettePage>("/palette")
        .mount::<CodeEditorPage>("/code-editor")
        .mount::<RichTextEditorPage>("/rich-text-editor")
        .rich_text_files(rich_text_files::files_of())
        .mount::<DatePickerPage>("/date-picker")
        .mount::<LabelsPage>("/labels")
        .mount::<ButtonsPage>("/buttons")
        .mount::<ProgressBarPage>("/progress-bar")
        .mount::<PopoversPage>("/popovers")
        .mount::<LinksPage>("/links")
        .mount::<LinksWindowPage>("/links/window")
        .mount::<FormsPage>("/forms")
        .mount::<FieldsPage>("/fields")
        .mount::<ValidationPage>("/validation")
        .mount::<ListsPage>("/lists")
        .mount::<PanelsPage>("/panels")
        .mount::<PartialUpdatesPage>("/partial-updates")
        .mount_resource::<captcha::CaptchaImage>("/captcha")
        .extension(upload_gate::Attempts::default())
        .request_listener(upload_gate::UploadGate)
        .redirect_origins([links::GITHUB])
        .home::<HomePage>()
        .websockets()
        .texts(texts())
        .session::<Kept>()
        .mount::<LoggedOutPage>("/logged-out")
        .session_guard(SessionEndGuard::new("/logged-out"))
        .widgets()
        .default_look(|page| frame::Chosen::of(page).look)
        .frameworks()
        .head_decorator(frame::sheets_in_order)
        .assets(style::ALL)
        .assets([&style::DOWNLOADS_PNG])
        .assets(pictures::ALL.iter().map(|(_, picture)| picture))
        .mount::<ErrorsPage>("/error")
        .mode(mode);
    errors::KINDS
        .into_iter()
        .fold(builder, |builder, kind| builder.error_page::<ErrorsPage>(kind, ()))
}

//! The showcase of antilia-widgets, as Advanced Widgets' demo (#449).

pub mod catalog;
mod date_picker;
mod double_submit;
mod dropdown;
mod errors;
mod frame;
mod home;
mod modal_dialog;
mod names;
mod notifications;
mod style;
mod units;

use antilia_widgets::{WidgetTextsExt, WidgetsExt};
use bails::{App, AppBuilder, Mode, Texts};
use frameworks::FrameworksExt;

pub use date_picker::DatePickerPage;
pub use double_submit::DoubleSubmitPage;
pub use dropdown::DropdownPage;
pub use home::HomePage;
pub use modal_dialog::ModalDialogPage;
pub use notifications::NotificationsPage;

/// The languages.
pub const LANGUAGES: [&str; 4] = ["en", "de", "es", "fr"];

/// The application in `mode`.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// The texts in English, German, Spanish and French.
pub fn texts() -> Texts {
    Texts::builder()
        .add("en", include_str!("../texts/en.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("en", include_str!("../texts/en/names.ftl"))
        .add("de", include_str!("../texts/de/names.ftl"))
        .add("es", include_str!("../texts/es/names.ftl"))
        .add("fr", include_str!("../texts/fr/names.ftl"))
        .add_template("double_submit", "en", include_str!("../texts/en/double_submit.ftl"))
        .add_template("double_submit", "de", include_str!("../texts/de/double_submit.ftl"))
        .add_template("double_submit", "es", include_str!("../texts/es/double_submit.ftl"))
        .add_template("double_submit", "fr", include_str!("../texts/fr/double_submit.ftl"))
        .add_template("modal_dialog", "en", include_str!("../texts/en/modal_dialog.ftl"))
        .add_template("modal_dialog", "de", include_str!("../texts/de/modal_dialog.ftl"))
        .add_template("modal_dialog", "es", include_str!("../texts/es/modal_dialog.ftl"))
        .add_template("modal_dialog", "fr", include_str!("../texts/fr/modal_dialog.ftl"))
        .add_template("notifications", "en", include_str!("../texts/en/notifications.ftl"))
        .add_template("notifications", "de", include_str!("../texts/de/notifications.ftl"))
        .add_template("notifications", "es", include_str!("../texts/es/notifications.ftl"))
        .add_template("notifications", "fr", include_str!("../texts/fr/notifications.ftl"))
        .add_template("dropdown", "en", include_str!("../texts/en/dropdown.ftl"))
        .add_template("dropdown", "de", include_str!("../texts/de/dropdown.ftl"))
        .add_template("dropdown", "es", include_str!("../texts/es/dropdown.ftl"))
        .add_template("dropdown", "fr", include_str!("../texts/fr/dropdown.ftl"))
        .add_template("date_picker", "en", include_str!("../texts/en/date_picker.ftl"))
        .add_template("date_picker", "de", include_str!("../texts/de/date_picker.ftl"))
        .add_template("date_picker", "es", include_str!("../texts/es/date_picker.ftl"))
        .add_template("date_picker", "fr", include_str!("../texts/fr/date_picker.ftl"))
        .widget_texts(&LANGUAGES)
        .default_language("en")
        .build()
        .expect("the showcase's texts read")
}

/// The application, to be built.
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<HomePage>("/")
        .mount::<DoubleSubmitPage>("/double-submit")
        .mount::<ModalDialogPage>("/modal-dialog")
        .mount::<NotificationsPage>("/notifications")
        .mount::<DropdownPage>("/dropdown")
        .mount::<DatePickerPage>("/date-picker")
        .home::<HomePage>()
        .texts(texts())
        .widgets()
        .default_look(|page| frame::Chosen::of(page).look)
        .frameworks()
        .head_decorator(frame::frameworks_first)
        .assets(style::ALL)
        .error_pages(errors::ShowcaseErrors)
        .mode(mode)
}

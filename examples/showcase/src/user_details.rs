//! The details of the selected user, below the table of either users' grid (#605).

use antilia_widgets::table::TableState;
use bails::{Component, ComponentExt, Container, Label, template};

use crate::users::{User, UserRecords};

#[template("user_details.html")]
struct UserDetailsView;

/// The user selected in `table`, when exactly one is.
fn selected(table: &TableState<String>) -> Option<User> {
    match table.selected_keys::<u32>()[..] {
        [id] if !table.is_all_selected() => UserRecords::shared().read(id).map(|versioned| versioned.record),
        _ => None,
    }
}

/// The details of the user selected in the table `table` gives, empty unless exactly one is.
pub fn details<S: Send + Sync + 'static>(table: fn(&S) -> &TableState<String>) -> impl Component<S> {
    let field = move |value: fn(User) -> String| {
        Label::new(move |page: &S| selected(table(page)).map(value).unwrap_or_default())
    };
    // Hidden inside, so that the panel itself still hears what is announced.
    UserDetailsView {
        user: Container::new(user_details_view::User {
            id: field(|user| user.id.to_string()),
            first_name: field(|user| user.first_name),
            last_name: field(|user| user.last_name),
            home_phone: field(|user| user.home_phone),
            cell_phone: field(|user| user.cell_phone),
            born: field(|user| user.born.map(|born| born.to_string()).unwrap_or_default()),
        })
        .visible_when(move |page: &S| selected(table(page)).is_some()),
    }
    .with_markup_id()
}

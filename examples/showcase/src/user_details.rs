//! The details below the table of either users' grid of the user last edited or saved (#605, #633).

use antilia_widgets::crud::Changed;
use bails::{Args, Component, ComponentExt, Container, Label, template};

use crate::frame::text_with;
use crate::users::{User, UserRecords};

#[template("user_details.html")]
struct UserDetailsView;

fn read(id: Option<u32>) -> Option<User> {
    UserRecords::shared().read(id?).map(|versioned| versioned.record)
}

/// The details of the user whose id `shown` gives, empty when it gives none.
pub fn details<S: Send + Sync + 'static>(shown: fn(&S) -> Option<u32>) -> impl Component<S> {
    let field =
        move |value: fn(User) -> String| Label::new(move |page: &S| read(shown(page)).map(value).unwrap_or_default());
    let born = Label::new(move |page: &S| match read(shown(page)).and_then(|user| user.born) {
        Some(born) => text_with("grid-born-shown", &Args::new().with("born", born)),
        None => String::new(),
    });
    // Hidden inside, so that the panel itself still hears what is announced.
    UserDetailsView {
        user: Container::new(user_details_view::User {
            id: field(|user| user.id.to_string()),
            first_name: field(|user| user.first_name),
            last_name: field(|user| user.last_name),
            home_phone: field(|user| user.home_phone),
            cell_phone: field(|user| user.cell_phone),
            born,
        })
        .visible_when(move |page: &S| read(shown(page)).is_some()),
    }
    .with_markup_id()
}

/// Follows what a CRUD panel wrote: a user added or saved shows, a user deleted does no more.
pub fn follow(shown: &mut Option<u32>, changed: &Changed<User>) {
    match changed {
        Changed::Added { key, .. } | Changed::Saved { key, .. } => *shown = Some(*key),
        Changed::Deleted { key } if *shown == Some(*key) => *shown = None,
        _ => {}
    }
}

//! Who signed in, and what they may see: `LibrarySession` in Wicket.

use bails::access::{Access, AccessContext, AccessRule, Shown};
use serde::{Deserialize, Serialize};

/// What the session keeps of a visitor.
#[derive(Default, Serialize, Deserialize)]
pub struct Visit {
    /// Who signed in, if anybody did.
    pub user: Option<String>,
    pub librarian: bool,
}

/// Whether the password is the user's. A real library would ask its database; this one has one user, whose password the
/// README tells.
pub fn authenticate(username: &str, password: &str) -> bool {
    username == "librarian" && password == "quiet please"
}

/// The answer for a page of the librarian's.
pub fn librarian(cx: &AccessContext<'_>) -> Access {
    match cx.session::<Visit>() {
        Ok(visit) => Access::for_user(visit.user.is_some(), || visit.librarian),
        Err(_) => Access::Deny,
    }
}

/// What a component of the menu needs to show.
#[derive(Clone, Copy, PartialEq)]
pub enum Need {
    Librarian,
    SignedIn,
    SignedOut,
}

/// Answers for the components. The pages answer for themselves, as the annotations did.
pub struct Rights;

impl AccessRule for Rights {
    type Need = Need;

    fn page(&self, _cx: &AccessContext<'_>) -> Access {
        Access::Allow
    }

    fn component(&self, need: &Need, cx: &AccessContext<'_>) -> Shown {
        let shown = cx.session::<Visit>().is_ok_and(|visit| match need {
            Need::Librarian => visit.librarian,
            Need::SignedIn => visit.user.is_some(),
            Need::SignedOut => visit.user.is_none(),
        });
        if shown { Shown::Visible } else { Shown::Hidden }
    }
}

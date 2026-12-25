//! `BasePage`, from the skeleton of `library/BasePage.java`.

use bails::{Component, ComponentExt, EventContext, FeedbackPanel, Handle, Language, Link, PageLink, template};

use crate::home::HomePage;
use crate::session::Need;

#[template("base.html")]
pub struct BaseView;

/// The messages, which the handlers of any page render again.
pub const FEEDBACK: Handle = Handle::new();

/// The components of the layout `BasePage`.
pub fn base_page<S: Send + Sync + 'static>() -> BaseView<
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
    impl Component<S>,
> {
    BaseView {
        home: PageLink::to::<HomePage>(|_: &S| ()),
        books: PageLink::to::<super::books::books_page::BooksPage>(|_: &S| ()),
        guestbook: PageLink::to::<super::guests::guestbook::GuestbookPage>(|_: &S| ()),
        join: PageLink::to::<super::members::join::JoinPage>(|_: &S| ()),
        members: PageLink::to::<super::members::members_page::MembersPage>(|_: &S| ()).needs(Need::Librarian),
        sign_in: PageLink::to::<super::sign_in::SignInPage>(|_: &S| ()).needs(Need::SignedOut),
        sign_out: Link::new(|_: &mut S, cx: &mut EventContext<'_>| {
            cx.end_session();
            if let Err(error) = cx.redirect::<HomePage>(()) {
                cx.fail(error);
            }
        })
        .needs(Need::SignedIn),
        english: Link::new(|_: &mut S, cx: &mut EventContext<'_>| cx.set_language(Language::parse("en"))),
        spanish: Link::new(|_: &mut S, cx: &mut EventContext<'_>| cx.set_language(Language::parse("es"))),
        feedback: FeedbackPanel::new().handle(FEEDBACK),
    }
}

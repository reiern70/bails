//! `BasePage`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/BasePage.java`: each `todo!()` names the Java it stands for.

use bails::{
    Component, ComponentExt, EventContext, FeedbackPanel, Handle, Link, PageLink, template,
};

#[template("base.html")]
pub struct BaseView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const FEEDBACK: Handle = Handle::new();

/// The components of the layout `BasePage`.
pub fn base_page<S: Send + Sync + 'static>() -> BaseView<impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>, impl Component<S>> {
    // TODO BasePage.java:78: renderHead of `BasePage`
    BaseView {
        home: PageLink::to::<super::home::HomePage>(|_: &S| ()),
        books: PageLink::to::<super::books::books_page::BooksPage>(|_: &S| ()),
        guestbook: PageLink::to::<super::guests::guestbook::GuestbookPage>(|_: &S| ()),
        join: PageLink::to::<super::members::join::JoinPage>(|_: &S| ()),
        members: PageLink::to::<super::members::members_page::MembersPage>(|_: &S| ())
            .visible_when(|_: &S| -> bool {
                todo!("BasePage.java:35: onConfigure of the BookmarkablePageLink `members`; it asks who the user is, which no state knows: write `.needs(…)` in the place of `visible_when`")
            }),
        sign_in: PageLink::to::<super::sign_in::SignInPage>(|_: &S| ())
            .visible_when(|_: &S| -> bool {
                todo!("BasePage.java:42: isVisible of the BookmarkablePageLink `signIn`; it asks who the user is, which no state knows: write `.needs(…)` in the place of `visible_when`")
            }),
        sign_out: Link::new(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("BasePage.java:48: onClick of the Link `signOut`")
        })
        .visible_when(|_: &S| -> bool {
            todo!("BasePage.java:54: isVisible of the Link `signOut`; it asks who the user is, which no state knows: write `.needs(…)` in the place of `visible_when`")
        }),
        english: Link::new(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("BasePage.java:60: onClick of the Link `english`")
        }),
        spanish: Link::new(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("BasePage.java:66: onClick of the Link `spanish`")
        }),
        feedback: FeedbackPanel::new().handle(FEEDBACK),
    }
}

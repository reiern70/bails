//! `RecommendPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `library/books/RecommendPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, ComponentExt, EventContext, Handle, Label, Link, template};

#[template("recommend_panel.html")]
pub struct RecommendPanelView;

// The components that a handler may render again, with `cx.add(&…)`.
pub const COUNT: Handle = Handle::new();

/// The components of the panel `RecommendPanel`.
pub fn recommend_panel<S: Send + Sync + 'static>() -> impl Component<S> {
    // TODO RecommendPanel.java:12: the constructor of `RecommendPanel` takes `long book`: what of it does the function take?
    // TODO RecommendPanel.java:14: what the constructor of `RecommendPanel` does besides adding its components
    RecommendPanelView {
        title: Label::new(|_: &S| -> String {
            todo!("RecommendPanel.java:15: the text of the Label `title`, made in RecommendPanel")
        }),
        author: Label::new(|_: &S| -> String {
            todo!("RecommendPanel.java:16: the text of the Label `author`, made in RecommendPanel")
        }),
        year: Label::new(|_: &S| -> String {
            todo!("RecommendPanel.java:17: the text of the Label `year`, made in RecommendPanel")
        }),
        count: Label::new(|_: &S| -> String {
            todo!("RecommendPanel.java:18: the text of the Label `count`, made in RecommendPanel")
        })
        .handle(COUNT),
        recommend: Link::new(|_: &mut S, _: &mut EventContext<'_>| {
            todo!("RecommendPanel.java:22: onClick of the AjaxLink `recommend`")
        }),
    }
}

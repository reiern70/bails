//! `StaffPanel`, a skeleton that `cargo bails-convert pages` wrote from
//! `com/clinic/StaffPanel.java`: each `todo!()` names the Java it stands for.

use bails::{Component, Label, template};

#[template("staff_panel.html")]
pub struct StaffPanelView;

/// The components of the panel `StaffPanel`.
pub fn staff_panel<S: Send + Sync + 'static>() -> impl Component<S> {
    // TODO StaffPanel.java:5: the constructor of `StaffPanel` takes `int most`: what of it does the function take?
    StaffPanelView {
        count: Label::new(|_: &S| -> String {
            todo!("StaffPanel.java:7: the text of the Label `count`, made in StaffPanel")
        }),
    }
}

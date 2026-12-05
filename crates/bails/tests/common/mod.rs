//! What the tests of templates and components share.

use bails::{Component, ComponentPath, EventUrls, Markup, Mode, RenderContext};

/// Event URLs that show the path and the event.
pub struct Urls;

impl EventUrls for Urls {
    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        format!("/e/{path}/{event}")
    }
}

/// Renders a page's root component.
#[allow(dead_code)]
pub fn render<S>(root: &dyn Component<S>, state: &S, mode: Mode) -> String {
    let mut cx = RenderContext::new(ComponentPath::root(), mode, &Urls);
    root.render(Markup::empty(), state, &mut cx).expect("the page renders");
    cx.finish()
}

/// Finds the component at `path` from the root, the way an event or an Ajax update does, and renders it alone;
/// `None` when there is no visible component there.
#[allow(dead_code)]
pub fn render_at<S>(root: &dyn Component<S>, path: &str, state: &S) -> Option<String> {
    let path = ComponentPath::parse(path).expect("a valid path");
    let segments: Vec<&str> = path.segments().collect();
    walk(root, Markup::empty(), &segments, &path, state)
}

fn walk<S>(
    component: &dyn Component<S>,
    markup: &Markup,
    segments: &[&str],
    path: &ComponentPath,
    state: &S,
) -> Option<String> {
    if !component.is_visible(state) {
        return None;
    }
    match segments.split_first() {
        None => {
            let mut cx = RenderContext::new(path.clone(), Mode::Production, &Urls);
            component.render(markup, state, &mut cx).ok()?;
            Some(cx.finish())
        }
        Some((id, rest)) => {
            let child = component.child(markup, state, id)?;
            walk(child.component(), child.markup(), rest, path, state)
        }
    }
}

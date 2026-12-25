//! What the debug bar's panel shows of a render (#1394): each component's path, type, place in its template and how
//! long it took. Only an application in development that asks for the bar makes a [`Recording`].

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::ajax::{DebugComponent, DebugRender};
use crate::clock::Instant;

/// The most components an answer tells: the ones that took longest, with those around them.
pub(crate) const MAX_COMPONENTS: usize = 1000;

/// The most characters of a type's name.
const MAX_TEXT: usize = 300;

/// The ids a component's children can have; `None` when it does not know.
pub(crate) type ChildIds = Option<Vec<&'static str>>;

/// The components rendered so far for one answer.
#[derive(Default)]
pub(crate) struct Recording(Mutex<Recorded>);

#[derive(Default)]
struct Recorded {
    components: Vec<DebugComponent>,
    /// The ids the children of each can have, by its path, as [`Component::child_ids`](crate::Component::child_ids)
    /// gives them (#1737).
    child_ids: Vec<(String, ChildIds)>,
    /// Those being rendered, the outermost first.
    open: Vec<Open>,
}

struct Open {
    at: usize,
    start: Instant,
    /// The time the components inside it took.
    inside: Duration,
}

impl Recording {
    fn lock(&self) -> MutexGuard<'_, Recorded> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The component at `path` starts, before its rules are asked.
    pub(crate) fn start(&self, path: &str, type_name: &str, location: &str, child_ids: ChildIds) {
        let mut recorded = self.lock();
        recorded.child_ids.push((path.to_owned(), child_ids));
        let at = recorded.components.len();
        recorded.components.push(component(path, type_name, location));
        recorded.open.push(Open {
            at,
            start: Instant::now(),
            inside: Duration::ZERO,
        });
    }

    /// What the rules of the component that started last say.
    pub(crate) fn configured(&self, visible: bool, enabled: bool) {
        let mut recorded = self.lock();
        if let Some(at) = recorded.open.last().map(|open| open.at) {
            let component = &mut recorded.components[at];
            (component.visible, component.enabled) = (visible, enabled);
        }
    }

    /// The component that started last renders the template at `location`, its place when no element is.
    pub(crate) fn template(&self, location: &str) {
        let mut recorded = self.lock();
        if let Some(at) = recorded.open.last().map(|open| open.at)
            && recorded.components[at].location.is_empty()
        {
            location.clone_into(&mut recorded.components[at].location);
        }
    }

    /// The component that started last has rendered, or is hidden.
    pub(crate) fn finish(&self) {
        let mut recorded = self.lock();
        let Some(open) = recorded.open.pop() else {
            return;
        };
        let time = open.start.elapsed();
        if let Some(around) = recorded.open.last_mut() {
            around.inside += time;
        }
        let component = &mut recorded.components[open.at];
        component.time = micros(time);
        component.own = micros(time.saturating_sub(open.inside));
    }

    /// The component at `path` is not rendered, as the enclosure around it is hidden.
    pub(crate) fn hidden(&self, path: &str, type_name: &str, location: &str, enabled: bool, child_ids: ChildIds) {
        let mut component = component(path, type_name, location);
        component.enabled = enabled;
        let mut recorded = self.lock();
        recorded.child_ids.push((path.to_owned(), child_ids));
        recorded.components.push(component);
    }

    /// Everything rendered so far, in order, with the types' whole names (#1599).
    pub(crate) fn components(&self) -> Vec<DebugComponent> {
        self.lock().components.clone()
    }

    /// The ids the children of each component rendered so far can have, by its path (#1737).
    pub(crate) fn child_ids(&self) -> Vec<(String, ChildIds)> {
        self.lock().child_ids.clone()
    }

    /// What was rendered, in order, at most [`MAX_COMPONENTS`].
    pub(crate) fn into_render(self) -> DebugRender {
        let recorded = self.0.into_inner().unwrap_or_else(PoisonError::into_inner);
        let mut render = slowest(recorded.components, MAX_COMPONENTS);
        for component in &mut render.components {
            if let Some((end, _)) = component.type_name.char_indices().nth(MAX_TEXT) {
                component.type_name.truncate(end);
            }
        }
        render
    }
}

fn component(path: &str, type_name: &str, location: &str) -> DebugComponent {
    DebugComponent {
        path: path.to_owned(),
        type_name: type_name.to_owned(),
        location: location.to_owned(),
        visible: false,
        enabled: false,
        time: 0,
        own: 0,
    }
}

/// The `most` of `components` that took longest, in the order they came. One around another took no less and came
/// first, so it stays when the other does.
fn slowest(components: Vec<DebugComponent>, most: usize) -> DebugRender {
    let left_out = components.len().saturating_sub(most);
    if left_out == 0 {
        return DebugRender { components, left_out };
    }
    let mut order: Vec<usize> = (0..components.len()).collect();
    order.sort_by_key(|&at| std::cmp::Reverse(components[at].time));
    let mut kept = vec![false; components.len()];
    for &at in &order[..most] {
        kept[at] = true;
    }
    let components = components
        .into_iter()
        .zip(kept)
        .filter_map(|(component, kept)| kept.then_some(component))
        .collect();
    DebugRender { components, left_out }
}

fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_component_s_own_time_leaves_out_those_inside_it() {
        let recording = Recording::default();
        recording.start("a", "A", "a.html:1:1", None);
        recording.configured(true, true);
        recording.start("a:b", "B", "a.html:2:1", None);
        recording.configured(true, false);
        std::thread::sleep(Duration::from_millis(5));
        recording.finish();
        recording.finish();
        recording.hidden("c", "C", "a.html:3:1", true, None);

        let render = recording.into_render();

        let [a, b, c] = &render.components[..] else {
            panic!("{render:?}");
        };
        assert!(b.time >= 5000 && b.own == b.time, "{b:?}");
        assert!(a.time >= b.time && a.own <= a.time - b.time + 1, "{a:?} {b:?}");
        assert!((a.visible, a.enabled, b.enabled) == (true, true, false));
        assert!((c.visible, c.enabled, c.time) == (false, true, 0));
        assert_eq!(render.left_out, 0);
    }

    #[test]
    fn the_slowest_are_kept_in_order_with_those_around_them() {
        let timed = |path: &str, time| DebugComponent {
            time,
            ..component(path, "T", "")
        };
        let all = vec![
            timed("a", 1),
            timed("b", 9),
            timed("b:c", 9),
            timed("b:d", 0),
            timed("e", 3),
        ];

        let render = slowest(all, 3);

        let paths: Vec<&str> = render.components.iter().map(|kept| kept.path.as_str()).collect();
        assert_eq!(paths, ["b", "b:c", "e"]);
        assert_eq!(render.left_out, 2);
    }
}

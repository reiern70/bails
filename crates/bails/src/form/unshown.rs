//! The messages an answer leaves unshown, which development warns of (#1160).

use std::sync::{Mutex, PoisonError};

use super::{Level, Message, MessageText};
use crate::{ComponentPath, Mode};

/// What a request showed of its messages, in development alone.
#[derive(Default)]
pub(crate) struct Told(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    /// The messages whose text something asked for, as what shows one does.
    shown: Vec<Message>,
    /// The key of each refused input's message, whose text is a string by then.
    keys: Vec<(ComponentPath, String)>,
}

/// Notes that the request shows `message`.
pub(crate) fn note_shown(message: &Message) {
    note(|seen| seen.shown.push(message.clone()));
}

/// Notes that the message the request adds next about the component at `path` is the text `key`.
pub(crate) fn note_key(path: &ComponentPath, key: &str) {
    note(|seen| seen.keys.push((path.clone(), key.to_owned())));
}

fn note(write: impl FnOnce(&mut Seen)) {
    if let Some(scope) = crate::current::answered().filter(|scope| scope.mode() == Mode::Development) {
        write(&mut scope.told().0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// Warns, in development, of each of `messages`, those of the event the answer shows, that nothing in the answer showed:
/// with its level, its component and its text's key, never its text, which may hold the user's input.
pub(crate) fn warn_unshown(messages: &[Message]) {
    let Some(scope) = crate::current::answered().filter(|scope| scope.mode() == Mode::Development) else {
        return;
    };
    let mut seen = scope.told().0.lock().unwrap_or_else(PoisonError::into_inner);
    for message in messages {
        let key = match message.text() {
            MessageText::Text(text) => Some(text.key().to_owned()),
            MessageText::Plain(_) => seen
                .keys
                .iter()
                .position(|(path, _)| message.level() == Level::Error && path == message.path())
                .map(|at| seen.keys.remove(at).1),
        };
        if seen.shown.contains(message) {
            continue;
        }
        tracing::warn!(
            level = ?message.level(),
            component = %message.path(),
            key = key.as_deref().unwrap_or("none, a string"),
            "no feedback panel showed this message: the page has none that takes it, or the Ajax answer does not \
             update it, with `EventContext::add`"
        );
    }
}

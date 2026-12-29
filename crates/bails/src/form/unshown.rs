//! The messages an answer leaves unshown, which development warns of (#1160).

use std::sync::{Mutex, PoisonError};

use super::{Message, MessageText, NEXT_PAGE_MESSAGES};
use crate::Mode;

/// What a request showed of its messages, in development alone.
#[derive(Default)]
pub(crate) struct Told(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    /// The messages whose text something asked for, as what shows one does.
    shown: Vec<Message>,
}

/// Notes that the request shows `message`.
pub(crate) fn note_shown(message: &Message) {
    note(|seen| seen.shown.push(message.clone()));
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
    let seen = scope.told().0.lock().unwrap_or_else(PoisonError::into_inner);
    for message in messages {
        let key = match message.text() {
            MessageText::Text(text) => Some(text.key()),
            MessageText::Plain(_) => None,
        };
        if seen.shown.contains(message) {
            continue;
        }
        tracing::warn!(
            level = ?message.level(),
            component = %message.path(),
            key = key.unwrap_or("none, a string"),
            "no feedback panel showed this message: the page has none that takes it, or the Ajax answer does not \
             update it, with `EventContext::add`"
        );
    }
}

/// Warns, in development, of the messages kept for the next page the browser shows that `page`, just rendered whole,
/// left kept (#1865): how many, never their texts.
pub(crate) fn warn_kept(page: &'static str, session: &crate::session::SessionCell) {
    if crate::current::answered().is_none_or(|scope| scope.mode() != Mode::Development) {
        return;
    }
    let kept = session.lock().unshown_next_page(NEXT_PAGE_MESSAGES);
    if kept > 0 {
        tracing::warn!(
            page,
            kept,
            "the page shows no message left by `EventContext::message_on_next_page`, which waits for a page that does: \
             it has no `FeedbackPanel` of the page's own that takes it. `Notifications` shows those of \
             `NotifyExt::notify` alone"
        );
    }
}

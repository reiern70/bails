//! When the code editor and the rich text editor send what the user did in them.

use std::time::Duration;

use serde::Serialize;

/// The longest an editor waits before it sends, an hour.
const LONGEST_WAIT: Duration = Duration::from_secs(60 * 60);

/// How long an editor waits for the user to pause before it sends what they did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditorWait {
    /// As long as the editor does by itself: 400 ms in the code editor, 500 ms in the rich text editor.
    #[default]
    Usual,
    /// This long, an hour at most.
    For(Duration),
    /// It does not send for this.
    Never,
}

impl EditorWait {
    /// The wait as the module reads it: nothing for the usual one, `null` for never, else milliseconds.
    fn sent(self) -> Option<Option<u64>> {
        match self {
            Self::Usual => None,
            Self::For(wait) => Some(Some(wait.min(LONGEST_WAIT).as_millis() as u64)),
            Self::Never => Some(None),
        }
    }
}

/// What makes an editor send its state to the server, and after how long. Whatever makes it send, it sends all of its
/// state: the text, the selection and the scroll. A save with Ctrl+S, a resize and an upload always send.
///
/// ```
/// use std::time::Duration;
/// use antilia_widgets::{CodeEditorOptions, EditorSends, EditorWait};
///
/// let patient = CodeEditorOptions {
///     sends: EditorSends {
///         text: EditorWait::For(Duration::from_secs(2)),
///         scroll: EditorWait::Never,
///         ..EditorSends::default()
///     },
///     ..CodeEditorOptions::default()
/// };
/// # let _ = patient;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorSends {
    /// Once the text changed.
    pub text: EditorWait,
    /// Once the user moved the cursor or selected text, without changing it.
    pub selection: EditorWait,
    /// Once the text scrolled.
    pub scroll: EditorWait,
    /// Whether it sends as the focus leaves it; yes by default. An editor with a handler of the blur, or a check of its
    /// text, sends then all the same.
    pub blur: bool,
    /// Whether it sends what the server has not heard as the page is left; yes by default.
    pub leave: bool,
}

impl Default for EditorSends {
    fn default() -> Self {
        Self {
            text: EditorWait::Usual,
            selection: EditorWait::Usual,
            scroll: EditorWait::Usual,
            blur: true,
            leave: true,
        }
    }
}

impl EditorSends {
    /// As the focus leaves the editor and as the page is left, not while the user works in it.
    pub fn on_blur() -> Self {
        Self {
            text: EditorWait::Never,
            selection: EditorWait::Never,
            scroll: EditorWait::Never,
            ..Self::default()
        }
    }

    /// As the module reads it, `None` for the default.
    pub(crate) fn sent(self) -> Option<SentSends> {
        (self != Self::default()).then(|| SentSends {
            text: self.text.sent(),
            selection: self.selection.sent(),
            scroll: self.scroll.sent(),
            leave: self.leave,
        })
    }
}

/// What makes an editor send, as the module reads it; it tells the blur by the event the editor's element hears.
#[derive(Serialize)]
pub(crate) struct SentSends {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<Option<u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selection: Option<Option<u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scroll: Option<Option<u64>>,
    leave: bool,
}

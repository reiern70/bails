//! What `bails-test` reads of the pages an application renders for its requests (#1599): the state, and the components
//! with their types, which the HTML does not tell. Nothing is kept for a request without an [`Inspector`] in its
//! extensions, which only the code in front of the application puts there.

use std::any::{TypeId, type_name};
use std::sync::{Arc, Mutex, PoisonError};

use crate::ajax::DebugComponent;
use crate::recording::Recording;

pub use crate::app::{ProvidedUrl, SessionChange};
pub use crate::visit::{same_type, without_parameters};

/// Takes what the application renders for the requests whose extensions hold it.
#[derive(Clone, Debug, Default)]
pub struct Inspector(Arc<Mutex<Option<Inspected>>>);

impl Inspector {
    /// What was rendered last, a page or the updates of an Ajax answer, since this was last asked.
    pub fn take(&self) -> Option<Inspected> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub(crate) fn put<P: crate::DataPage>(&self, state: &P::State, recording: &Recording) {
        let inspected = Inspected {
            page: TypeId::of::<P>(),
            page_name: type_name::<P>(),
            state: postcard::to_allocvec(state).map_err(|error| error.to_string()),
            components: recording.components(),
            child_ids: recording.child_ids(),
        };
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(inspected);
    }
}

/// A page as the application rendered it, whole or in part.
#[derive(Clone, Debug)]
pub struct Inspected {
    /// The page's type.
    pub page: TypeId,
    /// The name of the page's type.
    pub page_name: &'static str,
    /// The page's state as `postcard` encodes it, or why it does not.
    pub state: Result<Vec<u8>, String>,
    /// The components rendered, each after the one it is in.
    pub components: Vec<DebugComponent>,
    /// The ids the children of each of them can have, by its path, as
    /// [`Component::child_ids`](crate::Component::child_ids) gives them (#1737).
    pub child_ids: Vec<(String, Option<Vec<&'static str>>)>,
}

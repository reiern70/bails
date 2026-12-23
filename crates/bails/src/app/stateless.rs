//! The URLs of a page that takes no events (#1381).

use super::document::NoEvents;
use crate::component::EventUrls;
use crate::push::Topic;
use crate::{ComponentPath, Error, ErrorKind};

/// Has the page's URL alone, and keeps what was first asked besides it, which only a stored page answers.
pub(super) struct StatelessUrls<'a> {
    base: &'a str,
    asked: NoEvents,
}

impl<'a> StatelessUrls<'a> {
    pub(super) fn new(base: &'a str) -> Self {
        Self {
            base,
            asked: NoEvents::default(),
        }
    }

    /// The error of a component of the page `name` that asked for what only a stored page answers, if one did.
    pub(super) fn broken(&self, name: &str) -> Option<Error> {
        let asked = self.asked.0.get()?;
        Some(Error::new(
            ErrorKind::Internal,
            format!("{asked}, but the page `{name}` says it is stateless"),
        ))
    }
}

impl EventUrls for StatelessUrls<'_> {
    fn event_url(&self, path: &ComponentPath, event: &str) -> String {
        self.asked.event_url(path, event)
    }

    fn resource_url(&self, path: &ComponentPath, name: &str) -> String {
        self.asked.resource_url(path, name)
    }

    fn takes_events(&self) -> bool {
        false
    }

    fn page_url(&self) -> &str {
        self.base
    }

    fn file_grant(&self, control: &str, _limits: &str) -> Option<String> {
        self.asked
            .0
            .get_or_init(|| format!("the file field `{control}` takes files"));
        None
    }

    fn push_token(&self, topic: &Topic) -> Option<String> {
        self.asked
            .0
            .get_or_init(|| format!("a component subscribes to the topic {topic:?}"));
        None
    }
}

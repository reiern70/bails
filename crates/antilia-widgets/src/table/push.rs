//! The rows of a table updated by a push (#413).

use std::borrow::Cow;
use std::fmt::Display;

use bails::push::{DATA_FIELD, Fire, Push, TOPIC_FIELD, Topic, TopicOf};
use bails::{Error, ErrorKind, Event, Result};
use serde::{Deserialize, Serialize};

/// The most keys a push to a table names.
pub const MOST_PUSHED_KEYS: usize = 1000;

/// The longest key a push to a table names, in bytes.
const LONGEST_KEY: usize = 200;

/// What a push to the topic of an [`AntiliaTable`](super::AntiliaTable) asks of it (#413), as the data that
/// [`fire_of`](Self::fire_of) gives the topic: the table renders again, in the page's own request, from its state and the rows
/// the page loads, and the browser repaints in place the rows that changed, keeping the others, the focus and the
/// scroll. Whoever pushes names rows by their keys, never their content, which each page reads for itself.
///
/// ```
/// use antilia_widgets::table::RowsPush;
/// use bails::push::TopicOf;
///
/// const USERS: TopicOf<RowsPush> = TopicOf::new("users");
///
/// // The rows of the users 3 and 7 changed: the tables of the topic `users` that show one of them render again.
/// let push = RowsPush::changed([3, 7]).fire_of(USERS); // `pusher.send(USERS, push)`
/// # let _ = push;
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowsPush {
    /// The rows of these keys changed: a table that shows one of them renders again, and one that shows none of them
    /// does nothing.
    Changed(Vec<String>),
    /// A table that shows the rows of these keys, and no others, shows them in this order, until its own actions, a
    /// page turned, a sort or a selection, show them in theirs again; [`TableState::order`](super::TableState::order).
    Order(Vec<String>),
    /// The table renders again.
    Refresh,
}

impl RowsPush {
    /// The rows of `keys` changed.
    pub fn changed<K: Display>(keys: impl IntoIterator<Item = K>) -> Self {
        Self::Changed(keys.into_iter().map(|key| key.to_string()).collect())
    }

    /// The rows of `keys` are shown in their order.
    pub fn order<K: Display>(keys: impl IntoIterator<Item = K>) -> Self {
        Self::Order(keys.into_iter().map(|key| key.to_string()).collect())
    }

    /// The push that fires `topic` with it, to send to the pages of an [`Audience`](bails::push::Audience), such as
    /// those of the topic. The topic is a [`TopicOf`], declared once, or a [`Topic`] whose name is known only at run
    /// time.
    pub fn fire_of(&self, topic: impl Into<TopicOf<Self>>) -> Push {
        let data = serde_json::to_value(self).unwrap_or_default();
        Push {
            fire: vec![Fire {
                topic: topic.into().into(),
                data,
            }],
            ..Push::new()
        }
    }

    /// [`fire_of`](Self::fire_of) for a topic given as text.
    ///
    /// # Panics
    ///
    /// As [`Topic::new`], when `topic` is no topic's name: a mistake of the code.
    #[deprecated(
        since = "0.2.0",
        note = "declare the topic, `const ORDERS: TopicOf<RowsPush> = TopicOf::new(\"orders\")`, and write `.fire_of(ORDERS)`; \
                for a name known only at run time, `.fire_of(Topic::parse(name)?)`"
    )]
    pub fn fire(&self, topic: impl Into<Cow<'static, str>>) -> Push {
        self.fire_of(Topic::new(topic))
    }

    /// What the push event `event` asks, which the browser sent for a push that fired `topic`; `None` for another
    /// topic. The data comes from the browser, which could change it, so it is checked as a user's input: a bad
    /// request when it is no such push, or names more than [`MOST_PUSHED_KEYS`] keys, or a key longer than 200 bytes.
    pub(crate) fn of(event: &Event, topic: &Topic) -> Result<Option<Self>> {
        let params = event.params();
        let fired = Topic::parse(params.get(TOPIC_FIELD).unwrap_or_default())?;
        if fired != *topic {
            return Ok(None);
        }
        let push = match params.get(DATA_FIELD) {
            None | Some("null") => Self::Refresh,
            Some(data) => serde_json::from_str(data).map_err(|error| {
                Error::new(ErrorKind::BadRequest, "the push to the table is none").with_source(error)
            })?,
        };
        let keys = match &push {
            Self::Changed(keys) | Self::Order(keys) => keys.as_slice(),
            Self::Refresh => &[],
        };
        if keys.len() > MOST_PUSHED_KEYS || keys.iter().any(|key| key.len() > LONGEST_KEY) {
            return Err(Error::new(
                ErrorKind::BadRequest,
                "the push to the table names too many keys, or too long",
            ));
        }
        Ok(Some(push))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEOPLE: TopicOf<RowsPush> = TopicOf::new("people");

    #[test]
    #[allow(deprecated)]
    fn a_topic_given_as_text_is_fired_as_the_typed_one() {
        let push = RowsPush::changed([3, 7]);
        let typed = push.fire_of(PEOPLE);
        assert_eq!(push.fire("people"), typed);
        assert_eq!(push.fire_of(Topic::parse("people").unwrap()), typed);
        assert_eq!(
            serde_json::to_value(typed).unwrap(),
            serde_json::json!({ "v": 1, "fire": [{ "topic": "people", "data": { "changed": ["3", "7"] } }] })
        );
        assert_eq!(Push::new().fire_of(PEOPLE, &push).unwrap(), push.fire_of(PEOPLE));
    }

    #[test]
    fn the_data_names_the_keys_as_text() {
        assert_eq!(
            serde_json::to_value(RowsPush::changed([3, 7])).unwrap(),
            serde_json::json!({ "changed": ["3", "7"] })
        );
        assert_eq!(
            serde_json::to_value(RowsPush::order(["b", "a"])).unwrap(),
            serde_json::json!({ "order": ["b", "a"] })
        );
        assert_eq!(
            serde_json::to_value(RowsPush::Refresh).unwrap(),
            serde_json::json!("refresh")
        );
    }
}

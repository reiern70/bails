//! Who joined the library: `Members`, `Member`, `Branch` and `Card` in Wicket.

use std::sync::{Arc, Mutex};

use bails::choice_texts;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Where a member fetches the books.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Branch {
    /// In the middle of the town.
    Centre,
    /// By the sea.
    Harbour,
    /// Beside the trains.
    Station,
}

/// How many books a member takes home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Card {
    /// Three.
    #[default]
    Small,
    /// Ten.
    Large,
}

choice_texts! {
    /// The texts `Branch-CENTRE`…, whose keys the converter made of Java's.
    pub static BRANCHES: "Branch" = Branch { Centre => "CENTRE", Harbour => "HARBOUR", Station => "STATION" };
    /// The texts `Card-SMALL` and `Card-LARGE`.
    pub static CARDS: "Card" = Card { Small => "SMALL", Large => "LARGE" };
}

/// Who joins the library, as the form edits them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Member {
    /// Their name.
    pub name: String,
    /// Their e-mail address.
    pub email: String,
    /// Their age, `None` until they say it.
    pub age: Option<i32>,
    /// From when they are a member.
    pub start: Option<NaiveDate>,
    /// Where they fetch the books.
    pub branch: Option<Branch>,
    /// How many books they take home.
    pub card: Card,
    /// Whether they get the newsletter.
    pub newsletter: bool,
    /// What they like to read.
    pub about: String,
}

/// The members, as they joined.
#[derive(Clone, Default)]
pub struct Members(Arc<Mutex<Vec<Member>>>);

impl Members {
    /// Everyone who joined.
    pub fn all(&self) -> Vec<Member> {
        self.0.lock().unwrap().clone()
    }

    /// Adds a member.
    pub fn add(&self, member: Member) {
        self.0.lock().unwrap().push(member);
    }
}

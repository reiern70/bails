//! The tree of life of Advanced Widgets' tree demos, from `tree_of_life.tsv`: path, scientific name, rank, from, until.

use std::collections::HashMap;
use std::sync::LazyLock;

use antilia_widgets::TreeProvider;
use bails::{Args, Result};
use serde::Serialize;

use crate::frame::{text, text_with};

#[derive(Debug)]
pub struct Taxon {
    pub id: &'static str,
    pub scientific: Option<&'static str>,
    pub rank: &'static str,
    /// Millions of years ago.
    pub from: Option<f64>,
    /// Millions of years ago; 0 for still living.
    pub to: f64,
    pub parent: Option<&'static str>,
    pub children: Vec<&'static str>,
}

impl Taxon {
    pub fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }

    pub fn is_living(&self) -> bool {
        self.to == 0.0
    }
}

/// The periods and when each began, in millions of years ago.
const PERIODS: [(&str, f64); 15] = [
    ("quaternary", 2.58),
    ("neogene", 23.03),
    ("paleogene", 66.0),
    ("cretaceous", 145.0),
    ("jurassic", 201.4),
    ("triassic", 251.9),
    ("permian", 298.9),
    ("carboniferous", 358.9),
    ("devonian", 419.2),
    ("silurian", 443.8),
    ("ordovician", 485.4),
    ("cambrian", 539.0),
    ("ediacaran", 635.0),
    ("cryogenian", 720.0),
    ("tonian", 1000.0),
];

/// Below this, in millions of years, a time is told in years.
const IN_YEARS: f64 = 0.1;

/// The way from the animals to the dinosaurs, open at first.
pub const EXPANDED: [&str; 4] = ["animals", "vertebrates", "reptiles", "dinosaurs"];

pub struct TreeOfLife {
    taxa: HashMap<&'static str, Taxon>,
    roots: Vec<&'static str>,
}

static TREE: LazyLock<TreeOfLife> = LazyLock::new(|| TreeOfLife::parse(include_str!("tree_of_life.tsv")));

impl TreeOfLife {
    pub fn get() -> &'static TreeOfLife {
        &TREE
    }

    fn parse(rows: &'static str) -> TreeOfLife {
        let mut taxa: HashMap<&'static str, Taxon> = HashMap::new();
        let mut roots = Vec::new();
        for row in rows.lines().filter(|row| !row.trim().is_empty()) {
            let parts: Vec<&str> = row.split('\t').collect();
            assert_eq!(parts.len(), 5, "a row of the tree of life has five fields: {row}");
            let path: Vec<&str> = parts[0].split('/').collect();
            let id = path[path.len() - 1];
            let parent = (path.len() > 1).then(|| path[path.len() - 2]);
            match parent {
                Some(parent) => taxa
                    .get_mut(parent)
                    .unwrap_or_else(|| panic!("the group {parent} comes before {id}"))
                    .children
                    .push(id),
                None => roots.push(id),
            }
            let time = |field: &str| {
                field
                    .parse::<f64>()
                    .unwrap_or_else(|_| panic!("a time of {id}: {field}"))
            };
            taxa.insert(
                id,
                Taxon {
                    id,
                    scientific: (parts[1] != "-").then_some(parts[1]),
                    rank: parts[2],
                    from: (parts[3] != "-").then(|| time(parts[3])),
                    to: time(parts[4]),
                    parent,
                    children: Vec::new(),
                },
            );
        }
        TreeOfLife { taxa, roots }
    }

    pub fn roots(&self) -> impl Iterator<Item = &Taxon> {
        self.roots.iter().map(|id| &self.taxa[id])
    }

    pub fn children<'t>(&'t self, taxon: &'t Taxon) -> impl Iterator<Item = &'t Taxon> {
        taxon.children.iter().map(|id| &self.taxa[id])
    }

    pub fn by_id(&self, id: &str) -> Option<&Taxon> {
        self.taxa.get(id)
    }

    pub fn parent(&self, taxon: &Taxon) -> Option<&Taxon> {
        taxon.parent.and_then(|id| self.by_id(id))
    }

    pub fn lineage<'t>(&'t self, mut taxon: &'t Taxon) -> Vec<&'t Taxon> {
        let mut lineage = vec![taxon];
        while let Some(parent) = self.parent(taxon) {
            lineage.push(parent);
            taxon = parent;
        }
        lineage.reverse();
        lineage
    }
}

pub fn name(taxon: &Taxon) -> String {
    text(&format!("taxon-{}", taxon.id))
}

/// A taxon's card and the cells of its row, in the request's language.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    pub id: &'static str,
    pub name: String,
    /// Empty for an informal group.
    pub scientific: String,
    pub rank: String,
    pub period: String,
    pub lived: String,
    pub description: String,
}

impl Card {
    pub fn of(taxon: &Taxon) -> Card {
        Card {
            id: taxon.id,
            name: name(taxon),
            scientific: taxon.scientific.unwrap_or_default().to_owned(),
            rank: text(&format!("rank-{}", taxon.rank)),
            period: period(taxon),
            lived: lived(taxon),
            description: text(&format!("taxon-{}-description", taxon.id)),
        }
    }
}

fn period_of(time: f64, start: bool) -> &'static str {
    PERIODS
        .iter()
        .find(|(_, began)| if start { time <= *began } else { time < *began })
        .map_or(PERIODS[PERIODS.len() - 1].0, |(key, _)| key)
}

fn period(taxon: &Taxon) -> String {
    let until = if taxon.is_living() {
        text("period-today")
    } else {
        text(&format!("period-{}", period_of(taxon.to, false)))
    };
    let Some(from) = taxon.from else {
        return if taxon.is_living() {
            text(&format!("period-{}", period_of(0.0, false)))
        } else {
            until
        };
    };
    let since = text(&format!("period-{}", period_of(from, true)));
    if since == until {
        since
    } else {
        format!("{since} – {until}")
    }
}

fn lived(taxon: &Taxon) -> String {
    let years = (taxon.to * 1_000_000.0).round();
    match taxon.from {
        None if taxon.is_living() => text("lived-living"),
        None => text_with("lived-until", &Args::new().with("years", years)),
        Some(from) if taxon.is_living() => text_with("lived-today", &Args::new().with("from", from)),
        Some(from) if taxon.to < IN_YEARS => {
            text_with("lived-years", &Args::new().with("from", from).with("years", years))
        }
        Some(from) => text_with("lived-range", &Args::new().with("from", from).with("to", taxon.to)),
    }
}

pub struct TreeOfLifeProvider;

impl<S> TreeProvider<S> for TreeOfLifeProvider {
    type Node = Card;

    fn roots(&self, _state: &S) -> Result<Vec<Card>> {
        Ok(TreeOfLife::get().roots().map(Card::of).collect())
    }

    fn children(&self, _state: &S, node: &Card) -> Result<Vec<Card>> {
        let tree = TreeOfLife::get();
        Ok(tree
            .by_id(node.id)
            .map(|taxon| tree.children(taxon).map(Card::of).collect())
            .unwrap_or_default())
    }

    fn has_children(&self, _state: &S, node: &Card) -> bool {
        TreeOfLife::get().by_id(node.id).is_some_and(|taxon| !taxon.is_leaf())
    }

    fn key(&self, node: &Card) -> String {
        node.id.to_owned()
    }
}

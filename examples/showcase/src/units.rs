//! The units of measure of the Dropdown demo's dialog.

use crate::frame::text;

pub const DEFAULT: &str = "kg";

/// The groups: their label key and their units.
pub const GROUPS: [(&str, &[&str]); 8] = [
    ("common", &["pc", "kg", "m", "l", "h"]),
    ("count", &["pair", "dz", "box", "pallet"]),
    ("mass", &["mg", "g", "t", "oz", "lb"]),
    ("length", &["mm", "cm", "km", "in", "ft", "yd", "mi"]),
    ("area", &["m2", "ha", "ft2", "ac"]),
    ("volume", &["ml", "cl", "m3", "gal"]),
    ("time", &["s", "min", "d", "wk", "mo"]),
    ("energy", &["Wh", "kWh", "MJ"]),
];

pub fn codes() -> Vec<String> {
    GROUPS
        .iter()
        .flat_map(|(_, units)| units.iter().map(|code| (*code).to_owned()))
        .collect()
}

pub fn is_unit(code: &str) -> bool {
    GROUPS.iter().any(|(_, units)| units.contains(&code))
}

/// Name, symbol and use.
pub fn name(code: &str) -> String {
    text(&format!("unit-{code}"))
}

pub fn group(code: &str) -> Option<String> {
    GROUPS
        .iter()
        .find(|(_, units)| units.contains(&code))
        .map(|(key, _)| text(&format!("units-group-{key}")))
}

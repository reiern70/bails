//! The style sheets of every page.

use bails::asset::Asset;

/// `BasePage.css` of Advanced Widgets' demo.
pub static BASE: Asset = bails::asset!("css/BasePage.css");

/// `DemoTheme.css` of Advanced Widgets' demo.
pub static TEAL: Asset = bails::asset!("css/DemoTheme.css");

/// Buttons from `@antilia/rendered`, until #404.
pub static BUTTONS: Asset = bails::asset!("css/button.css");

/// The showcase's own rules.
pub static SHOWCASE: Asset = bails::asset!("css/showcase.css");

/// The picture of the downloads' demo, which its static link saves.
pub static DOWNLOADS_PNG: Asset = bails::asset!("images/downloads.png");

pub static ALL: [&Asset; 4] = [&BASE, &TEAL, &BUTTONS, &SHOWCASE];

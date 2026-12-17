//! The home page, at `/`: a link to each table's page.

use bails::{Component, PageContext, template};

#[template("home.html")]
struct View;

/// The home page.
pub struct Page;

impl bails::Page for Page {
    type Params = ();
    type State = ();

    async fn init((): (), _cx: &PageContext<'_>) -> bails::Result<()> {
        Ok(())
    }

    fn build((): &()) -> Box<dyn Component<()>> {
        Box::new(View)
    }
}

//! The home page, as Advanced Widgets' demo has it.

use antilia_widgets::{Dialog, DialogState, Theme};
use bails::push::TopicOf;
use bails::{
    Args, Component, ComponentExt, Container, Handle, Label, Link, ListView, Markup, Page, PageContext, RenderContext,
    Result, Text, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteExamples, SiteIndex};

use crate::catalog::{Category, DEMOS, Demo, Status};
use crate::frame::{Explanation, Frame, Framed, frame, looks, open_runs_where};
use crate::pictures;

const HOME: TopicOf<()> = TopicOf::new("home");

const DETAILS: Handle = Handle::new();

#[template("home.html")]
pub struct HomeView;

#[derive(Default, Serialize, Deserialize)]
pub struct Home {
    pub frame: Frame,
    pub details: DialogState,
    pub detail: Option<String>,
    /// The site's other examples, each its name and its address (#505); none outside the site.
    pub examples: Vec<(String, String)>,
}

impl Framed for Home {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Home {
    /// The dialog's demo, the first before any.
    fn demo(&self) -> &'static Demo {
        self.detail.as_deref().and_then(Demo::of).unwrap_or(&DEMOS[0])
    }
}

/// The home page, `/`.
pub struct HomePage;

impl Page for HomePage {
    type Params = ();
    type State = Home;

    async fn init(_params: (), cx: &PageContext<'_>) -> Result<Home> {
        let examples = match (cx.extension::<SiteIndex>(), cx.extension::<SiteExamples>()) {
            (Some(site), Some(SiteExamples(names))) => names
                .iter()
                .map(|name| ((*name).to_owned(), site.example_url(name)))
                .collect(),
            _ => Vec::new(),
        };
        Ok(Home {
            frame: Frame::of(cx),
            examples,
            ..Home::default()
        })
    }

    fn build(home: &Home) -> Box<dyn Component<Home>> {
        Box::new(HomeView {
            layout: frame(home.frame.notifications),
            runs_where_open: Link::new(open_runs_where::<Home>),
            demo_count: Label::new(|_: &Home| Demo::shown().count()),
            look_count: Label::new(|_: &Home| looks().len()),
            // Advanced Widgets' twelve: neither the browser's nor Teal.
            theme_count: Label::new(|_: &Home| Theme::all().len() - 1),
            // Nothing is pushed to it: it opens the connection the mark tells about.
            connection: Container::empty().subscribe_to(HOME),
            site_examples: Container::new(home_view::SiteExamples {
                site_example: ListView::new(
                    |home: &Home| home.examples.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
                    |name: String| home_view::site_examples::SiteExample {
                        site_entry: SiteEntry(name),
                    },
                ),
            })
            .visible_when(|home: &Home| !home.examples.is_empty()),
            categories: ListView::new(
                |_: &Home| Category::ALL.map(Category::key).to_vec(),
                |key: &'static str| {
                    let category = Category::of(key).expect("a category of the list");
                    home_view::Categories {
                        category: Label::new(move |_: &Home| Text::new(format!("category-{key}"))),
                        demos: ListView::new(
                            move |_: &Home| category.demos().map(|demo| demo.id).collect::<Vec<_>>(),
                            |id: &'static str| {
                                let demo = Demo::of(id).expect("a demo of the list");
                                home_view::categories::Demos {
                                    entry: Entry(demo),
                                    details_open: Link::new(move |home: &mut Home, cx| {
                                        home.detail = Some(demo.id.to_owned());
                                        home.details.open(cx, &DETAILS);
                                    }),
                                }
                            },
                        ),
                    }
                },
            ),
            details: Dialog::new(bails::lens!(Home => details))
                .labelled_by("details-title")
                .width("52em")
                .with_children(home_view::Details {
                    details_title: Label::new(|home: &Home| Text::new(home.demo().name_key())),
                    details_lead: Label::new(|home: &Home| Text::new(home.demo().description_key())),
                    details_category: Label::new(|home: &Home| {
                        Text::new(format!("category-{}", home.demo().category.key()))
                    }),
                    details_badge: Label::new(|home: &Home| Text::new(badge_key(home.demo())))
                        .visible_when(|home: &Home| badge_of(home.demo()).is_some()),
                    details_explanation: Explanation(Home::demo),
                    details_go: Go,
                })
                .handle(DETAILS),
        })
    }
}

/// The badge's text key and title key: a demo still coming has one.
fn badge_of(demo: &Demo) -> Option<(&'static str, &'static str)> {
    match demo.status {
        Status::Coming { .. } => Some(("badge-coming", "badge-coming-title")),
        Status::Shown { .. } => None,
    }
}

fn badge_key(demo: &Demo) -> &'static str {
    badge_of(demo).map_or("badge-coming-title", |(_, title)| title)
}

/// A demo's link in the index, with its badge and preview data.
struct Entry(&'static Demo);

impl Component<Home> for Entry {
    fn render(&self, markup: &Markup, _home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        let demo = self.0;
        let name = cx.text(&demo.name_key())?;
        let description = cx.text(&demo.description_key())?;
        let badge = match badge_of(demo) {
            Some((text, title)) => Some((cx.text(text)?, cx.text(title)?)),
            None => None,
        };
        cx.set_attribute("href", &crate::frame::link_of(demo));
        cx.set_attribute("data-description", &description);
        if let Some(picture) = pictures::of(demo) {
            cx.set_attribute("data-image", picture.url());
        }
        if let Status::Coming { .. } = demo.status {
            cx.append_attribute("class", "index__link--coming", " ");
        }
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<span class=\"index__name\">");
        out.text(&name);
        out.markup("</span>");
        if let Some((text, title)) = badge {
            out.markup("<span class=\"index__frameworks\"");
            out.attribute("title", &title);
            out.markup(">");
            out.text(&text);
            out.markup("</span>");
        }
        cx.close_tag(markup);
        Ok(())
    }
}

/// The link to one of the site's other examples, at its host, with what it shows for the preview.
struct SiteEntry(String);

impl Component<Home> for SiteEntry {
    fn render(&self, markup: &Markup, home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        let Some((name, url)) = home.examples.iter().find(|(name, _)| *name == self.0) else {
            return Ok(());
        };
        let description = cx.text(&format!("example-{name}"))?;
        cx.set_attribute("href", url);
        cx.set_attribute("data-description", &description);
        cx.open_tag(markup);
        let out = cx.out();
        out.markup("<span class=\"index__name\">");
        out.text(name);
        out.markup("</span>");
        cx.close_tag(markup);
        Ok(())
    }
}

/// The dialog's link to the demo or its issue.
struct Go;

impl Component<Home> for Go {
    fn render(&self, markup: &Markup, home: &Home, cx: &mut RenderContext<'_>) -> Result<()> {
        let demo = home.demo();
        let (key, number) = match demo.status {
            Status::Shown { .. } => ("open-demo", None),
            Status::Coming { issue } => ("open-issue", Some(issue)),
        };
        let text = match number {
            Some(issue) => cx.text_with(key, &Args::new().with("issue", issue))?,
            None => cx.text(key)?,
        };
        cx.set_attribute("href", &crate::frame::link_of(demo));
        cx.open_tag(markup);
        let out = cx.out();
        out.text(&text);
        out.markup(" &rarr;");
        cx.close_tag(markup);
        Ok(())
    }
}

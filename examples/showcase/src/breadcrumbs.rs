//! Breadcrumbs, `/breadcrumbs`: a site whose crumbs lead to this page with the parameter `path`, folders that go
//! deeper and back by Ajax, and a long trail whose separator and number of crumbs shown are chosen.

use antilia_widgets::font_awesome::{
    BOX, COMPUTER, DESKTOP, FILE_CODE, FILE_INVOICE, FOLDER, GLOBE, GRADUATION_CAP, HARD_DRIVE, HEADSET, HOUSE, IMAGES,
    LAPTOP, MOBILE, MOBILE_SCREEN, MOUNTAIN, MUSIC, SCREWDRIVER_WRENCH, STORE, UMBRELLA_BEACH,
};
use antilia_widgets::{Breadcrumb, BreadcrumbSeparator, Crumb, Icon};
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Label, Link, ListView, Page, PageContext, Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

#[template("breadcrumbs.html")]
struct BreadcrumbsView;

/// The page's address.
pub const PATH: &str = "/breadcrumbs";

/// A page of the site or a folder of the drive, with those below it.
pub struct Place {
    name: &'static str,
    icon: Icon,
    below: &'static [Place],
}

const fn place(name: &'static str, icon: Icon, below: &'static [Place]) -> Place {
    Place { name, icon, below }
}

/// The pages of a site, under its home page.
pub static SITE: Place = place(
    "home",
    HOUSE,
    &[
        place(
            "products",
            STORE,
            &[
                place(
                    "computers",
                    COMPUTER,
                    &[place("laptops", LAPTOP, &[]), place("desktops", DESKTOP, &[])],
                ),
                place(
                    "phones",
                    MOBILE_SCREEN,
                    &[place("smartphones", MOBILE, &[]), place("phone-cases", BOX, &[])],
                ),
            ],
        ),
        place(
            "services",
            HEADSET,
            &[
                place("support", SCREWDRIVER_WRENCH, &[]),
                place("training", GRADUATION_CAP, &[]),
            ],
        ),
    ],
);

/// The folders of a drive.
pub static FILES: Place = place(
    "files",
    HARD_DRIVE,
    &[
        place(
            "documents",
            FOLDER,
            &[
                place(
                    "projects",
                    FOLDER,
                    &[
                        place(
                            "widgets",
                            FOLDER,
                            &[place(
                                "src",
                                FOLDER,
                                &[
                                    place("main", FOLDER, &[place("java", FILE_CODE, &[])]),
                                    place("test", FOLDER, &[]),
                                ],
                            )],
                        ),
                        place("website", GLOBE, &[]),
                    ],
                ),
                place(
                    "invoices",
                    FILE_INVOICE,
                    &[place("year2025", FOLDER, &[]), place("year2026", FOLDER, &[])],
                ),
            ],
        ),
        place(
            "pictures",
            IMAGES,
            &[place(
                "holidays",
                FOLDER,
                &[place("beach", UMBRELLA_BEACH, &[]), place("mountains", MOUNTAIN, &[])],
            )],
        ),
        place("music", MUSIC, &[]),
    ],
);

/// The folder the drill-down starts at, deep enough for its trail to collapse.
pub const FIRST_FOLDER: [&str; 4] = ["documents", "projects", "widgets", "src"];

/// How many crumbs the folders' trail shows at most.
pub const FOLDERS_MAX_ITEMS: usize = 4;

/// The settings' trail: down to the deepest folder.
pub const LONG_TRAIL: [&str; 6] = ["documents", "projects", "widgets", "src", "main", "java"];

/// How many crumbs the settings may show at most, 0 for all.
pub const MAX_ITEMS: [usize; 5] = [0, 2, 3, 4, 5];

const SEPARATORS: [BreadcrumbSeparator; 3] = [
    BreadcrumbSeparator::Chevron,
    BreadcrumbSeparator::Slash,
    BreadcrumbSeparator::Arrow,
];

impl Place {
    /// The places from this one down the names of `path`; `None` when there is no such place.
    fn at<S: AsRef<str>>(&'static self, path: &[S]) -> Option<Vec<&'static Place>> {
        let mut places = vec![self];
        for name in path {
            let below = places.last()?.below.iter().find(|place| place.name == name.as_ref())?;
            places.push(below);
        }
        Some(places)
    }

    fn label(&self) -> String {
        text(&key(self.name))
    }
}

fn key(name: &str) -> String {
    format!("breadcrumbs-place-{name}")
}

/// The page's parameters: the path of the site's page shown, its names joined by `/`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SitePath {
    /// `products/computers`, for one.
    pub path: Option<String>,
}

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Breadcrumbs {
    /// The frame's.
    pub frame: Frame,
    /// The site's page shown, by the names below the home page.
    pub site: Vec<String>,
    /// The folder opened, by the names below the drive.
    pub folder: Vec<String>,
    /// The settings' separator.
    pub separator: BreadcrumbSeparator,
    /// How many crumbs the settings show at most, 0 for all.
    pub max_items: usize,
    /// The crumb last chosen in the settings' trail.
    pub chosen: Option<String>,
}

impl Framed for Breadcrumbs {
    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

/// The address of the site's page at `names`.
fn site_url(names: &[&str]) -> String {
    if names.is_empty() {
        PATH.to_owned()
    } else {
        format!("{PATH}?path={}", names.join("/"))
    }
}

impl Breadcrumbs {
    fn site_places(&self) -> Vec<&'static Place> {
        SITE.at(&self.site).unwrap_or_else(|| vec![&SITE])
    }

    fn folder_places(&self) -> Vec<&'static Place> {
        FILES.at(&self.folder).unwrap_or_else(|| vec![&FILES])
    }

    fn site_crumbs(&self) -> Vec<Crumb> {
        let places = self.site_places();
        let names: Vec<&str> = places.iter().skip(1).map(|place| place.name).collect();
        places
            .iter()
            .enumerate()
            .map(|(depth, place)| Crumb::link(key(place.name), site_url(&names[..depth])).icon(place.icon))
            .collect()
    }

    fn folder_crumbs(&self) -> Vec<Crumb> {
        self.folder_places()
            .iter()
            .map(|place| Crumb::event(key(place.name)).icon(place.icon))
            .collect()
    }

    fn site_below(&self) -> Vec<String> {
        let places = self.site_places();
        let shown = places.last().expect("the home page at least");
        shown.below.iter().map(|place| place.name.to_owned()).collect()
    }

    /// The address of the site's page `name`, below the one shown.
    fn site_url_below(&self, name: &str) -> String {
        let mut names: Vec<&str> = self.site.iter().map(String::as_str).collect();
        names.push(name);
        site_url(&names)
    }

    fn subfolders(&self) -> Vec<String> {
        let places = self.folder_places();
        places
            .last()
            .expect("the drive at least")
            .below
            .iter()
            .map(|place| place.name.to_owned())
            .collect()
    }
}

fn long_crumbs(_: &Breadcrumbs) -> Vec<Crumb> {
    FILES
        .at(&LONG_TRAIL)
        .expect("the long trail is in the drive")
        .iter()
        .map(|place| Crumb::event(key(place.name)).icon(place.icon))
        .collect()
}

fn separator_key(separator: BreadcrumbSeparator) -> &'static str {
    match separator {
        BreadcrumbSeparator::Chevron => "breadcrumbs-separator-chevron",
        BreadcrumbSeparator::Slash => "breadcrumbs-separator-slash",
        BreadcrumbSeparator::Arrow => "breadcrumbs-separator-arrow",
    }
}

fn separator_name(separator: BreadcrumbSeparator) -> &'static str {
    &separator_key(separator)["breadcrumbs-separator-".len()..]
}

fn separator_of(name: &str) -> BreadcrumbSeparator {
    SEPARATORS
        .into_iter()
        .find(|separator| separator_name(*separator) == name)
        .unwrap_or_default()
}

fn pressed(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

/// The settings' trail, chosen anew.
fn settings_trail(breadcrumbs: &Breadcrumbs) -> impl Component<Breadcrumbs> + use<> {
    Breadcrumb::new(long_crumbs)
        .separator(breadcrumbs.separator)
        .max_items(breadcrumbs.max_items)
        .on_crumb(|breadcrumbs: &mut Breadcrumbs, place, cx: &mut EventContext<'_>| {
            breadcrumbs.chosen = Some(LONG_TRAIL[..place].last().copied().unwrap_or(FILES.name).to_owned());
            cx.add("settings_status");
        })
}

/// The page.
pub struct BreadcrumbsPage;

impl Page for BreadcrumbsPage {
    type Params = SitePath;
    type State = Breadcrumbs;

    async fn init(params: SitePath, cx: &PageContext<'_>) -> Result<Breadcrumbs> {
        let site: Vec<String> = params
            .path
            .as_deref()
            .map(|path| path.split('/').map(str::to_owned).collect())
            .filter(|names: &Vec<String>| SITE.at(names).is_some())
            .unwrap_or_default();
        Ok(Breadcrumbs {
            frame: Frame::of(cx),
            site,
            folder: FIRST_FOLDER.map(str::to_owned).to_vec(),
            separator: BreadcrumbSeparator::Chevron,
            max_items: FOLDERS_MAX_ITEMS,
            chosen: None,
        })
    }

    fn build(breadcrumbs: &Breadcrumbs) -> Box<dyn Component<Breadcrumbs>> {
        Box::new(BreadcrumbsView {
            layout: demo(breadcrumbs.frame.notifications, Demo::shown_by("breadcrumbs.rs")),
            site_trail: Breadcrumb::new(Breadcrumbs::site_crumbs),
            site_heading: Label::new(|breadcrumbs: &Breadcrumbs| {
                breadcrumbs
                    .site_places()
                    .last()
                    .map(|place| place.label())
                    .unwrap_or_default()
            }),
            site_below: Label::new(|breadcrumbs: &Breadcrumbs| {
                let label = breadcrumbs
                    .site_places()
                    .last()
                    .map(|place| place.label())
                    .unwrap_or_default();
                let key = if breadcrumbs.site_below().is_empty() {
                    "breadcrumbs-site-leaf"
                } else {
                    "breadcrumbs-site-below"
                };
                text_with(key, &Args::new().with("page", label))
            }),
            site_pages: ListView::new(Breadcrumbs::site_below, |name: String| {
                let below = name.clone();
                breadcrumbs_view::SitePages {
                    link: Container::new(breadcrumbs_view::site_pages::Link {
                        label: Label::new(move |_: &Breadcrumbs| text(&key(&name))),
                    })
                    .set_attribute("href", move |breadcrumbs: &Breadcrumbs| {
                        breadcrumbs.site_url_below(&below)
                    }),
                }
            }),
            folder_view: Container::new(breadcrumbs_view::FolderView {
                folder_trail: Breadcrumb::new(Breadcrumbs::folder_crumbs)
                    .separator(BreadcrumbSeparator::Slash)
                    .max_items(FOLDERS_MAX_ITEMS)
                    .on_crumb(|breadcrumbs: &mut Breadcrumbs, place, cx| {
                        breadcrumbs.folder.truncate(place);
                        cx.add("folder_view");
                    }),
                folder_heading: Label::new(|breadcrumbs: &Breadcrumbs| {
                    breadcrumbs
                        .folder_places()
                        .last()
                        .map(|place| place.label())
                        .unwrap_or_default()
                }),
                subfolders: ListView::new(Breadcrumbs::subfolders, |name: String| {
                    let shown = name.clone();
                    breadcrumbs_view::folder_view::Subfolders {
                        open: Link::new(move |breadcrumbs: &mut Breadcrumbs, cx| {
                            breadcrumbs.folder.push(name.clone());
                            if FILES.at(&breadcrumbs.folder).is_none() {
                                breadcrumbs.folder.pop();
                            }
                            cx.add("folder_view");
                        })
                        .with_children(breadcrumbs_view::folder_view::subfolders::Open {
                            label: Label::new(move |_: &Breadcrumbs| text(&key(&shown))),
                        }),
                    }
                }),
                empty_folder: Container::empty()
                    .visible_when(|breadcrumbs: &Breadcrumbs| breadcrumbs.subfolders().is_empty()),
            })
            .with_markup_id(),
            settings: Container::new(breadcrumbs_view::Settings {
                separators: ListView::new(
                    |_: &Breadcrumbs| {
                        SEPARATORS
                            .map(|separator| separator_name(separator).to_owned())
                            .to_vec()
                    },
                    |name: String| {
                        let separator = separator_of(&name);
                        breadcrumbs_view::settings::Separators {
                            choose: Link::new(move |breadcrumbs: &mut Breadcrumbs, cx| {
                                breadcrumbs.separator = separator;
                                cx.add("settings");
                            })
                            .with_children(breadcrumbs_view::settings::separators::Choose {
                                label: Label::new(move |_: &Breadcrumbs| text(separator_key(separator))),
                            })
                            .set_attribute("aria-pressed", move |breadcrumbs: &Breadcrumbs| {
                                pressed(breadcrumbs.separator == separator)
                            }),
                        }
                    },
                ),
                counts: ListView::new(
                    |_: &Breadcrumbs| MAX_ITEMS.to_vec(),
                    |count: usize| breadcrumbs_view::settings::Counts {
                        choose: Link::new(move |breadcrumbs: &mut Breadcrumbs, cx| {
                            breadcrumbs.max_items = count;
                            cx.add("settings");
                        })
                        .with_children(breadcrumbs_view::settings::counts::Choose {
                            label: Label::new(move |_: &Breadcrumbs| {
                                if count == 0 {
                                    text("breadcrumbs-all")
                                } else {
                                    count.to_string()
                                }
                            }),
                        })
                        .set_attribute("aria-pressed", move |breadcrumbs: &Breadcrumbs| {
                            pressed(breadcrumbs.max_items == count)
                        }),
                    },
                ),
                settings_trail: settings_trail(breadcrumbs),
            })
            .with_markup_id(),
            settings_status: Label::new(|breadcrumbs: &Breadcrumbs| match &breadcrumbs.chosen {
                Some(name) => text_with("breadcrumbs-chose", &Args::new().with("place", text(&key(name)))),
                None => text("breadcrumbs-settings-start"),
            })
            .with_markup_id(),
        })
    }
}

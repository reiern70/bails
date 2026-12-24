//! Breadcrumbs, `/breadcrumbs`: a site whose crumbs lead to this page with the parameter `path`, folders that go
//! deeper and back by Ajax, and a long trail whose separator and number of crumbs shown are chosen, as pills.

use antilia_widgets::font_awesome::{
    BOX, COMPUTER, DESKTOP, FILE_CODE, FILE_INVOICE, FOLDER, GLOBE, GRADUATION_CAP, HARD_DRIVE, HEADSET, HOUSE, IMAGES,
    LAPTOP, MOBILE, MOBILE_SCREEN, MOUNTAIN, MUSIC, SCREWDRIVER_WRENCH, STORE, UMBRELLA_BEACH,
};
use antilia_widgets::{Breadcrumb, BreadcrumbSeparator, Crumb, Dropdown, Icon, Tabs};
use bails::{
    Args, Component, ComponentExt, Container, EventContext, Form, Handle, Label, Link, ListView, Page, PageContext,
    Result, template,
};
use serde::{Deserialize, Serialize};

use crate::catalog::Demo;
use crate::frame::{Frame, Framed, demo, text, text_with};

const PREVIEW: Handle = Handle::new();
const SETTINGS_STATUS: Handle = Handle::new();
const FOLDER_VIEW: Handle = Handle::new();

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
                    &[place("smartphones", MOBILE, &[]), place("phoneCases", BOX, &[])],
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

    /// The place `name`, this one or one below it.
    fn named(&'static self, name: &str) -> Option<&'static Place> {
        if self.name == name {
            return Some(self);
        }
        self.below.iter().find_map(|place| place.named(name))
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The case shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<String>,
}

/// The page's state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Breadcrumbs {
    /// The frame's.
    pub frame: Frame,
    /// The case shown: the site's when the address has a path.
    pub case: String,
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
            .map(|(depth, place)| crumb(Crumb::link(key(place.name), site_url(&names[..depth])), depth, place))
            .collect()
    }

    fn folder_crumbs(&self) -> Vec<Crumb> {
        self.folder_places()
            .iter()
            .enumerate()
            .map(|(depth, place)| crumb(Crumb::event(key(place.name)), depth, place))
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
        .enumerate()
        .map(|(depth, place)| crumb(Crumb::event(key(place.name)), depth, place))
        .collect()
}

fn separator_name(separator: BreadcrumbSeparator) -> &'static str {
    match separator {
        BreadcrumbSeparator::Chevron => "chevron",
        BreadcrumbSeparator::Slash => "slash",
        BreadcrumbSeparator::Arrow => "arrow",
    }
}

/// The icon of the place `name`.
fn icon_of(name: &str) -> Icon {
    SITE.named(name)
        .or_else(|| FILES.named(name))
        .map_or(FOLDER, |place| place.icon)
}

/// Draws the settings' trail again as chosen.
fn chosen(_: &mut Breadcrumbs, cx: &mut EventContext<'_>) {
    cx.add(&PREVIEW);
}

/// The crumb of a place, with its icon when it is the first.
fn crumb(crumb: Crumb, depth: usize, place: &Place) -> Crumb {
    if depth == 0 { crumb.icon(place.icon) } else { crumb }
}

/// The settings' trail, chosen anew.
fn settings_trail(breadcrumbs: &Breadcrumbs) -> impl Component<Breadcrumbs> + use<> {
    Breadcrumb::new(long_crumbs)
        .separator(breadcrumbs.separator)
        .max_items(breadcrumbs.max_items)
        .on_crumb(|breadcrumbs: &mut Breadcrumbs, place, cx: &mut EventContext<'_>| {
            breadcrumbs.chosen = Some(LONG_TRAIL[..place].last().copied().unwrap_or(FILES.name).to_owned());
            cx.add(&SETTINGS_STATUS);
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
            case: params.case.unwrap_or_default(),
            site,
            folder: FIRST_FOLDER.map(str::to_owned).to_vec(),
            separator: BreadcrumbSeparator::Chevron,
            max_items: FOLDERS_MAX_ITEMS,
            chosen: None,
        })
    }

    fn params(breadcrumbs: &Breadcrumbs) -> Option<SitePath> {
        Some(SitePath {
            path: Some(breadcrumbs.site.join("/")).filter(|path| !path.is_empty()),
            case: Some(breadcrumbs.case.clone()).filter(|case| !case.is_empty()),
        })
    }

    fn build(breadcrumbs: &Breadcrumbs) -> Box<dyn Component<Breadcrumbs>> {
        Box::new(BreadcrumbsView {
            layout: demo(breadcrumbs.frame.notifications, Demo::shown_by("breadcrumbs.rs")),
            cases: Tabs::new("case", bails::lens!(Breadcrumbs => case))
                .design(antilia_widgets::tabs::Design::Pills)
                .with_children(breadcrumbs_view::Cases {
                    site_case: Container::new(breadcrumbs_view::cases::SiteCase {
                        site_trail: Breadcrumb::new(Breadcrumbs::site_crumbs),
                        site_heading: Label::new(|breadcrumbs: &Breadcrumbs| label_of(&breadcrumbs.site_places())),
                        site_below: Label::new(|breadcrumbs: &Breadcrumbs| {
                            let key = if breadcrumbs.site_below().is_empty() {
                                "breadcrumbs-site-leaf"
                            } else {
                                "breadcrumbs-site-below"
                            };
                            text_with(key, &Args::new().with("page", label_of(&breadcrumbs.site_places())))
                        }),
                        site_pages: ListView::new(Breadcrumbs::site_below, |name: String| {
                            let below = name.clone();
                            breadcrumbs_view::cases::site_case::SitePages {
                                link: Container::new(breadcrumbs_view::cases::site_case::site_pages::Link {
                                    icon: icon_of(&name),
                                    label: Label::new(move |_: &Breadcrumbs| text(&key(&name))),
                                })
                                .set_attribute("href", move |breadcrumbs: &Breadcrumbs| {
                                    breadcrumbs.site_url_below(&below)
                                }),
                            }
                        }),
                    }),
                    folders_case: Container::new(breadcrumbs_view::cases::FoldersCase {
                        folder_view: Container::new(breadcrumbs_view::cases::folders_case::FolderView {
                            folder_trail: Breadcrumb::new(Breadcrumbs::folder_crumbs)
                                .max_items(FOLDERS_MAX_ITEMS)
                                .on_crumb(|breadcrumbs: &mut Breadcrumbs, place, cx| {
                                    breadcrumbs.folder.truncate(place);
                                    cx.add(&FOLDER_VIEW);
                                }),
                            folder_heading: Label::new(|breadcrumbs: &Breadcrumbs| {
                                label_of(&breadcrumbs.folder_places())
                            }),
                            subfolders: ListView::new(Breadcrumbs::subfolders, |name: String| {
                                let (icon, shown) = (icon_of(&name), name.clone());
                                breadcrumbs_view::cases::folders_case::folder_view::Subfolders {
                                    open: Link::new(move |breadcrumbs: &mut Breadcrumbs, cx| {
                                        breadcrumbs.folder.push(name.clone());
                                        if FILES.at(&breadcrumbs.folder).is_none() {
                                            breadcrumbs.folder.pop();
                                        }
                                        cx.add(&FOLDER_VIEW);
                                    })
                                    .with_children(
                                        breadcrumbs_view::cases::folders_case::folder_view::subfolders::Open {
                                            icon,
                                            label: Label::new(move |_: &Breadcrumbs| text(&key(&shown))),
                                        },
                                    ),
                                }
                            }),
                            empty_folder: Container::empty()
                                .visible_when(|breadcrumbs: &Breadcrumbs| breadcrumbs.subfolders().is_empty()),
                        })
                        .handle(FOLDER_VIEW),
                    }),
                    settings_case: Container::new(breadcrumbs_view::cases::SettingsCase {
                        form: Form::new(breadcrumbs_view::cases::settings_case::Form {
                            separator: Dropdown::new(bails::lens!(Breadcrumbs => separator), |_: &Breadcrumbs| {
                                SEPARATORS.to_vec()
                            })
                            .renderer((
                                |separator: &BreadcrumbSeparator| separator_name(*separator).to_owned(),
                                |separator: &BreadcrumbSeparator| {
                                    text(&format!("breadcrumbs-separator-{}", separator_name(*separator)))
                                },
                            ))
                            .required()
                            .on_update("change", chosen),
                            max_items: Dropdown::new(bails::lens!(Breadcrumbs => max_items), |_: &Breadcrumbs| {
                                MAX_ITEMS.to_vec()
                            })
                            .renderer((
                                |count: &usize| count.to_string(),
                                |count: &usize| {
                                    if *count == 0 {
                                        text("breadcrumbs-all")
                                    } else {
                                        count.to_string()
                                    }
                                },
                            ))
                            .required()
                            .on_update("change", chosen),
                        }),
                        preview: Container::new(breadcrumbs_view::cases::settings_case::Preview {
                            settings_trail: settings_trail(breadcrumbs),
                        })
                        .handle(PREVIEW),
                        settings_status: Label::new(|breadcrumbs: &Breadcrumbs| match &breadcrumbs.chosen {
                            Some(name) => text_with("breadcrumbs-chose", &Args::new().with("place", text(&key(name)))),
                            None => text("breadcrumbs-settings-start"),
                        })
                        .handle(SETTINGS_STATUS),
                    }),
                }),
        })
    }
}

/// The name of the last of `places`, the one shown.
fn label_of(places: &[&'static Place]) -> String {
    places.last().map(|place| place.label()).unwrap_or_default()
}

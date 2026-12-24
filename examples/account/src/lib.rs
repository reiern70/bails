//! An account's settings in the tabs of Advanced Widgets (#65): its profile, its plan and its invoices, each a tab whose
//! panel the server renders when the tab is chosen, by Ajax. The tab chosen is kept in the page's state and in its URL,
//! `/?tab=plan`, so a page loaded again, a link or a bookmark opens at it; each tab is a link to the page at it, which
//! works without JavaScript too.
//!
//! The plan's tab upgrades the plan by Ajax, which adds an invoice, shown when the invoices' tab is chosen next.
//!
//! The team's tab invites someone with the wizard of Advanced Widgets: their name and email, their access, a note
//! when the user asks for one, and a last look before the invitation. Next checks the step shown, Previous keeps what
//! was typed, and Finish adds the invitee to the team.
//!
//! Its texts are in English, Spanish, French and German, in `texts/`, with the widgets' own, in the language the
//! browser's `Accept-Language` chooses. The roles a member and an invitation have are texts of the page, shown as the
//! state says.
//!
//! `main.rs` serves the application on Axum, and `tests/account.rs` drives it with the tester.

use antilia_widgets::wizard::WizardState;
use antilia_widgets::{Tabs, WidgetTextsExt, WidgetsExt, Wizard};
use bails::form::{FormTextsExt, Length, ValidationError};
use bails::{
    App, AppBuilder, CheckBox, Component, ComponentExt, Container, Handle, Label, Link, ListView, Mode, Page,
    PageContext, Result, TextArea, TextField, Texts, lens, template,
};
use serde::{Deserialize, Serialize};
use site_bar::{SiteBar, SiteBarExt, SiteBarTextsExt};

const PLAN: Handle = Handle::new();
const TEAM: Handle = Handle::new();

#[template("page.html")]
struct PageView;

/// The page's parameters: the tab it opens at, `/?tab=plan`.
#[derive(Default, Serialize, Deserialize)]
pub struct Tab {
    /// The key of the tab, the first one when none.
    pub tab: Option<String>,
}

/// An invoice of the account.
#[derive(Clone, Serialize, Deserialize)]
struct Invoice {
    what: String,
    amount: String,
}

/// Someone invited to the account's team.
#[derive(Clone, Serialize, Deserialize)]
struct Member {
    name: String,
    admin: bool,
}

/// The invitation the wizard fills in.
#[derive(Default, Serialize, Deserialize)]
struct Invitation {
    wizard: WizardState,
    name: String,
    email: String,
    admin: bool,
    noted: bool,
    message: String,
}

/// The page's state.
#[derive(Serialize, Deserialize)]
pub struct Account {
    /// The key of the tab chosen.
    tab: String,
    plan: String,
    invoices: Vec<Invoice>,
    team: Vec<Member>,
    invitation: Invitation,
}

/// The account's page.
pub struct AccountPage;

impl Page for AccountPage {
    type Params = Tab;
    type State = Account;

    async fn init(params: Tab, _cx: &PageContext<'_>) -> Result<Account> {
        Ok(Account {
            tab: params.tab.unwrap_or_default(),
            plan: "Free".into(),
            invoices: Vec::new(),
            team: Vec::new(),
            invitation: Invitation::default(),
        })
    }

    /// The tab chosen goes into the page's URL, which the client puts into the browser's address bar.
    fn params(account: &Account) -> Option<Tab> {
        Some(Tab {
            tab: Some(account.tab.clone()).filter(|tab| !tab.is_empty()),
        })
    }

    fn build(_account: &Account) -> Box<dyn Component<Account>> {
        Box::new(PageView {
            site_bar: SiteBar::new(),
            tabs: Tabs::new("tab", lens!(Account => tab))
                .lazy()
                .with_children(page_view::Tabs {
                    profile: Container::new(page_view::tabs::Profile {
                        name: Label::new(|_: &Account| "Ada Lovelace"),
                        email: Label::new(|_: &Account| "ada@example.com"),
                    }),
                    plan: Container::new(page_view::tabs::Plan {
                        current: Label::new(|account: &Account| account.plan.clone()),
                        upgrade: Link::new(|account: &mut Account, cx| {
                            account.plan = "Pro".into();
                            account.invoices.push(Invoice {
                                what: "Pro".into(),
                                amount: "12.00".into(),
                            });
                            cx.add(&PLAN);
                        })
                        .visible_when(|account: &Account| account.plan == "Free"),
                    })
                    .handle(PLAN),
                    invoices: Container::new(page_view::tabs::Invoices {
                        none: Container::empty().visible_when(|account: &Account| account.invoices.is_empty()),
                        rows: ListView::new(
                            |account: &Account| (0..account.invoices.len()).collect::<Vec<_>>(),
                            |index: usize| page_view::tabs::invoices::Rows {
                                what: Label::new(move |account: &Account| account.invoices[index].what.clone()),
                                amount: Label::new(move |account: &Account| account.invoices[index].amount.clone()),
                            },
                        ),
                    }),
                    team: Container::new(page_view::tabs::Team {
                        alone: Container::empty().visible_when(|account: &Account| account.team.is_empty()),
                        members: ListView::new(
                            |account: &Account| (0..account.team.len()).collect::<Vec<_>>(),
                            |index: usize| page_view::tabs::team::Members {
                                who: Label::new(move |account: &Account| account.team[index].name.clone()),
                                role: Container::new(page_view::tabs::team::members::Role {
                                    admin: Container::empty()
                                        .visible_when(move |account: &Account| account.team[index].admin),
                                    member: Container::empty()
                                        .visible_when(move |account: &Account| !account.team[index].admin),
                                }),
                            },
                        ),
                        invite: Wizard::new(lens!(Account => invitation.wizard))
                            .validator("person", |account: &Account| {
                                let email = &account.invitation.email;
                                match email.split_once('@') {
                                    Some((user, domain)) if !user.is_empty() && domain.contains('.') => Ok(()),
                                    _ => Err(ValidationError::new("not-an-email")
                                        .with("input", email.clone())
                                        .at("email")),
                                }
                            })
                            .validator("person", |account: &Account| {
                                if account.team.iter().any(|member| member.name == account.invitation.name) {
                                    Err(ValidationError::new("already-invited").at("name"))
                                } else {
                                    Ok(())
                                }
                            })
                            .on_finish(|account: &mut Account, cx| {
                                let invitation = std::mem::take(&mut account.invitation);
                                account.team.push(Member {
                                    name: invitation.name,
                                    admin: invitation.admin,
                                });
                                cx.add(&TEAM);
                            })
                            .with_children(page_view::tabs::team::Invite {
                                person: Container::new(page_view::tabs::team::invite::Person {
                                    name: TextField::new(lens!(Account => invitation.name))
                                        .required()
                                        .validator(Length::max(40)),
                                    email: TextField::new(lens!(Account => invitation.email)).required(),
                                }),
                                access: Container::new(page_view::tabs::team::invite::Access {
                                    admin: CheckBox::new(lens!(Account => invitation.admin)),
                                    noted: CheckBox::new(lens!(Account => invitation.noted)),
                                }),
                                note: Container::new(page_view::tabs::team::invite::Note {
                                    message: TextArea::new(lens!(Account => invitation.message))
                                        .required()
                                        .validator(Length::max(200)),
                                })
                                .visible_when(|account: &Account| account.invitation.noted),
                                confirm: Container::new(page_view::tabs::team::invite::Confirm {
                                    summary: Label::new(|account: &Account| {
                                        let invitation = &account.invitation;
                                        format!("{} <{}>", invitation.name, invitation.email)
                                    }),
                                    as_admin: Container::empty()
                                        .visible_when(|account: &Account| account.invitation.admin),
                                    as_member: Container::empty()
                                        .visible_when(|account: &Account| !account.invitation.admin),
                                }),
                            }),
                    })
                    .handle(TEAM),
                }),
        })
    }
}

/// The application's texts, in English, Spanish, French and German, English being the default: the titles of the tabs
/// and of the wizard's steps and the messages of its checks, the page's, and the widgets'.
///
/// # Panics
///
/// When they do not read: a mistake of the example, which its tests find.
pub fn texts() -> Texts {
    Texts::builder()
        .site_bar_texts(&["en", "es", "fr", "de"])
        .add("en", include_str!("../texts/en.ftl"))
        .add("es", include_str!("../texts/es.ftl"))
        .add("fr", include_str!("../texts/fr.ftl"))
        .add("de", include_str!("../texts/de.ftl"))
        .add_template("page", "en", include_str!("../texts/en/page.ftl"))
        .add_template("page", "es", include_str!("../texts/es/page.ftl"))
        .add_template("page", "fr", include_str!("../texts/fr/page.ftl"))
        .add_template("page", "de", include_str!("../texts/de/page.ftl"))
        .form_texts(&["en", "es", "fr", "de"])
        .widget_texts(&["en", "es", "fr", "de"])
        .default_language("en")
        .build()
        .expect("the account's texts read")
}

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and their texts with the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    App::builder()
        .mount::<AccountPage>("/")
        .widgets()
        // The bar on top of the page on the examples' site (#222).
        .site_bar()
        .texts(texts())
        .mode(mode)
}

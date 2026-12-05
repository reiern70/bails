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
//! `main.rs` serves the application on Axum, and `tests/account.rs` drives it with the tester.

use antilia_widgets::wizard::WizardState;
use antilia_widgets::{Tabs, WidgetTextsExt, WidgetsExt, Wizard};
use bails::form::{Length, ValidationError};
use bails::{
    App, AppBuilder, CheckBox, Component, ComponentExt, Container, Label, Link, ListView, Mode, Page, PageContext,
    Result, TextArea, TextField, Texts, lens, template,
};
use serde::{Deserialize, Serialize};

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
                                what: "Pro plan".into(),
                                amount: "12.00".into(),
                            });
                            cx.add("tabs:plan");
                        })
                        .visible_when(|account: &Account| account.plan == "Free"),
                    }),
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
                                role: Label::new(move |account: &Account| {
                                    if account.team[index].admin {
                                        "administrator"
                                    } else {
                                        "member"
                                    }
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
                                cx.add("tabs:team");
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
                                        let role = if invitation.admin {
                                            "an administrator"
                                        } else {
                                            "a member"
                                        };
                                        format!("{} <{}> as {role}", invitation.name, invitation.email)
                                    }),
                                }),
                            }),
                    }),
                }),
        })
    }
}

/// The titles of the tabs and of the wizard's steps, and the messages of its checks, in English.
const TEXTS: &str = "
profile = Profile
plan = Plan
invoices = Invoices
team = Team
person = Who to invite
access = What they may do
note = A note for them
confirm = Send the invitation?
not-an-email = { $input } is not an email address.
already-invited = { $label } is in the team already.
";

/// The labels of the wizard's fields, for its messages, in the page's own bundle.
const PAGE_TEXTS: &str = "
person-name-label = The name
person-email-label = The email
note-message-label = The note
";

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and their texts with the page's.
pub fn app(mode: Mode) -> App {
    builder(mode).build()
}

/// What [`app`] is built from, for a server that sets its own stores and limits before it builds it, as the
/// examples' site does (#175).
pub fn builder(mode: Mode) -> AppBuilder {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .add_template("page", "en", PAGE_TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<AccountPage>("/")
        .widgets()
        .texts(texts)
        .mode(mode)
}

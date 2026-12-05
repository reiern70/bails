//! An account's settings in the tabs of Advanced Widgets (#65): its profile, its plan and its invoices, each a tab whose
//! panel the server renders when the tab is chosen, by Ajax. The tab chosen is kept in the page's state and in its URL,
//! `/?tab=plan`, so a page loaded again, a link or a bookmark opens at it; each tab is a link to the page at it, which
//! works without JavaScript too.
//!
//! The plan's tab upgrades the plan by Ajax, which adds an invoice, shown when the invoices' tab is chosen next.
//!
//! `main.rs` serves the application on Axum, and `tests/account.rs` drives it with the tester.

use bails::{
    App, Component, ComponentExt, Container, Label, Link, ListView, Mode, Page, PageContext, Result, Texts, lens,
    template,
};
use bails_widgets::{Tabs, WidgetTextsExt, WidgetsExt};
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

/// The page's state.
#[derive(Serialize, Deserialize)]
pub struct Account {
    /// The key of the tab chosen.
    tab: String,
    plan: String,
    invoices: Vec<Invoice>,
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
                }),
        })
    }
}

/// The titles of the tabs, in English.
const TEXTS: &str = "
profile = Profile
plan = Plan
invoices = Invoices
";

/// The application, running in `mode`: [`Mode::Development`] for the tester, which finds the components by their
/// paths in the page. It serves the widgets' scripts and style sheets, and their texts with the page's.
pub fn app(mode: Mode) -> App {
    let texts = Texts::builder()
        .add("en", TEXTS)
        .widget_texts(&["en"])
        .build()
        .expect("the texts read");
    App::builder()
        .mount::<AccountPage>("/")
        .widgets()
        .texts(texts)
        .mode(mode)
        .build()
}

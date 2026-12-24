//! The flows of the showcase's pages (#38), followed as a browser follows them, on both sides:
//!
//! - `table`: a fresh visit to `/customers`, the data table.
//! - `page`: an Ajax click on the table's next page; from the tenth page, back to the first.
//! - `sort`: an Ajax click on a header, that of the names twice, then that of the cities twice.
//! - `search`: the table's search, by Ajax: three digits, which some 30 to 120 of the 10,000 names hold.
//! - `edit`: a fresh visit to `/customer/<id>`, a customer's form.
//! - `save`: the form sent without Ajax, as both frameworks send it by default, and the page the redirect after it
//!   leads to, which says that the customer was saved.
//! - `refused`: the same with an email and a number the validation refuses, and the page that shows both messages.
//! - `button`: an Ajax click that updates one label.
//! - `fifty`: a visit to `/fifty`, 50 rows, a page without events.
//! - `journey`: those, one after another, as a user goes: the table, a search, two pages, a sort, a customer's form, a
//!   refused and a taken save, the page with the button, a click on it, and the 50 rows. Each step is a request measured.
//!
//! The pages that a user leaves are not asked for again.

use std::collections::HashMap;
use std::time::Instant;

use regex::Regex;
use reqwest::StatusCode;
use serde_json::Value;

use crate::{Result, Target, User, links, meta};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    Table,
    Page,
    Sort,
    Search,
    Edit,
    Save,
    Refused,
    Button,
    Fifty,
    Journey,
}

impl Flow {
    pub const ALL: [Self; 10] = [
        Self::Table,
        Self::Page,
        Self::Sort,
        Self::Search,
        Self::Edit,
        Self::Save,
        Self::Refused,
        Self::Button,
        Self::Fifty,
        Self::Journey,
    ];

    pub fn name(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    /// Whether the first request of the flow answers with a redirect, whose time alone is told too.
    pub fn redirects(self) -> bool {
        matches!(self, Self::Table | Self::Edit | Self::Save | Self::Refused)
    }
}

/// What a user does on the journey, in order.
#[derive(Clone, Copy)]
enum Step {
    Table,
    Search,
    Next,
    SortByName,
    Edit,
    Refused,
    Save,
    ButtonPage,
    Click,
    Fifty,
}

const JOURNEY: [Step; 11] = [
    Step::Table,
    Step::Search,
    Step::Next,
    Step::Next,
    Step::SortByName,
    Step::Edit,
    Step::Refused,
    Step::Save,
    Step::ButtonPage,
    Step::Click,
    Step::Fifty,
];

/// How many customers there are.
const CUSTOMERS: u64 = 10_000;

/// Where a user is on the showcase's pages.
#[derive(Default)]
pub struct Visit {
    /// How many times this flow ran.
    count: usize,
    customer: u64,
    /// Bails: the form's fields besides its own, from the page. Wicket: none, as its URL says it all.
    action: String,
    /// The Ajax URL of each component, by its path; Bails' links are in the user's.
    urls: HashMap<String, String>,
    clicks: u32,
}

/// The paths of the table's parts, on each side.
struct Paths {
    next: &'static str,
    first: &'static str,
    name: &'static str,
    city: &'static str,
}

const BAILS: Paths = Paths {
    next: "customers:top:navigation:next",
    first: "customers:top:navigation:first",
    name: "customers:top:headers:name",
    city: "customers:top:headers:city",
};

const WICKET: Paths = Paths {
    next: "customers-topToolbars-toolbars-1-span-navigator-next",
    first: "customers-topToolbars-toolbars-1-span-navigator-first",
    name: "header 0",
    city: "header 1",
};

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

/// The URLs of Wicket's Ajax calls that a page or an answer binds, by their components' paths:
/// `./customers?0-1.2-<path>`. The headers' links go by their order, `header 0` and `header 1`, as each render numbers
/// their components anew.
fn wicket_urls(text: &str, into: &mut HashMap<String, String>) {
    let calls = Regex::new(r#""u":"\./([^"]*?\?\d+-\d+\.\d+-([^"&]+))[^"]*""#).expect("the pattern compiles");
    let mut headers = 0;
    for call in calls.captures_iter(text) {
        // The first page of a session has its id in the URLs, until the cookie came back.
        let url = match (call[1].find(';'), call[1].find('?')) {
            (Some(from), Some(to)) if from < to => format!("{}{}", &call[1][..from], &call[1][to..]),
            _ => call[1].to_owned(),
        };
        let path = if call[2].ends_with("-orderByLink") {
            headers += 1;
            format!("header {}", headers - 1)
        } else {
            call[2].to_owned()
        };
        into.insert(path, url);
    }
}

impl User {
    fn paths(&self) -> &'static Paths {
        match self.target {
            Target::Bails => &BAILS,
            Target::Wicket => &WICKET,
        }
    }

    fn random(&mut self, below: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 33) % below
    }

    /// Follows a redirect to a page of the same server, if there is one.
    async fn follow(&mut self, from: &str, answer: (StatusCode, String, Option<String>)) -> Result<String> {
        let (mut status, mut body, location) = answer;
        if status.is_redirection() {
            let location = location.ok_or("a redirect without a location")?;
            let url = reqwest::Url::parse(from)
                .and_then(|from| from.join(&location))
                .map_err(|e| format!("{location}: {e}"))?;
            (status, body, _) = self.get(url.as_str()).await?;
        }
        if status != StatusCode::OK {
            return Err(format!("{from} answered {status}"));
        }
        Ok(body)
    }

    /// A fresh visit to `path`, whose page must hold `expected`.
    async fn visit(&mut self, path: &str, expected: &str) -> Result<()> {
        let url = format!("{}{path}", self.base());
        let start = Instant::now();
        let answer = self.get(&url).await?;
        self.first_requests.push(start.elapsed().as_secs_f64() * 1e6);
        let page = self.follow(&url, answer).await?;
        if !page.contains(expected) {
            return Err(format!("{path} does not show `{expected}`"));
        }
        self.arrive(&page)
    }

    /// Reads what the events of a whole page need.
    fn arrive(&mut self, page: &str) -> Result<()> {
        self.visit.urls.clear();
        match self.target {
            Target::Bails => {
                // A page without events has no tokens.
                let Some(state) = meta(page, "bails-state") else {
                    return Ok(());
                };
                self.state = state.to_owned();
                self.token = meta(page, "bails-token")
                    .ok_or("the page has no request token")?
                    .to_owned();
                self.links = links(page);
            }
            Target::Wicket => wicket_urls(page, &mut self.visit.urls),
        }
        if let Some(action) = between(page, " action=\"", "\"") {
            self.visit.action = action.replace("&amp;", "&");
        }
        Ok(())
    }

    /// Sends an event by Ajax, a click or the submit of `fields`, and checks that its answer holds `expected`.
    async fn ajax(&mut self, path: &str, fields: Option<&str>, expected: &str) -> Result<()> {
        self.sequence += 1;
        let base = self.base();
        let (url, request) = match self.target {
            Target::Bails => {
                let url = match fields {
                    Some(_) => format!("{base}{}", self.visit.action),
                    None => {
                        let link = self.links.get(path);
                        format!(
                            "{base}{}",
                            link.ok_or_else(|| format!("the page has no link to `{path}`"))?
                        )
                    }
                };
                let mut body = format!("bails-state={}&bails-token={}", self.state, self.token);
                if let Some(fields) = fields {
                    body.push('&');
                    body.push_str(fields);
                }
                let request = self.client.post(&url).header("Bails-Ajax", "1").body(body);
                (url, request)
            }
            Target::Wicket => {
                let call = self.visit.urls.get(path);
                let call = call.ok_or_else(|| format!("the page has no call to `{path}`"))?;
                let page = call.split_once('-').map_or("", |(page, _)| page).to_owned();
                let url = format!("{base}/{call}");
                let request = match fields {
                    Some(fields) => self.client.post(&url).body(fields.to_owned()),
                    None => self.client.get(format!("{url}&_={}", self.sequence)),
                };
                let request = request
                    .header("Wicket-Ajax", "true")
                    .header("Wicket-Ajax-BaseURL", page)
                    .header("X-Requested-With", "XMLHttpRequest");
                (url, request)
            }
        };
        let response = request
            .headers(self.headers())
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        self.keep_cookie(&response);
        let status = response.status();
        let answer = response.bytes().await.map_err(|e| format!("{url}: {e}"))?;
        let answer = String::from_utf8_lossy(&answer);
        let shown = |html: &str| match html.contains(expected) {
            true => Ok(()),
            false => Err(format!(
                "the answer to `{path}` does not show `{expected}`: {html:.400}"
            )),
        };
        if status != StatusCode::OK {
            return Err(format!("`{path}` answered {status}: {answer:.400}"));
        }
        match self.target {
            Target::Bails => {
                let answer: Value = serde_json::from_str(&answer).map_err(|e| format!("not JSON: {e}"))?;
                let mut html = String::new();
                for update in answer["updates"].as_array().ok_or("the answer updates nothing")? {
                    for value in update.as_object().into_iter().flat_map(|update| update.values()) {
                        html.push_str(value.as_str().unwrap_or_default());
                    }
                }
                shown(&html)?;
                for (path, url) in links(&html) {
                    self.links.insert(path, url);
                }
                self.state = answer["state"].as_str().ok_or("the answer has no state")?.to_owned();
            }
            Target::Wicket => {
                shown(&answer)?;
                wicket_urls(&answer, &mut self.visit.urls);
            }
        }
        Ok(())
    }

    /// Sends the customer's form without Ajax, and follows the redirect to the page that must show each of `expected`.
    async fn submit(&mut self, email: &str, credit: u64, expected: &[&str]) -> Result<()> {
        let base = self.base();
        let id = self.visit.customer;
        let name = format!("Customer+{:05}", id * 7919 % 10_007);
        let place = id * 7 % 10;
        let (url, body) = match self.target {
            Target::Bails => {
                let city = [
                    "Panama",
                    "Colon",
                    "David",
                    "Santiago",
                    "Chitre",
                    "Las+Tablas",
                    "Penonome",
                    "Aguadulce",
                    "Boquete",
                    "Bocas",
                ][place as usize];
                let body = format!(
                    "bails-state={}&bails-token={}&name={name}&email={email}&city={city}&credit={credit}&save=",
                    self.state, self.token
                );
                (format!("{base}{}", self.visit.action), body)
            }
            Target::Wicket => {
                // The action is relative to `/customer/<id>`.
                let action = self.visit.action.trim_start_matches("./");
                let action = action.split_once('/').map_or(action, |(_, rest)| rest);
                let body = format!("p%3A%3Aname={name}&email={email}&city={place}&credit={credit}&save=");
                (format!("{base}/customer/{action}"), body)
            }
        };
        let start = Instant::now();
        let response = self
            .client
            .post(&url)
            .headers(self.headers())
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| format!("POST {url}: {e}"))?;
        self.keep_cookie(&response);
        let status = response.status();
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let answer = response.text().await.map_err(|e| format!("POST {url}: {e}"))?;
        self.first_requests.push(start.elapsed().as_secs_f64() * 1e6);
        if !status.is_redirection() {
            return Err(format!("POST {url} answered {status}: {answer:.400}"));
        }
        let page = self.follow(&url, (status, answer, location)).await?;
        for text in expected {
            if !page.contains(text) {
                return Err(format!("the page after the form does not show `{text}`: {page}"));
            }
        }
        self.arrive(&page)
    }

    async fn open_table(&mut self) -> Result<()> {
        self.visit("/customers", "Showing 1 to 20 of 10000").await
    }

    async fn open_customer(&mut self) -> Result<()> {
        self.visit.customer = 1 + self.random(CUSTOMERS);
        let id = self.visit.customer;
        self.visit(
            &format!("/customer/{id}"),
            &format!("Customer {:05}", id * 7919 % 10_007),
        )
        .await
    }

    async fn open_button(&mut self) -> Result<()> {
        self.visit.clicks = 0;
        self.visit("/button", ">0<").await
    }

    async fn open_fifty(&mut self) -> Result<()> {
        self.visit("/fifty", "customer50@example.com").await
    }

    async fn search(&mut self) -> Result<()> {
        // Three digits that are in some name for sure, as they end one.
        let id = 1 + self.random(CUSTOMERS);
        let digits = id * 7919 % 10_007 % 1000;
        let path = "search-find";
        self.ajax(path, Some(&format!("text={digits:03}&find=1")), &format!("{digits:03}"))
            .await
    }

    async fn click_button(&mut self) -> Result<()> {
        self.visit.clicks += 1;
        let expected = format!(">{}<", self.visit.clicks);
        self.ajax("click", None, &expected).await
    }

    async fn save(&mut self) -> Result<()> {
        let id = self.visit.customer;
        let credit = self.random(5000);
        self.submit(&format!("customer{id}%40example.com"), credit, &["was saved."])
            .await
    }

    async fn refused(&mut self) -> Result<()> {
        let messages: &[&str] = match self.target {
            Target::Bails => &["bails-invalid", "email address", "and 10000"],
            Target::Wicket => &["feedbackPanelERROR", "email address", "and 10000"],
        };
        self.submit("nobody", 99_999, messages).await
    }

    /// Opens the page `flow` starts from.
    pub async fn prepare_flow(&mut self, flow: Flow) -> Result<()> {
        self.visit.count = 0;
        match flow {
            Flow::Page | Flow::Sort | Flow::Search => self.open_table().await,
            Flow::Save | Flow::Refused => self.open_customer().await,
            Flow::Button => self.open_button().await,
            Flow::Table | Flow::Edit | Flow::Fifty | Flow::Journey => Ok(()),
        }
    }

    pub async fn once_flow(&mut self, flow: Flow) -> Result<()> {
        let count = self.visit.count;
        self.visit.count += 1;
        let paths = self.paths();
        match flow {
            Flow::Table => self.open_table().await,
            Flow::Page if count % 10 == 9 => self.ajax(paths.first, None, "Showing 1 to 20 of").await,
            Flow::Page => {
                let from = (count % 10 + 1) * 20 + 1;
                self.ajax(paths.next, None, &format!("Showing {from} to")).await
            }
            Flow::Sort => {
                let path = if count % 4 < 2 { paths.name } else { paths.city };
                self.ajax(path, None, "Showing 1 to 20 of").await
            }
            Flow::Search => self.search().await,
            Flow::Edit => self.open_customer().await,
            Flow::Save => self.save().await,
            Flow::Refused => self.refused().await,
            Flow::Button => self.click_button().await,
            Flow::Fifty => self.open_fifty().await,
            Flow::Journey => match JOURNEY[count % JOURNEY.len()] {
                Step::Table => self.open_table().await,
                // Three digits of the five, so some 100 customers, and the pages after the first are there.
                Step::Search => {
                    let digits = self.random(100);
                    let fields = format!("text=Customer+0{digits:02}&find=1");
                    self.ajax("search-find", Some(&fields), &format!("Customer 0{digits:02}"))
                        .await
                }
                Step::Next => self.ajax(paths.next, None, "Showing ").await,
                Step::SortByName => self.ajax(paths.name, None, "Showing 1 to 20").await,
                Step::Edit => self.open_customer().await,
                Step::Refused => self.refused().await,
                Step::Save => self.save().await,
                Step::ButtonPage => self.open_button().await,
                Step::Click => self.click_button().await,
                Step::Fifty => self.open_fifty().await,
            },
        }
    }

    /// A session with three pages, each after one event: the table, a customer's form and the button's.
    pub async fn three_pages(&mut self) -> Result<()> {
        for flow in [Flow::Page, Flow::Save, Flow::Button] {
            self.prepare_flow(flow).await?;
            self.once_flow(flow).await?;
        }
        Ok(())
    }
}

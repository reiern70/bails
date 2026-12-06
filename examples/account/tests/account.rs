//! The account's tabs, driven with the tester (#8): the page opens at its first tab, or at the one its URL names; a tab
//! chosen by Ajax brings its panel, takes the one left out of the page and goes into the URL; the plan upgraded in its
//! tab shows in the invoices' tab when it is chosen; and the tabs' links work without the client.

use account::{AccountPage, Tab, texts};
use bails::Mode;
use bails_test::{StatusCode, Tester};
use http::header::ACCEPT_LANGUAGE;

async fn account(tab: Option<&str>) -> Tester {
    let mut tester = Tester::new(account::app(Mode::Development));
    tester
        .start::<AccountPage>(Tab {
            tab: tab.map(str::to_owned),
        })
        .await;
    tester.assert_status(StatusCode::OK);
    tester
}

/// The tab chosen on the current page, as the tabs' options say.
fn chosen(tester: &Tester) -> String {
    let options = tester
        .element("tabs")
        .and_then(|tabs| tabs.attribute("data-antilia-options").map(str::to_owned))
        .expect("the tabs have their options");
    let start = options
        .find("\"selected\":\"")
        .expect("the options name the tab chosen")
        + "\"selected\":\"".len();
    options[start..start + options[start..].find('"').unwrap()].to_owned()
}

#[tokio::test]
async fn the_page_opens_at_its_first_tab_with_its_panel_alone() {
    let tester = account(None).await;

    assert_eq!(chosen(&tester), "profile");
    tester
        .assert_text("tabs:profile:name", "Ada Lovelace")
        .assert_contains("<span class=\"antilia-tab-title\">Invoices</span>");
    assert!(
        tester.element("tabs:plan:current").is_none(),
        "the plan's panel waits until it is chosen"
    );
    assert!(tester.element("tabs:plan").unwrap().attribute("data-load").is_some());
}

#[tokio::test]
async fn a_tab_chosen_brings_its_panel_and_goes_into_the_url() {
    let mut tester = account(None).await;

    tester
        .fire_with("tabs", "select", &[("tab", "plan"), ("from", "profile")])
        .await;

    tester
        .assert_updated("tabs:plan")
        .assert_updated("tabs:profile")
        .assert_text("tabs:plan:current", "Free");
    assert!(
        tester.element("tabs:profile:name").is_none(),
        "the panel left is out of the page"
    );
    assert!(tester.url().starts_with("/?tab=plan&"), "{}", tester.url());

    tester.reload().await;

    assert_eq!(chosen(&tester), "plan");
    tester.assert_text("tabs:plan:current", "Free");
}

#[tokio::test]
async fn the_plan_upgraded_shows_in_the_invoices_tab() {
    let mut tester = account(Some("plan")).await;

    tester.click("tabs:plan:upgrade").await;

    tester
        .assert_updated("tabs:plan")
        .assert_text("tabs:plan:current", "Pro")
        .assert_invisible("tabs:plan:upgrade");

    tester
        .fire_with("tabs", "select", &[("tab", "invoices"), ("from", "plan")])
        .await;

    tester
        .assert_updated("tabs:invoices")
        .assert_invisible("tabs:invoices:none")
        .assert_text("tabs:invoices:rows:0:what", "Pro")
        .assert_text("tabs:invoices:rows:0:amount", "12.00");
}

#[tokio::test]
async fn the_tabs_links_open_the_page_at_their_tab_without_javascript() {
    let mut tester = account(None).await;
    tester.set_javascript(false);

    tester.get("/?tab=invoices").await;

    assert_eq!(chosen(&tester), "invoices");
    tester.assert_text("tabs:invoices:none", "No invoices yet.");
    assert!(tester.element("tabs:profile:name").is_none());
}

// The wizard in the team's tab.

/// The step the invitation's wizard shows.
fn step(tester: &Tester) -> String {
    for key in ["person", "access", "note", "confirm"] {
        if tester.element(&format!("tabs:team:invite:form:body:{key}")).is_some() {
            return key.to_owned();
        }
    }
    panic!("the wizard shows no step");
}

#[tokio::test]
async fn the_wizard_invites_someone_step_by_step() {
    let mut tester = account(Some("team")).await;
    const FORM: &str = "tabs:team:invite:form";
    const FEEDBACK: &str = "tabs:team:invite:form:feedback";
    assert_eq!(step(&tester), "person");
    tester
        .assert_text("tabs:team:alone", "Nobody is invited yet.")
        .assert_text("tabs:team:invite:form:title", "Who to invite");

    // Nothing typed: the step's fields refuse it, the other steps are not checked.
    tester.form(FORM).submit_with("next").await;
    tester.assert_feedback(FEEDBACK, &["The name is required.", "The email is required."]);

    // An email that is none: the step's own check refuses it.
    tester
        .form(FORM)
        .fill("body:person:name", "Grace Hopper")
        .fill("body:person:email", "grace")
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "person");
    tester
        .assert_feedback(FEEDBACK, &["grace is not an email address."])
        .assert_value("tabs:team:invite:form:body:person:email", "grace");

    tester
        .form(FORM)
        .fill("body:person:email", "grace@example.com")
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "access");
    tester.assert_focus("tabs:team:invite:form:title");

    // A note asked for shows its step, which Previous leaves without checking, keeping what was typed.
    tester
        .form(FORM)
        .check("body:access:noted", true)
        .submit_with("next")
        .await;
    assert_eq!(step(&tester), "note");
    tester
        .form(FORM)
        .fill("body:note:message", "Welcome aboard")
        .submit_with("previous")
        .await;
    assert_eq!(step(&tester), "access");
    tester.form(FORM).submit_with("next").await;
    tester.assert_value("tabs:team:invite:form:body:note:message", "Welcome aboard");
    tester.form(FORM).submit_with("next").await;

    assert_eq!(step(&tester), "confirm");
    tester
        .assert_text(
            "tabs:team:invite:form:body:confirm:summary",
            "Grace Hopper <grace@example.com>",
        )
        .assert_text("tabs:team:invite:form:body:confirm:as-member", "as a member")
        .assert_invisible("tabs:team:invite:form:body:confirm:as-admin");

    tester.form(FORM).submit_with("finish").await;

    tester
        .assert_updated("tabs:team")
        .assert_invisible("tabs:team:alone")
        .assert_text("tabs:team:members:0:who", "Grace Hopper")
        .assert_text("tabs:team:members:0:role", "member")
        .assert_invisible("tabs:team:members:0:role:admin");
    assert_eq!(step(&tester), "person", "the wizard starts again");
    tester.assert_value("tabs:team:invite:form:body:person:name", "");

    // The same name again: the step refuses it.
    tester
        .form(FORM)
        .fill("body:person:name", "Grace Hopper")
        .fill("body:person:email", "grace@example.com")
        .submit_with("next")
        .await;
    tester.assert_feedback(FEEDBACK, &["The name is in the team already."]);
}

#[tokio::test]
async fn the_account_speaks_english_spanish_french_and_german() {
    for (language, title, invoices, who, required, not_email) in [
        (
            "en",
            "Account",
            "Invoices",
            "Who to invite",
            ["The name is required.", "The email is required."],
            "grace is not an email address.",
        ),
        (
            "es",
            "Cuenta",
            "Facturas",
            "A quién invitar",
            ["Escriba el nombre.", "Escriba el correo electrónico."],
            "grace no es una dirección de correo electrónico.",
        ),
        (
            "fr",
            "Compte",
            "Factures",
            "Qui inviter",
            ["Saisissez le nom.", "Saisissez l’adresse e-mail."],
            "grace n’est pas une adresse e-mail.",
        ),
        (
            "de",
            "Konto",
            "Rechnungen",
            "Wen einladen",
            [
                "Bitte geben Sie den Namen ein.",
                "Bitte geben Sie die E-Mail-Adresse ein.",
            ],
            "grace ist keine E-Mail-Adresse.",
        ),
    ] {
        const FORM: &str = "tabs:team:invite:form";
        const FEEDBACK: &str = "tabs:team:invite:form:feedback";
        let mut tester = Tester::new(account::app(Mode::Development));
        tester.set_header(ACCEPT_LANGUAGE, language);
        tester
            .start::<AccountPage>(Tab {
                tab: Some("team".into()),
            })
            .await;

        tester
            .assert_contains(&format!("<html lang=\"{language}\" "))
            .assert_contains(&format!("<title>{title}</title>"))
            .assert_contains(&format!("<span class=\"antilia-tab-title\">{invoices}</span>"))
            .assert_text("tabs:team:invite:form:title", who);

        tester.form(FORM).submit_with("next").await;
        tester.assert_feedback(FEEDBACK, &required);
        tester
            .form(FORM)
            .fill("body:person:name", "Grace Hopper")
            .fill("body:person:email", "grace")
            .submit_with("next")
            .await;
        tester.assert_feedback(FEEDBACK, &[not_email]);
    }
}

#[test]
fn every_language_has_every_text() {
    texts().check().unwrap();
}

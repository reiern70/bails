//! The application behind Rocket's fairings: a fairing sees its answers.

use std::sync::{Arc, Mutex};

use rocket::fairing::AdHoc;

use crate::browser::{Browser, mounted, serve};
use crate::pages::app;

#[tokio::test]
async fn fairings_see_the_application_s_answers() {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&statuses);
    let rocket = mounted(app("")).attach(AdHoc::on_response("statuses", move |_, response| {
        seen.lock().unwrap().push(response.status().code);
        Box::pin(async {})
    }));
    let (address, server) = serve(rocket).await;
    let mut browser = Browser::new(address).await;

    browser.get("/counter").await;
    browser.get("/nowhere").await;

    assert_eq!(*statuses.lock().unwrap(), [200, 404]);
    server.stop().await;
}

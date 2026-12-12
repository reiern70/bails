//! The application behind actix-web's middleware: middleware sees its answers, and compression compresses them.

use std::io::Read;
use std::sync::{Arc, Mutex};

use actix_web::dev::Service;
use actix_web::middleware::Compress;
use bytes::Bytes;
use flate2::read::GzDecoder;
use http::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use http::{Request, StatusCode};

use crate::browser::{Browser, serve};
use crate::pages::app;

#[actix_web::test]
async fn middleware_sees_the_application_s_answers() {
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&statuses);
    let bails = app("");
    let (address, server) = serve!(move || {
        let seen = Arc::clone(&seen);
        actix_web::App::new()
            .wrap_fn(move |request, service| {
                let seen = Arc::clone(&seen);
                let answer = service.call(request);
                async move {
                    let response = answer.await?;
                    seen.lock().unwrap().push(response.status().as_u16());
                    Ok(response)
                }
            })
            .default_service(bails_actix::service(bails.clone()))
    });
    let mut browser = Browser::new(address).await;

    browser.get("/counter").await;
    browser.get("/nowhere").await;

    assert_eq!(*statuses.lock().unwrap(), [200, 404]);
    server.stop(false).await;
}

#[actix_web::test]
async fn pages_are_compressed_for_the_browsers_that_take_it() {
    let bails = app("");
    let (address, server) = serve!(move || {
        actix_web::App::new()
            .wrap(Compress::default())
            .default_service(bails_actix::service(bails.clone()))
    });
    let mut browser = Browser::new(address).await;

    let plain = browser.get("/counter").await;
    assert_eq!(plain.status, StatusCode::OK);
    assert!(!plain.headers.contains_key(CONTENT_ENCODING));
    assert!(plain.text().contains(">0</span>"), "{}", plain.text());

    let page = browser
        .send(Request::get("/counter").header(ACCEPT_ENCODING, "gzip"), Bytes::new())
        .await;
    assert_eq!(page.headers[CONTENT_ENCODING], "gzip");
    let mut html = String::new();
    GzDecoder::new(&page.body[..]).read_to_string(&mut html).unwrap();
    assert!(html.contains(">0</span>"), "{html}");
    server.stop(false).await;
}

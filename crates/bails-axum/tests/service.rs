//! Checks at compile time that a Bails application fits Axum's router as a service.

use axum::Router;
use bails::App;

fn as_fallback(app: App) -> Router {
    Router::new().fallback_service(app)
}

fn nested(app: App) -> Router {
    Router::new().nest_service("/app", app)
}

#[test]
fn an_app_is_an_axum_service() {
    // Compiling these is the test; building an App is not written yet (#6).
    let _: [fn(App) -> Router; 2] = [as_fallback, nested];
}

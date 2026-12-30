//! The code of the guide's pages in `docs/`, compiled and run as doc tests (#37), which `build.rs` takes out of them. The
//! templates the pages show are next to this file; `tests/templates.rs` checks that they are the same.

/// `docs/converting-an-application.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/converting-an-application.md"))]
pub mod converting_an_application {}

/// `docs/crud.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/crud.md"))]
pub mod crud {}

/// `docs/deploying.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/deploying.md"))]
pub mod deploying {}

/// `docs/forms.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/forms.md"))]
pub mod forms {}

/// `docs/migrating-from-wicket.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/migrating-from-wicket.md"))]
pub mod migrating_from_wicket {}

/// `docs/reusing-components.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/reusing-components.md"))]
pub mod reusing_components {}

/// `docs/signing-in.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/signing-in.md"))]
pub mod signing_in {}

/// `docs/tutorial.md`.
#[cfg(doctest)]
#[doc = include_str!(concat!(env!("OUT_DIR"), "/tutorial.md"))]
pub mod tutorial {}

//! The Salvo adapter (#681), on the contract tests of the Axum adapter (#7): a Bails application as the router of
//! every path, after the site's own routes, and under a base path (#199), behind a hoop, on a real socket; its events
//! on tasks of their own (#176); the sweep of its sessions (#181); in development mode, its answers only to the
//! machines near it (#272); its uploads (#178); its server push (#13) and its WebSockets (#14).

mod browser;
mod detached;
mod development;
mod middleware;
mod pages;
mod push;
mod router;
mod socket;
mod sweep;
mod uploads;
mod websocket;

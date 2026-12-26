//! The Rocket adapter (#682), on the contract tests of the Axum adapter (#7): a Bails application mounted at the root,
//! below a prefix and under a base path (#199), behind fairings, and on a real socket; its events on tasks of their
//! own (#176); the sweep of its sessions (#181); in development mode, its answers only to the machines near it (#272);
//! its uploads (#178); its forms whose bodies stop coming (#1670); its server push (#13) and its WebSockets (#14); and
//! the client's address behind a proxy.

mod browser;
mod detached;
mod development;
mod fairings;
mod idle;
mod pages;
mod proxy;
mod push;
mod router;
mod socket;
mod sweep;
mod uploads;
mod websocket;

//! The Axum adapter (#7): a Bails application as a router's fallback and below a prefix, behind tower middleware, and
//! on a real socket; its events on tasks of their own (#176); and the sweep of its sessions (#181).

mod browser;
mod detached;
mod middleware;
mod pages;
mod push;
mod router;
mod socket;
mod sweep;
mod websocket;

//! The Axum adapter (#7): a Bails application as a router's fallback and below a prefix, behind tower middleware, and
//! on a real socket; its events on tasks of their own (#176); the sweep of its sessions (#181); and in development
//! mode, its answers only to the machines near it (#272).

mod browser;
mod detached;
mod development;
mod middleware;
mod pages;
mod push;
mod router;
mod socket;
mod sweep;
mod websocket;

//! The Axum adapter (#7): a Bails application as a router's fallback, below a prefix and under a base path (#199),
//! behind tower middleware, and on a real socket; its events on tasks of their own (#176); the sweep of its sessions
//! (#181); in development mode, its answers only to the machines near it (#272); and the uploads it refuses without
//! asking for their bodies (#178); and the session its other routes read (#1392).

mod browser;
mod detached;
mod development;
mod middleware;
mod pages;
mod push;
mod router;
mod session;
mod socket;
mod sweep;
mod uploads;
mod websocket;

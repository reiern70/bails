//! The Axum adapter (#7): a Bails application as a router's fallback and below a prefix, behind tower middleware, and
//! on a real socket.

mod browser;
mod middleware;
mod pages;
mod push;
mod router;
mod socket;
mod websocket;

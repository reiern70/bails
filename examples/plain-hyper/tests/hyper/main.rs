//! A Bails application served by Hyper itself (#678), on a real socket: its pages and their events, on tasks of their
//! own (#176); what it pushes, over server-sent events (#13) and WebSockets (#14); the peer it reads in development
//! mode (#272); the sweep of its sessions (#181); and the uploads it refuses without asking for their bodies (#178).
//! The contract `bails-axum`'s tests check, without Axum.

mod browser;
mod detached;
mod development;
mod pages;
mod push;
mod socket;
mod sweep;
mod uploads;
mod websocket;

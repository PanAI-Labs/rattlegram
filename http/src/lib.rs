//! A small HTTP/1.1 client for rattlegram.
//!
//! Rattle has no TLS, so this speaks plain HTTP to a local Telegram Bot API server
//! (`telegram-bot-api`), which does TLS to Telegram itself.
//!
//! - `request` writes a request head and body.
//! - `response` parses a response: status line, headers, and a body framed by
//!   `Content-Length`, `Transfer-Encoding: chunked`, or the end of the connection.
//! - `connection` sends requests and reads responses over any `Read + Write` stream,
//!   which is how the tests drive it without sockets.
//! - `client` keeps one keep-alive `TcpStream` to a host and reconnects when it has to.
//!
//! Every read is bounded by `Limits`, so a hostile or broken server cannot make the client
//! buffer without end. The crate is in Rattle's Rust dialect for now; milestone 6 proves the
//! response parser `#[total]`.

mod client;
mod connection;
mod error;
mod request;
mod response;
mod text;

pub use client::Client;
pub use connection::Connection;
pub use error::Error;
pub use request::{write_request, Request};
pub use response::{read_response, Limits, Response};

#[cfg(test)]
mod tests;

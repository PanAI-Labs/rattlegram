//! The Bot API client: a `Bot` that calls Bot API methods over the `http` crate and decodes
//! their JSON with the `json` crate.
//!
//! It talks plain HTTP to a local `telegram-bot-api` server (by default `127.0.0.1:8081`),
//! which does TLS to Telegram itself. Every call is a `POST /bot<token>/<method>` with a JSON
//! body, and every answer is Telegram's envelope: `{"ok": true, "result": ...}` or
//! `{"ok": false, "error_code": ..., "description": ...}`.
//!
//! In Rattle's Rust dialect for now, like `json` and `http`.

mod bot;
mod error;
mod types;

pub use bot::{Bot, DEFAULT_PORT};
pub use error::{ApiError, Error};
pub use types::User;

#[cfg(test)]
mod tests;

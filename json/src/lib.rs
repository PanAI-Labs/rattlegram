//! JSON for rattlegram: a value tree, a parser and a serializer.
//!
//! The parser follows RFC 8259. It works on bytes, keeps objects in the order their keys
//! appear, and refuses input that nests deeper than `MAX_DEPTH`, so that hostile input
//! cannot overflow the stack. Integers that fit an `i64` stay exact, which matters for
//! Telegram's 52-bit chat and user ids; anything else becomes an `f64`.
//!
//! The crate is written in Rattle's Rust dialect for now: overflows and bad indices panic
//! instead of needing proofs. Milestone 6 moves the parser to plain Rattle with `#[total]`.

mod parse;
mod serialize;
mod value;

pub use parse::{parse, parse_bytes, Error, ErrorKind, MAX_DEPTH};
pub use serialize::{to_string, write_escaped, write_value};
pub use value::{Number, Object, Value};

#[cfg(test)]
mod tests;

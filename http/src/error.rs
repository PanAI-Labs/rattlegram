use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    /// The socket failed.
    Io(io::Error),
    /// The peer closed the connection before sending any byte of a response. On a reused
    /// keep-alive connection this usually means the server dropped it while it was idle.
    ClosedBeforeResponse,
    /// The peer closed the connection in the middle of a response.
    ConnectionClosed,
    /// The response breaks HTTP/1.1's syntax. The text says where.
    Malformed(&'static str),
    /// A line, the headers or the body passed a `Limits` bound. The text says which.
    TooLarge(&'static str),
    /// The request can't be written as asked, such as a header value with a line break.
    InvalidRequest(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {}", e),
            Error::ClosedBeforeResponse => write!(f, "connection closed before any response"),
            Error::ConnectionClosed => write!(f, "connection closed before the response ended"),
            Error::Malformed(what) => write!(f, "malformed response: {}", what),
            Error::TooLarge(what) => write!(f, "response too large: {}", what),
            Error::InvalidRequest(what) => write!(f, "invalid request: {}", what),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

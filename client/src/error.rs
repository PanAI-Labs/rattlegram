use std::fmt;

/// An error that the Bot API itself reported, from `{"ok": false, ...}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    /// Telegram's code, which follows HTTP: 400 for a bad request, 401 for a bad token,
    /// 403 when the bot was blocked, 429 when it is sending too fast.
    pub error_code: i64,
    pub description: String,
    /// On a 429, how many seconds to wait before trying again.
    pub retry_after: Option<i64>,
    /// When a group became a supergroup, the supergroup's new id.
    pub migrate_to_chat_id: Option<i64>,
}

#[derive(Debug)]
pub enum Error {
    /// The request never got a whole HTTP response.
    Http(http::Error),
    /// The response body is not JSON.
    Json(json::Error),
    /// The response is JSON but not a Bot API envelope, or `result` has the wrong shape.
    /// The text says what was wrong.
    BadResponse(&'static str),
    /// The Bot API answered with `ok: false`.
    Api(ApiError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "Bot API sent {}", e),
            Error::BadResponse(what) => write!(f, "unexpected Bot API response: {}", what),
            Error::Api(e) => write!(f, "Bot API error {}: {}", e.error_code, e.description),
        }
    }
}

impl std::error::Error for Error {}

impl From<http::Error> for Error {
    fn from(e: http::Error) -> Error {
        Error::Http(e)
    }
}

impl From<json::Error> for Error {
    fn from(e: json::Error) -> Error {
        Error::Json(e)
    }
}

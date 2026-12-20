use std::time::Duration;

use json::{Object, Value};

use crate::error::{ApiError, Error};
use crate::types::{optional_i64, optional_string, User};

/// The port that `telegram-bot-api` listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 8081;

/// A bot: its token and an HTTP connection to a Bot API server.
pub struct Bot {
    token: String,
    http: http::Client,
}

impl Bot {
    /// A bot that talks to a local Bot API server at `127.0.0.1:8081`.
    ///
    /// Panics if the token has a character that no Bot API token has; see `with_server`.
    pub fn new(token: &str) -> Bot {
        match Bot::with_server(token, "127.0.0.1", DEFAULT_PORT) {
            Some(bot) => bot,
            None => panic!("a Bot API token has only letters, digits, ':', '_' and '-'"),
        }
    }

    /// A bot that talks to the Bot API server at `host:port`. `None` if the token has a
    /// character other than an ASCII letter, a digit, `:`, `_` or `-`, since it goes into
    /// the request path.
    pub fn with_server(token: &str, host: &str, port: u16) -> Option<Bot> {
        if !valid_token(token) {
            return None;
        }
        Some(Bot { token: token.to_string(), http: http::Client::new(host, port) })
    }

    /// The longest a single read or write on the socket may block, or `None` to wait forever.
    /// For long polling, pick more than the `getUpdates` timeout.
    pub fn set_timeout(&mut self, timeout: Option<Duration>) {
        self.http.set_timeout(timeout);
    }

    /// The bot's numeric id, which is the part of the token before the colon.
    pub fn id(&self) -> Option<i64> {
        let mut digits = self.token.as_str();
        let bytes = self.token.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b':' {
                digits = &self.token[..i];
                break;
            }
            i += 1;
        }
        match digits.parse::<i64>() {
            Ok(n) => Some(n),
            Err(_) => None,
        }
    }

    /// Calls the Bot API method `method` with `params`, and returns its `result`.
    ///
    /// An answer with `ok: false` is `Error::Api`, whatever its HTTP status.
    pub fn call(&mut self, method: &str, params: &Object) -> Result<Value, Error> {
        let mut target = String::from("/bot");
        target.push_str(&self.token);
        target.push('/');
        target.push_str(method);
        let body = json::to_string(&Value::Object(params.clone())).into_bytes();
        let response = self.http.post(&target, "application/json", body)?;
        decode_envelope(response.status, &response.body)
    }

    /// `getMe`: the bot's own user, which is how to check a token.
    /// <https://core.telegram.org/bots/api#getme>
    pub fn get_me(&mut self) -> Result<User, Error> {
        let result = self.call("getMe", &Object::new())?;
        User::from_json(&result)
    }
}

fn valid_token(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    for b in token.as_bytes().iter() {
        let ok = (*b >= b'a' && *b <= b'z')
            || (*b >= b'A' && *b <= b'Z')
            || (*b >= b'0' && *b <= b'9')
            || *b == b':'
            || *b == b'_'
            || *b == b'-';
        if !ok {
            return false;
        }
    }
    true
}

/// Reads Telegram's `{"ok": ..., "result": ...}` envelope from a response body.
pub(crate) fn decode_envelope(status: u16, body: &[u8]) -> Result<Value, Error> {
    let value = match json::parse_bytes(body) {
        Ok(value) => value,
        Err(e) => {
            // A proxy or a stopped server can answer with an HTML error page.
            if status >= 400 {
                return Err(Error::Api(ApiError {
                    error_code: status as i64,
                    description: String::from("HTTP error with a body that is not JSON"),
                    retry_after: None,
                    migrate_to_chat_id: None,
                }));
            }
            return Err(Error::Json(e));
        }
    };
    if value.as_object().is_none() {
        return Err(Error::BadResponse("the answer is not a JSON object"));
    }
    let ok = match value.get("ok") {
        Some(v) => match v.as_bool() {
            Some(b) => b,
            None => return Err(Error::BadResponse("\"ok\" is not a boolean")),
        },
        None => return Err(Error::BadResponse("the answer has no \"ok\"")),
    };
    if ok {
        return match value.get("result") {
            Some(result) => Ok(result.clone()),
            None => Err(Error::BadResponse("\"ok\" is true but there is no \"result\"")),
        };
    }
    let error_code = match optional_i64(&value, "error_code", "\"error_code\" is not an integer")? {
        Some(code) => code,
        None => status as i64,
    };
    let description = match optional_string(&value, "description", "\"description\" is not a string")? {
        Some(text) => text,
        None => String::new(),
    };
    let mut retry_after = None;
    let mut migrate_to_chat_id = None;
    if let Some(parameters) = value.get("parameters") {
        retry_after = optional_i64(parameters, "retry_after", "\"retry_after\" is not an integer")?;
        migrate_to_chat_id =
            optional_i64(parameters, "migrate_to_chat_id", "\"migrate_to_chat_id\" is not an integer")?;
    }
    Err(Error::Api(ApiError { error_code, description, retry_after, migrate_to_chat_id }))
}

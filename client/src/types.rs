//! Bot API types, decoded by hand for now. Milestone 5 generates these from the Bot API spec.

use json::Value;

use crate::error::Error;

/// A Telegram user or bot. <https://core.telegram.org/bots/api#user>
///
/// The fields after `language_code` are only sent in `getMe`'s answer, or only for some users,
/// so they are optional. Fields this version doesn't know are ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    pub id: i64,
    pub is_bot: bool,
    pub first_name: String,
    pub last_name: Option<String>,
    pub username: Option<String>,
    pub language_code: Option<String>,
    pub is_premium: Option<bool>,
    pub added_to_attachment_menu: Option<bool>,
    pub can_join_groups: Option<bool>,
    pub can_read_all_group_messages: Option<bool>,
    pub supports_inline_queries: Option<bool>,
    pub can_connect_to_business: Option<bool>,
    pub has_main_web_app: Option<bool>,
}

impl User {
    pub fn from_json(value: &Value) -> Result<User, Error> {
        if value.as_object().is_none() {
            return Err(Error::BadResponse("User is not an object"));
        }
        Ok(User {
            id: required_i64(value, "id", "User.id is missing or not an integer")?,
            is_bot: required_bool(value, "is_bot", "User.is_bot is missing or not a boolean")?,
            first_name: required_string(value, "first_name", "User.first_name is missing or not a string")?,
            last_name: optional_string(value, "last_name", "User.last_name is not a string")?,
            username: optional_string(value, "username", "User.username is not a string")?,
            language_code: optional_string(value, "language_code", "User.language_code is not a string")?,
            is_premium: optional_bool(value, "is_premium", "User.is_premium is not a boolean")?,
            added_to_attachment_menu: optional_bool(
                value,
                "added_to_attachment_menu",
                "User.added_to_attachment_menu is not a boolean",
            )?,
            can_join_groups: optional_bool(value, "can_join_groups", "User.can_join_groups is not a boolean")?,
            can_read_all_group_messages: optional_bool(
                value,
                "can_read_all_group_messages",
                "User.can_read_all_group_messages is not a boolean",
            )?,
            supports_inline_queries: optional_bool(
                value,
                "supports_inline_queries",
                "User.supports_inline_queries is not a boolean",
            )?,
            can_connect_to_business: optional_bool(
                value,
                "can_connect_to_business",
                "User.can_connect_to_business is not a boolean",
            )?,
            has_main_web_app: optional_bool(value, "has_main_web_app", "User.has_main_web_app is not a boolean")?,
        })
    }
}

// Field readers. A missing field and a `null` both count as absent, as Telegram omits
// empty optional fields and some proxies write them as null.

fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value.get(key) {
        Some(Value::Null) => None,
        other => other,
    }
}

pub(crate) fn required_i64(value: &Value, key: &str, error: &'static str) -> Result<i64, Error> {
    match field(value, key) {
        Some(v) => match v.as_i64() {
            Some(n) => Ok(n),
            None => Err(Error::BadResponse(error)),
        },
        None => Err(Error::BadResponse(error)),
    }
}

pub(crate) fn optional_i64(value: &Value, key: &str, error: &'static str) -> Result<Option<i64>, Error> {
    match field(value, key) {
        Some(v) => match v.as_i64() {
            Some(n) => Ok(Some(n)),
            None => Err(Error::BadResponse(error)),
        },
        None => Ok(None),
    }
}

fn required_bool(value: &Value, key: &str, error: &'static str) -> Result<bool, Error> {
    match field(value, key) {
        Some(v) => match v.as_bool() {
            Some(b) => Ok(b),
            None => Err(Error::BadResponse(error)),
        },
        None => Err(Error::BadResponse(error)),
    }
}

fn optional_bool(value: &Value, key: &str, error: &'static str) -> Result<Option<bool>, Error> {
    match field(value, key) {
        Some(v) => match v.as_bool() {
            Some(b) => Ok(Some(b)),
            None => Err(Error::BadResponse(error)),
        },
        None => Ok(None),
    }
}

fn required_string(value: &Value, key: &str, error: &'static str) -> Result<String, Error> {
    match field(value, key) {
        Some(v) => match v.as_str() {
            Some(s) => Ok(s.to_string()),
            None => Err(Error::BadResponse(error)),
        },
        None => Err(Error::BadResponse(error)),
    }
}

pub(crate) fn optional_string(value: &Value, key: &str, error: &'static str) -> Result<Option<String>, Error> {
    match field(value, key) {
        Some(v) => match v.as_str() {
            Some(s) => Ok(Some(s.to_string())),
            None => Err(Error::BadResponse(error)),
        },
        None => Ok(None),
    }
}

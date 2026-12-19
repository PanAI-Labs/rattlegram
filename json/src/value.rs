/// A JSON number. Integers that fit an `i64` are kept exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    /// The number as an `i64`, if it is an integer. A float with no fraction counts too.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Number::Int(n) => Some(n),
            Number::Float(f) => {
                // 2^63 as an f64; every f64 below it in magnitude with no fraction fits an i64.
                let limit = 9223372036854775808.0;
                if f == f.trunc() && f >= -limit && f < limit {
                    Some(f as i64)
                } else {
                    None
                }
            }
        }
    }

    pub fn as_f64(&self) -> f64 {
        match *self {
            Number::Int(n) => n as f64,
            Number::Float(f) => f,
        }
    }
}

/// A JSON object. Keys keep the order in which they were parsed or inserted.
///
/// Bot API objects have a handful of fields, so a vector of pairs is both simpler and
/// faster than a map here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Object {
    entries: Vec<(String, Value)>,
}

impl Object {
    pub fn new() -> Object {
        Object { entries: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The value of `key`, if it is present.
    pub fn get(&self, key: &str) -> Option<&Value> {
        for entry in self.entries.iter() {
            if entry.0 == key {
                return Some(&entry.1);
            }
        }
        None
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        for entry in self.entries.iter_mut() {
            if entry.0 == key {
                return Some(&mut entry.1);
            }
        }
        None
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Sets `key` to `value`, and returns the value it replaced. A new key goes last.
    pub fn insert(&mut self, key: String, value: Value) -> Option<Value> {
        for entry in self.entries.iter_mut() {
            if entry.0 == key {
                return Some(std::mem::replace(&mut entry.1, value));
            }
        }
        self.entries.push((key, value));
        None
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].0 == key {
                return Some(self.entries.remove(i).1);
            }
            i += 1;
        }
        None
    }

    /// The entries, in order.
    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }

    pub fn into_entries(self) -> Vec<(String, Value)> {
        self.entries
    }
}

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Value>),
    Object(Object),
}

impl Value {
    pub fn is_null(&self) -> bool {
        match self {
            Value::Null => true,
            _ => false,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<Number> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(n.as_f64()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }

    /// The field `key` of an object. `None` for a missing key or a value that isn't an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(object) => object.get(key),
            _ => None,
        }
    }

    /// The element at `index` of an array.
    pub fn at(&self, index: usize) -> Option<&Value> {
        match self {
            Value::Array(items) => items.get(index),
            _ => None,
        }
    }

    pub fn from_i64(n: i64) -> Value {
        Value::Number(Number::Int(n))
    }

    pub fn from_f64(f: f64) -> Value {
        Value::Number(Number::Float(f))
    }

    pub fn from_str(text: &str) -> Value {
        Value::String(text.to_string())
    }
}

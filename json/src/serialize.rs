use crate::value::{Number, Value};

/// The value as compact JSON, with no whitespace.
pub fn to_string(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

/// Appends the value as compact JSON.
pub fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => write_number(out, *n),
        Value::String(s) => write_escaped(out, s),
        Value::Array(items) => {
            out.push('[');
            let mut first = true;
            for item in items.iter() {
                if !first {
                    out.push(',');
                }
                first = false;
                write_value(out, item);
            }
            out.push(']');
        }
        Value::Object(object) => {
            out.push('{');
            let mut first = true;
            for entry in object.entries().iter() {
                if !first {
                    out.push(',');
                }
                first = false;
                write_escaped(out, &entry.0);
                out.push(':');
                write_value(out, &entry.1);
            }
            out.push('}');
        }
    }
}

fn write_number(out: &mut String, n: Number) {
    match n {
        Number::Int(i) => out.push_str(&i.to_string()),
        Number::Float(f) => {
            if f.is_nan() || f.is_infinite() {
                // JSON has no NaN or infinity; JavaScript writes null too.
                out.push_str("null");
                return;
            }
            let text = f.to_string();
            out.push_str(&text);
            // Keep floats looking like floats, so that 1.0 doesn't come back as an integer.
            let mut plain = true;
            for b in text.as_bytes().iter() {
                if *b == b'.' || *b == b'e' || *b == b'E' {
                    plain = false;
                }
            }
            if plain {
                out.push_str(".0");
            }
        }
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Appends `text` as a quoted JSON string. Only `"`, `\` and control characters are escaped;
/// everything else, including non-ASCII text, is written as UTF-8.
pub fn write_escaped(out: &mut String, text: &str) {
    out.push('"');
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let escape: Option<&str> = match b {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0x08 => Some("\\b"),
            0x0c => Some("\\f"),
            _ => None,
        };
        if escape.is_some() || b < 0x20 {
            // `i` is at an ASCII byte, so both slices fall on character boundaries.
            out.push_str(&text[start..i]);
            match escape {
                Some(e) => out.push_str(e),
                None => {
                    out.push_str("\\u00");
                    out.push(HEX[(b >> 4) as usize] as char);
                    out.push(HEX[(b & 0xF) as usize] as char);
                }
            }
            start = i + 1;
        }
        i += 1;
    }
    out.push_str(&text[start..]);
    out.push('"');
}

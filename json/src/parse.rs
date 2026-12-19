use crate::value::{Number, Object, Value};

/// How deep arrays and objects may nest. Deeper input is refused, not parsed by recursion
/// that could overflow the stack.
pub const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The input ended inside a value.
    UnexpectedEnd,
    /// A byte that can't start or continue a value here.
    UnexpectedByte(u8),
    /// A value is followed by something other than whitespace.
    TrailingCharacters,
    /// A number with no digits, a leading zero, or a bad fraction or exponent.
    InvalidNumber,
    /// A backslash followed by something other than an escape that RFC 8259 allows.
    InvalidEscape,
    /// A `\u` escape that is not four hex digits, or a lone or misordered surrogate.
    InvalidUnicode,
    /// A raw control character (below 0x20) inside a string.
    ControlCharacter,
    /// The bytes are not UTF-8.
    InvalidUtf8,
    /// Arrays and objects nest deeper than `MAX_DEPTH`.
    TooDeep,
}

/// A parse error, and the byte offset where it was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub offset: usize,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid JSON at byte {}: {:?}", self.offset, self.kind)
    }
}

impl std::error::Error for Error {}

/// Parses one JSON value, with optional whitespace around it.
pub fn parse(text: &str) -> Result<Value, Error> {
    let mut parser = Parser { bytes: text.as_bytes(), at: 0 };
    parser.document()
}

/// Parses one JSON value from bytes, which have to be UTF-8.
pub fn parse_bytes(bytes: &[u8]) -> Result<Value, Error> {
    match std::str::from_utf8(bytes) {
        Ok(text) => parse(text),
        Err(e) => Err(Error { kind: ErrorKind::InvalidUtf8, offset: e.valid_up_to() }),
    }
}

struct Parser<'a> {
    // Always valid UTF-8, since it comes from a `&str`.
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn document(&mut self) -> Result<Value, Error> {
        self.skip_whitespace();
        let value = self.value(0)?;
        self.skip_whitespace();
        if self.at < self.bytes.len() {
            return Err(self.error(ErrorKind::TrailingCharacters));
        }
        Ok(value)
    }

    fn error(&self, kind: ErrorKind) -> Error {
        Error { kind, offset: self.at }
    }

    fn peek(&self) -> Option<u8> {
        if self.at < self.bytes.len() {
            Some(self.bytes[self.at])
        } else {
            None
        }
    }

    fn unexpected(&self) -> Error {
        match self.peek() {
            Some(b) => self.error(ErrorKind::UnexpectedByte(b)),
            None => self.error(ErrorKind::UnexpectedEnd),
        }
    }

    fn skip_whitespace(&mut self) {
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                _ => return,
            }
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), Error> {
        if self.peek() == Some(b) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    fn literal(&mut self, word: &[u8], value: Value) -> Result<Value, Error> {
        let mut i = 0;
        while i < word.len() {
            if self.peek() != Some(word[i]) {
                return Err(self.unexpected());
            }
            self.at += 1;
            i += 1;
        }
        Ok(value)
    }

    /// One value, starting at a non-whitespace byte. `depth` counts the arrays and objects
    /// that enclose it.
    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        match self.peek() {
            None => Err(self.error(ErrorKind::UnexpectedEnd)),
            Some(b'n') => self.literal(b"null", Value::Null),
            Some(b't') => self.literal(b"true", Value::Bool(true)),
            Some(b'f') => self.literal(b"false", Value::Bool(false)),
            Some(b'"') => Ok(Value::String(self.string()?)),
            Some(b'[') => self.array(depth + 1),
            Some(b'{') => self.object(depth + 1),
            Some(b'-') => self.number(),
            Some(b) if b >= b'0' && b <= b'9' => self.number(),
            Some(b) => Err(self.error(ErrorKind::UnexpectedByte(b))),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.error(ErrorKind::TooDeep));
        }
        self.at += 1; // '['
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.unexpected()),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.error(ErrorKind::TooDeep));
        }
        self.at += 1; // '{'
        let mut object = Object::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(object));
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(self.unexpected());
            }
            let key = self.string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            self.skip_whitespace();
            let value = self.value(depth)?;
            // RFC 8259 leaves duplicate keys open; like most parsers, the last one wins.
            object.insert(key, value);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(object));
                }
                _ => return Err(self.unexpected()),
            }
        }
    }

    /// A string, starting at its opening quote.
    fn string(&mut self) -> Result<String, Error> {
        self.at += 1; // '"'
        let mut out: Vec<u8> = Vec::new();
        loop {
            let b = match self.peek() {
                Some(b) => b,
                None => return Err(self.error(ErrorKind::UnexpectedEnd)),
            };
            if b == b'"' {
                self.at += 1;
                break;
            } else if b == b'\\' {
                self.at += 1;
                self.escape(&mut out)?;
            } else if b < 0x20 {
                return Err(self.error(ErrorKind::ControlCharacter));
            } else {
                // Copy a run of plain bytes at once. The input is UTF-8 and the run stops only
                // at ASCII bytes, so it never splits a character.
                let start = self.at;
                while self.at < self.bytes.len() {
                    let c = self.bytes[self.at];
                    if c == b'"' || c == b'\\' || c < 0x20 {
                        break;
                    }
                    self.at += 1;
                }
                out.extend_from_slice(&self.bytes[start..self.at]);
            }
        }
        match String::from_utf8(out) {
            Ok(s) => Ok(s),
            // Unreachable: the input is UTF-8 and escapes encode whole scalar values.
            Err(_) => Err(self.error(ErrorKind::InvalidUtf8)),
        }
    }

    /// An escape, after its backslash.
    fn escape(&mut self, out: &mut Vec<u8>) -> Result<(), Error> {
        let b = match self.peek() {
            Some(b) => b,
            None => return Err(self.error(ErrorKind::UnexpectedEnd)),
        };
        let simple = match b {
            b'"' => Some(b'"'),
            b'\\' => Some(b'\\'),
            b'/' => Some(b'/'),
            b'b' => Some(0x08),
            b'f' => Some(0x0c),
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            _ => None,
        };
        if let Some(c) = simple {
            self.at += 1;
            out.push(c);
            return Ok(());
        }
        if b != b'u' {
            return Err(self.error(ErrorKind::InvalidEscape));
        }
        self.at += 1;
        let start = self.at - 2;
        let first = self.hex4()?;
        let code = if first >= 0xD800 && first <= 0xDBFF {
            // A high surrogate has to be followed by `\u` and a low one.
            if self.peek() != Some(b'\\') {
                return Err(Error { kind: ErrorKind::InvalidUnicode, offset: start });
            }
            self.at += 1;
            if self.peek() != Some(b'u') {
                return Err(Error { kind: ErrorKind::InvalidUnicode, offset: start });
            }
            self.at += 1;
            let second = self.hex4()?;
            if second < 0xDC00 || second > 0xDFFF {
                return Err(Error { kind: ErrorKind::InvalidUnicode, offset: start });
            }
            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
        } else if first >= 0xDC00 && first <= 0xDFFF {
            return Err(Error { kind: ErrorKind::InvalidUnicode, offset: start });
        } else {
            first
        };
        push_utf8(out, code);
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, Error> {
        let mut code: u32 = 0;
        let mut i = 0;
        while i < 4 {
            let digit = match self.peek() {
                Some(b) if b >= b'0' && b <= b'9' => (b - b'0') as u32,
                Some(b) if b >= b'a' && b <= b'f' => (b - b'a') as u32 + 10,
                Some(b) if b >= b'A' && b <= b'F' => (b - b'A') as u32 + 10,
                Some(_) => return Err(self.error(ErrorKind::InvalidUnicode)),
                None => return Err(self.error(ErrorKind::UnexpectedEnd)),
            };
            code = code * 16 + digit;
            self.at += 1;
            i += 1;
        }
        Ok(code)
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while self.at < self.bytes.len() && self.bytes[self.at] >= b'0' && self.bytes[self.at] <= b'9' {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.at;
        let negative = self.peek() == Some(b'-');
        if negative {
            self.at += 1;
        }
        let int_start = self.at;
        let int_digits = self.digits();
        if int_digits == 0 {
            return Err(self.error(ErrorKind::InvalidNumber));
        }
        if int_digits > 1 && self.bytes[int_start] == b'0' {
            return Err(Error { kind: ErrorKind::InvalidNumber, offset: int_start });
        }
        let int_end = self.at;
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return Err(self.error(ErrorKind::InvalidNumber));
            }
            is_float = true;
        }
        if self.peek() == Some(b'e') || self.peek() == Some(b'E') {
            self.at += 1;
            if self.peek() == Some(b'+') || self.peek() == Some(b'-') {
                self.at += 1;
            }
            if self.digits() == 0 {
                return Err(self.error(ErrorKind::InvalidNumber));
            }
            is_float = true;
        }
        if !is_float {
            if let Some(n) = exact_integer(&self.bytes[int_start..int_end], negative) {
                return Ok(Value::Number(Number::Int(n)));
            }
        }
        // The slice is ASCII, so this cannot fail.
        let text = match std::str::from_utf8(&self.bytes[start..self.at]) {
            Ok(text) => text,
            Err(_) => return Err(Error { kind: ErrorKind::InvalidNumber, offset: start }),
        };
        match text.parse::<f64>() {
            Ok(f) => Ok(Value::Number(Number::Float(f))),
            Err(_) => Err(Error { kind: ErrorKind::InvalidNumber, offset: start }),
        }
    }
}

/// The digits as an `i64`, or `None` if it doesn't fit.
fn exact_integer(digits: &[u8], negative: bool) -> Option<i64> {
    let mut n: i64 = 0;
    let mut i = 0;
    while i < digits.len() {
        let d = (digits[i] - b'0') as i64;
        // Accumulate on the negative side, so that i64::MIN fits.
        n = n.checked_mul(10)?;
        n = n.checked_sub(d)?;
        i += 1;
    }
    if negative {
        Some(n)
    } else {
        n.checked_neg()
    }
}

/// Appends the UTF-8 encoding of `code`, a Unicode scalar value.
fn push_utf8(out: &mut Vec<u8>, code: u32) {
    if code < 0x80 {
        out.push(code as u8);
    } else if code < 0x800 {
        out.push((0xC0 | (code >> 6)) as u8);
        out.push((0x80 | (code & 0x3F)) as u8);
    } else if code < 0x10000 {
        out.push((0xE0 | (code >> 12)) as u8);
        out.push((0x80 | ((code >> 6) & 0x3F)) as u8);
        out.push((0x80 | (code & 0x3F)) as u8);
    } else {
        out.push((0xF0 | (code >> 18)) as u8);
        out.push((0x80 | ((code >> 12) & 0x3F)) as u8);
        out.push((0x80 | ((code >> 6) & 0x3F)) as u8);
        out.push((0x80 | (code & 0x3F)) as u8);
    }
}

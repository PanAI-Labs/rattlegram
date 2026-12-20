use std::io::{BufRead, ErrorKind as IoErrorKind};

use crate::error::Error;
use crate::text::{eq_ignore_case, is_token, list_has, list_last, parse_decimal, parse_hex, starts_with, trim};

/// Bounds on what a response may hold. Passing one is an error, not a truncation.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The longest status line, header line or chunk-size line, without its line break.
    pub max_line: usize,
    /// The most header fields, trailers included.
    pub max_headers: usize,
    /// The largest body, after removing chunked framing.
    pub max_body: usize,
}

impl Limits {
    /// 8 KiB lines, 100 headers, and a 64 MiB body: room for a Bot API `getFile`
    /// download from a local server, which has no 20 MB cap.
    pub fn default_limits() -> Limits {
        Limits { max_line: 8192, max_headers: 100, max_body: 64 * 1024 * 1024 }
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::default_limits()
    }
}

/// A parsed HTTP response.
#[derive(Debug, Clone)]
pub struct Response {
    /// The minor version: 1 for HTTP/1.1, 0 for HTTP/1.0.
    pub minor_version: u8,
    pub status: u16,
    pub reason: String,
    /// The header fields in order, names as sent. Trailers of a chunked body are appended.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Whether the connection can carry another request.
    pub keep_alive: bool,
}

impl Response {
    /// The value of the first header named `name`, ignoring case.
    pub fn header(&self, name: &str) -> Option<&str> {
        for header in self.headers.iter() {
            if eq_ignore_case(header.0.as_bytes(), name.as_bytes()) {
                return Some(header.1.as_str());
            }
        }
        None
    }

    /// The body as text, if it is UTF-8.
    pub fn text(&self) -> Option<&str> {
        match std::str::from_utf8(&self.body) {
            Ok(text) => Some(text),
            Err(_) => None,
        }
    }

    pub fn is_success(&self) -> bool {
        self.status >= 200 && self.status < 300
    }
}

/// Reads one response from `input`. `to_head` says the request was `HEAD`, whose response
/// has no body whatever its headers say. Interim `1xx` responses are skipped.
pub fn read_response<R: BufRead>(input: &mut R, limits: &Limits, to_head: bool) -> Result<Response, Error> {
    let mut header_count = 0;
    let mut first = true;
    loop {
        let line = match read_line(input, limits.max_line)? {
            Some(line) => line,
            None if first => return Err(Error::ClosedBeforeResponse),
            None => return Err(Error::ConnectionClosed),
        };
        first = false;
        let (minor_version, status, reason) = parse_status_line(&line)?;
        let mut headers: Vec<(String, String)> = Vec::new();
        read_fields(input, limits, &mut headers, &mut header_count)?;
        if status >= 100 && status < 200 {
            // 101 Switching Protocols would hand the socket to another protocol; we never ask.
            if status == 101 {
                return Err(Error::Malformed("unexpected 101 Switching Protocols"));
            }
            continue;
        }
        return read_body(input, limits, to_head, minor_version, status, reason, headers, header_count);
    }
}

fn read_body<R: BufRead>(
    input: &mut R,
    limits: &Limits,
    to_head: bool,
    minor_version: u8,
    status: u16,
    reason: String,
    mut headers: Vec<(String, String)>,
    mut header_count: usize,
) -> Result<Response, Error> {
    let mut keep_alive = wants_keep_alive(minor_version, &headers);
    let framing = framing(&headers)?;
    let mut body: Vec<u8> = Vec::new();
    let no_body = to_head || status == 204 || status == 304;
    if !no_body {
        match framing {
            Framing::Chunked => {
                read_chunked(input, limits, &mut body)?;
                read_fields(input, limits, &mut headers, &mut header_count)?;
            }
            Framing::Length(length) => {
                if length > limits.max_body as u64 {
                    return Err(Error::TooLarge("Content-Length"));
                }
                read_exact_into(input, length as usize, &mut body)?;
            }
            Framing::UntilClose => {
                read_to_close(input, limits.max_body, &mut body)?;
                keep_alive = false;
            }
        }
    }
    Ok(Response { minor_version, status, reason, headers, body, keep_alive })
}

enum Framing {
    Chunked,
    Length(u64),
    UntilClose,
}

/// How the body is delimited, by RFC 9112 section 6.3.
fn framing(headers: &[(String, String)]) -> Result<Framing, Error> {
    let mut length: Option<u64> = None;
    let mut chunked = false;
    let mut has_encoding = false;
    for header in headers.iter() {
        let name = header.0.as_bytes();
        let value = header.1.as_bytes();
        if eq_ignore_case(name, b"transfer-encoding") {
            has_encoding = true;
            // Only the last coding says how the message ends.
            chunked = eq_ignore_case(list_last(value), b"chunked");
        } else if eq_ignore_case(name, b"content-length") {
            // `Content-Length: 5, 5` and repeated equal headers are allowed; different ones aren't.
            let mut start = 0;
            let mut i = 0;
            while i <= value.len() {
                if i == value.len() || value[i] == b',' {
                    let n = match parse_decimal(trim(&value[start..i])) {
                        Some(n) => n,
                        None => return Err(Error::Malformed("bad Content-Length")),
                    };
                    if let Some(m) = length {
                        if m != n {
                            return Err(Error::Malformed("conflicting Content-Length"));
                        }
                    }
                    length = Some(n);
                    start = i + 1;
                }
                i += 1;
            }
        }
    }
    if has_encoding {
        // A Transfer-Encoding overrides any Content-Length. If it doesn't end in chunked,
        // the body runs until the server closes.
        return Ok(if chunked { Framing::Chunked } else { Framing::UntilClose });
    }
    match length {
        Some(n) => Ok(Framing::Length(n)),
        None => Ok(Framing::UntilClose),
    }
}

fn wants_keep_alive(minor_version: u8, headers: &[(String, String)]) -> bool {
    let mut close = false;
    let mut keep = false;
    for header in headers.iter() {
        if eq_ignore_case(header.0.as_bytes(), b"connection") {
            if list_has(header.1.as_bytes(), b"close") {
                close = true;
            }
            if list_has(header.1.as_bytes(), b"keep-alive") {
                keep = true;
            }
        }
    }
    if close {
        false
    } else if minor_version >= 1 {
        true
    } else {
        keep
    }
}

/// `HTTP/1.x NNN reason`, where the reason may be empty or missing.
fn parse_status_line(line: &[u8]) -> Result<(u8, u16, String), Error> {
    if line.len() < 12 || !starts_with(line, b"HTTP/1.") {
        return Err(Error::Malformed("status line must start with HTTP/1.x"));
    }
    let minor = line[7];
    if minor != b'0' && minor != b'1' {
        return Err(Error::Malformed("unsupported HTTP version"));
    }
    if line[8] != b' ' {
        return Err(Error::Malformed("status line"));
    }
    let mut status: u16 = 0;
    let mut i = 9;
    while i < 12 {
        let b = line[i];
        if b < b'0' || b > b'9' {
            return Err(Error::Malformed("status code must be three digits"));
        }
        status = status * 10 + (b - b'0') as u16;
        i += 1;
    }
    if status < 100 {
        return Err(Error::Malformed("status code below 100"));
    }
    let reason = if line.len() == 12 {
        String::new()
    } else if line[12] != b' ' {
        return Err(Error::Malformed("status code must be three digits"));
    } else {
        // Reason phrases are meant to be ASCII; keep whatever was sent, lossily.
        String::from_utf8_lossy(&line[13..]).into_owned()
    };
    Ok((minor - b'0', status, reason))
}

/// Reads header (or trailer) fields up to and including the empty line that ends them.
fn read_fields<R: BufRead>(
    input: &mut R,
    limits: &Limits,
    headers: &mut Vec<(String, String)>,
    count: &mut usize,
) -> Result<(), Error> {
    loop {
        let line = match read_line(input, limits.max_line)? {
            Some(line) => line,
            None => return Err(Error::ConnectionClosed),
        };
        if line.is_empty() {
            return Ok(());
        }
        if *count >= limits.max_headers {
            return Err(Error::TooLarge("too many header fields"));
        }
        *count += 1;
        headers.push(parse_field(&line)?);
    }
}

fn parse_field(line: &[u8]) -> Result<(String, String), Error> {
    if line[0] == b' ' || line[0] == b'\t' {
        return Err(Error::Malformed("obsolete header line folding"));
    }
    let mut colon = 0;
    while colon < line.len() && line[colon] != b':' {
        colon += 1;
    }
    if colon == line.len() {
        return Err(Error::Malformed("header field without a colon"));
    }
    let name = &line[..colon];
    // This also refuses whitespace before the colon, as RFC 9112 asks.
    if !is_token(name) {
        return Err(Error::Malformed("bad header name"));
    }
    let value = trim(&line[colon + 1..]);
    for b in value.iter() {
        if *b == 0 || *b == b'\r' || *b == b'\n' {
            return Err(Error::Malformed("bad byte in header value"));
        }
    }
    // A name is ASCII; a value is kept lossily if it isn't UTF-8.
    let name = String::from_utf8_lossy(name).into_owned();
    let value = String::from_utf8_lossy(value).into_owned();
    Ok((name, value))
}

/// A chunked body (RFC 9112 section 7.1), up to and including the last chunk's size line.
/// The trailers after it are left for `read_fields`.
fn read_chunked<R: BufRead>(input: &mut R, limits: &Limits, body: &mut Vec<u8>) -> Result<(), Error> {
    loop {
        let line = match read_line(input, limits.max_line)? {
            Some(line) => line,
            None => return Err(Error::ConnectionClosed),
        };
        // Drop chunk extensions, after a ';'.
        let mut end = 0;
        while end < line.len() && line[end] != b';' {
            end += 1;
        }
        let size = match parse_hex(trim(&line[..end])) {
            Some(size) => size,
            None => return Err(Error::Malformed("bad chunk size")),
        };
        if size == 0 {
            return Ok(());
        }
        if size > (limits.max_body - body.len()) as u64 {
            return Err(Error::TooLarge("chunked body"));
        }
        read_exact_into(input, size as usize, body)?;
        expect_line_end(input)?;
    }
}

/// Consumes a `\r\n` or a bare `\n`, as after a chunk's data.
fn expect_line_end<R: BufRead>(input: &mut R) -> Result<(), Error> {
    let mut end: Vec<u8> = Vec::new();
    read_exact_into(input, 1, &mut end)?;
    if end[0] == b'\r' {
        read_exact_into(input, 1, &mut end)?;
    }
    if end[end.len() - 1] != b'\n' {
        return Err(Error::Malformed("chunk data longer than its size"));
    }
    Ok(())
}

/// Appends exactly `count` bytes from `input` to `out`.
fn read_exact_into<R: BufRead>(input: &mut R, count: usize, out: &mut Vec<u8>) -> Result<(), Error> {
    let mut left = count;
    while left > 0 {
        let taken = {
            let available = fill(input)?;
            if available.is_empty() {
                return Err(Error::ConnectionClosed);
            }
            let n = if available.len() < left { available.len() } else { left };
            out.extend_from_slice(&available[..n]);
            n
        };
        input.consume(taken);
        left -= taken;
    }
    Ok(())
}

/// Appends everything until the peer closes, up to `max` bytes in all.
fn read_to_close<R: BufRead>(input: &mut R, max: usize, out: &mut Vec<u8>) -> Result<(), Error> {
    loop {
        let taken = {
            let available = fill(input)?;
            if available.is_empty() {
                return Ok(());
            }
            if available.len() > max - out.len() {
                return Err(Error::TooLarge("body"));
            }
            out.extend_from_slice(available);
            available.len()
        };
        input.consume(taken);
    }
}

/// `fill_buf`, retrying when a signal interrupts it.
fn fill<R: BufRead>(input: &mut R) -> Result<&[u8], Error> {
    loop {
        match input.fill_buf() {
            Ok(_) => break,
            Err(e) => {
                if e.kind() != IoErrorKind::Interrupted {
                    return Err(Error::Io(e));
                }
            }
        }
    }
    // Borrowing again here keeps the loop above free of a borrow that outlives it.
    match input.fill_buf() {
        Ok(bytes) => Ok(bytes),
        Err(e) => Err(Error::Io(e)),
    }
}

/// One line without its `\n` or `\r\n`, of at most `max` bytes. `None` if the input ends
/// before any byte of the line; an end in the middle of a line is `ConnectionClosed`.
///
/// A bare `\n` ends a line too, as RFC 9112 allows a recipient to accept.
pub(crate) fn read_line<R: BufRead>(input: &mut R, max: usize) -> Result<Option<Vec<u8>>, Error> {
    let mut line: Vec<u8> = Vec::new();
    let mut started = false;
    loop {
        let (taken, done) = {
            let available = fill(input)?;
            if available.is_empty() {
                if started {
                    return Err(Error::ConnectionClosed);
                }
                return Ok(None);
            }
            started = true;
            let mut i = 0;
            while i < available.len() && available[i] != b'\n' {
                i += 1;
            }
            let done = i < available.len();
            // Allow one extra byte for a `\r` before the `\n`.
            if line.len() + i > max + 1 {
                return Err(Error::TooLarge("line"));
            }
            line.extend_from_slice(&available[..i]);
            (if done { i + 1 } else { i }, done)
        };
        input.consume(taken);
        if done {
            if !line.is_empty() && line[line.len() - 1] == b'\r' {
                line.pop();
            }
            if line.len() > max {
                return Err(Error::TooLarge("line"));
            }
            return Ok(Some(line));
        }
    }
}

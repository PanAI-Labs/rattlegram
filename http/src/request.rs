use std::io::Write;

use crate::error::Error;
use crate::text::{eq_ignore_case, is_token};

/// An HTTP request, before the client adds `Host` and `Content-Length`.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    /// The request target, such as `/bot123:ABC/getMe`. It has to start with `/`.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn new(method: &str, target: &str) -> Request {
        Request {
            method: method.to_string(),
            target: target.to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn get(target: &str) -> Request {
        Request::new("GET", target)
    }

    /// A POST with a body, such as a Bot API call with `application/json`.
    pub fn post(target: &str, content_type: &str, body: Vec<u8>) -> Request {
        let mut request = Request::new("POST", target);
        request.headers.push(("Content-Type".to_string(), content_type.to_string()));
        request.body = body;
        request
    }

    /// Adds a header, and returns the request, for chaining.
    pub fn header(mut self, name: &str, value: &str) -> Request {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn is_head(&self) -> bool {
        self.method == "HEAD"
    }

    fn has_header(&self, name: &str) -> bool {
        for header in self.headers.iter() {
            if eq_ignore_case(header.0.as_bytes(), name.as_bytes()) {
                return true;
            }
        }
        false
    }
}

/// Whether `target` is an origin-form target with no byte that could end the request line.
fn valid_target(target: &[u8]) -> bool {
    if target.is_empty() || target[0] != b'/' {
        return false;
    }
    for b in target.iter() {
        // Visible ASCII only; a space, a line break or a non-ASCII byte would break the line.
        if *b <= b' ' || *b >= 0x7f {
            return false;
        }
    }
    true
}

/// Whether `host` is a non-empty `host[:port]` of visible ASCII.
fn valid_host(host: &[u8]) -> bool {
    if host.is_empty() {
        return false;
    }
    for b in host.iter() {
        if *b <= b' ' || *b >= 0x7f || *b == b'/' {
            return false;
        }
    }
    true
}

/// Whether a header value has no byte that could end the header or start another.
fn valid_value(value: &[u8]) -> bool {
    for b in value.iter() {
        if *b == b'\r' || *b == b'\n' || *b == 0 {
            return false;
        }
    }
    true
}

/// The request's head and body, as they go on the wire. `host` becomes the `Host` header.
///
/// `Content-Length` is added for a body, and for any POST or PUT, unless the request sets
/// it. A request that sets `Transfer-Encoding` or `Content-Length` itself is refused, since
/// the body framing has to match what this writes.
pub fn encode_request(host: &str, request: &Request) -> Result<Vec<u8>, Error> {
    if !is_token(request.method.as_bytes()) {
        return Err(Error::InvalidRequest("method is not a token"));
    }
    if !valid_target(request.target.as_bytes()) {
        return Err(Error::InvalidRequest("target must start with / and be visible ASCII"));
    }
    if !valid_host(host.as_bytes()) {
        return Err(Error::InvalidRequest("bad host"));
    }
    for header in request.headers.iter() {
        if !is_token(header.0.as_bytes()) {
            return Err(Error::InvalidRequest("header name is not a token"));
        }
        if !valid_value(header.1.as_bytes()) {
            return Err(Error::InvalidRequest("header value has a line break or NUL"));
        }
        if eq_ignore_case(header.0.as_bytes(), b"content-length")
            || eq_ignore_case(header.0.as_bytes(), b"transfer-encoding")
            || eq_ignore_case(header.0.as_bytes(), b"host")
        {
            return Err(Error::InvalidRequest("Host, Content-Length and Transfer-Encoding are set by the client"));
        }
    }

    let mut out: Vec<u8> = Vec::with_capacity(128 + request.body.len());
    out.extend_from_slice(request.method.as_bytes());
    out.push(b' ');
    out.extend_from_slice(request.target.as_bytes());
    out.extend_from_slice(b" HTTP/1.1\r\nHost: ");
    out.extend_from_slice(host.as_bytes());
    out.extend_from_slice(b"\r\n");
    for header in request.headers.iter() {
        out.extend_from_slice(header.0.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(header.1.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    let wants_length = !request.body.is_empty() || request.method == "POST" || request.method == "PUT";
    if wants_length {
        out.extend_from_slice(b"Content-Length: ");
        out.extend_from_slice(request.body.len().to_string().as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    if !request.has_header("user-agent") {
        out.extend_from_slice(b"User-Agent: rattlegram\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(&request.body);
    Ok(out)
}

/// Writes the request to `out` and flushes it. See `encode_request`.
pub fn write_request<W: Write>(out: &mut W, host: &str, request: &Request) -> Result<(), Error> {
    let bytes = encode_request(host, request)?;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}

use std::io::{BufReader, Read, Write};

use crate::error::Error;
use crate::request::{write_request, Request};
use crate::response::{read_response, Limits, Response};

/// One HTTP/1.1 connection over a byte stream: write a request, read its response, repeat.
///
/// It is generic so that tests can run it over in-memory streams; `Client` runs it over a
/// `TcpStream`. Requests are not pipelined: each response is read before the next request.
pub struct Connection<S: Read + Write> {
    stream: BufReader<S>,
    host: String,
    limits: Limits,
    /// False once a response said the connection ends, or an error left it in an unknown state.
    usable: bool,
}

impl<S: Read + Write> Connection<S> {
    /// A connection to `host`, which goes in each request's `Host` header.
    pub fn new(stream: S, host: &str, limits: Limits) -> Connection<S> {
        Connection { stream: BufReader::new(stream), host: host.to_string(), limits, usable: true }
    }

    /// Whether another request may be sent.
    pub fn is_usable(&self) -> bool {
        self.usable
    }

    pub fn get_ref(&self) -> &S {
        self.stream.get_ref()
    }

    pub fn get_mut(&mut self) -> &mut S {
        self.stream.get_mut()
    }

    pub fn into_inner(self) -> S {
        self.stream.into_inner()
    }

    /// Sends `request` and reads its response.
    pub fn send(&mut self, request: &Request) -> Result<Response, Error> {
        if !self.usable {
            return Err(Error::ClosedBeforeResponse);
        }
        // Any error below leaves the stream mid-message, so it can't be reused.
        self.usable = false;
        write_request(self.stream.get_mut(), &self.host, request)?;
        let response = read_response(&mut self.stream, &self.limits, request.is_head())?;
        self.usable = response.keep_alive;
        Ok(response)
    }
}

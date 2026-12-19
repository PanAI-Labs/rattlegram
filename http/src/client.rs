use std::io::ErrorKind as IoErrorKind;
use std::net::TcpStream;
use std::time::Duration;

use crate::connection::Connection;
use crate::error::Error;
use crate::request::Request;
use crate::response::{Limits, Response};

/// An HTTP/1.1 client for one host, such as a local Bot API server at `127.0.0.1:8081`.
///
/// It keeps one keep-alive connection, opens it on the first request, and opens a new one
/// when the server closes it. If a reused connection turns out to be dead before the server
/// answered, the request is sent once more on a fresh connection.
pub struct Client {
    host: String,
    port: u16,
    /// `host` or `host:port`, for the `Host` header.
    authority: String,
    limits: Limits,
    timeout: Option<Duration>,
    connection: Option<Connection<TcpStream>>,
}

impl Client {
    pub fn new(host: &str, port: u16) -> Client {
        let authority = if port == 80 { host.to_string() } else { format!("{}:{}", host, port) };
        Client {
            host: host.to_string(),
            port,
            authority,
            limits: Limits::default_limits(),
            timeout: None,
            connection: None,
        }
    }

    /// Bounds on responses. See `Limits`.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// The longest a read or a write on the socket may block. `None`, the default, waits
    /// forever. For long polling, pick more than the `getUpdates` timeout.
    pub fn set_timeout(&mut self, timeout: Option<Duration>) {
        self.timeout = timeout;
        // Apply it to the next connection.
        self.connection = None;
    }

    /// Drops the current connection, if any.
    pub fn close(&mut self) {
        self.connection = None;
    }

    fn connect(&self) -> Result<Connection<TcpStream>, Error> {
        let stream = TcpStream::connect((self.host.as_str(), self.port))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(self.timeout)?;
        stream.set_write_timeout(self.timeout)?;
        Ok(Connection::new(stream, &self.authority, self.limits))
    }

    /// Sends `request` and reads its response.
    pub fn send(&mut self, request: &Request) -> Result<Response, Error> {
        let reused = match &self.connection {
            Some(connection) => connection.is_usable(),
            None => false,
        };
        if !reused {
            self.connection = Some(self.connect()?);
        }
        let first = self.send_on_current(request);
        match first {
            Err(e) => {
                if reused && is_stale(&e) {
                    self.connection = Some(self.connect()?);
                    self.send_on_current(request)
                } else {
                    Err(e)
                }
            }
            ok => ok,
        }
    }

    fn send_on_current(&mut self, request: &Request) -> Result<Response, Error> {
        let result = match &mut self.connection {
            Some(connection) => connection.send(request),
            None => Err(Error::ClosedBeforeResponse),
        };
        let keep = match &self.connection {
            Some(connection) => connection.is_usable(),
            None => false,
        };
        if !keep {
            self.connection = None;
        }
        result
    }

    /// `GET target`.
    pub fn get(&mut self, target: &str) -> Result<Response, Error> {
        self.send(&Request::get(target))
    }

    /// `POST target` with a body of type `content_type`.
    pub fn post(&mut self, target: &str, content_type: &str, body: Vec<u8>) -> Result<Response, Error> {
        self.send(&Request::post(target, content_type, body))
    }
}

/// Whether the error means a kept-alive connection had died before the server saw the
/// request, so that sending it again is safe.
fn is_stale(e: &Error) -> bool {
    match e {
        Error::ClosedBeforeResponse => true,
        Error::Io(io) => {
            let kind = io.kind();
            kind == IoErrorKind::BrokenPipe || kind == IoErrorKind::ConnectionReset || kind == IoErrorKind::ConnectionAborted
        }
        _ => false,
    }
}

use std::io::{self, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use crate::request::encode_request;
use crate::response::read_line;
use crate::{read_response, Client, Connection, Error, Limits, Request, Response};

fn parse(bytes: &[u8]) -> Result<Response, Error> {
    read_response(&mut Cursor::new(bytes.to_vec()), &Limits::default_limits(), false)
}

fn parse_with(bytes: &[u8], limits: Limits) -> Result<Response, Error> {
    read_response(&mut Cursor::new(bytes.to_vec()), &limits, false)
}

fn small_limits() -> Limits {
    Limits { max_line: 32, max_headers: 3, max_body: 16 }
}

fn is_malformed(result: Result<Response, Error>) -> bool {
    match result {
        Err(Error::Malformed(_)) => true,
        _ => false,
    }
}

fn is_too_large(result: Result<Response, Error>) -> bool {
    match result {
        Err(Error::TooLarge(_)) => true,
        _ => false,
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

// Requests.

#[test]
fn writes_a_get() {
    let bytes = encode_request("127.0.0.1:8081", &Request::get("/bot123:ABC/getMe")).unwrap();
    assert_eq!(
        text(&bytes),
        "GET /bot123:ABC/getMe HTTP/1.1\r\nHost: 127.0.0.1:8081\r\nUser-Agent: rattlegram\r\n\r\n"
    );
}

#[test]
fn writes_a_post_with_a_body() {
    let request = Request::post("/bot1:A/sendMessage", "application/json", b"{\"chat_id\":1}".to_vec())
        .header("Accept", "application/json");
    let bytes = encode_request("localhost", &request).unwrap();
    assert_eq!(
        text(&bytes),
        "POST /bot1:A/sendMessage HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
         Accept: application/json\r\nContent-Length: 13\r\nUser-Agent: rattlegram\r\n\r\n{\"chat_id\":1}"
    );
}

#[test]
fn empty_post_has_zero_length() {
    let bytes = encode_request("h", &Request::new("POST", "/x")).unwrap();
    assert!(text(&bytes).contains("\r\nContent-Length: 0\r\n"));
}

#[test]
fn own_user_agent_wins() {
    let bytes = encode_request("h", &Request::get("/").header("user-agent", "me")).unwrap();
    let written = text(&bytes);
    assert!(written.contains("\r\nuser-agent: me\r\n"));
    assert!(!written.contains("rattlegram"));
}

#[test]
fn refuses_header_injection() {
    let bad = [
        Request::get("/").header("X-A", "1\r\nX-B: 2"),
        Request::get("/").header("Bad Name", "1"),
        Request::get("/").header("Content-Length", "5"),
        Request::get("/").header("Transfer-Encoding", "chunked"),
        Request::get("/").header("Host", "evil"),
        Request::get("/a b"),
        Request::get("no-slash"),
        Request::get("/\r\n"),
        Request::new("GE T", "/"),
    ];
    for request in bad.iter() {
        match encode_request("h", request) {
            Err(Error::InvalidRequest(_)) => {}
            _ => panic!("accepted a bad request: {:?}", request),
        }
    }
    match encode_request("h\r\nX: y", &Request::get("/")) {
        Err(Error::InvalidRequest(_)) => {}
        _ => panic!("accepted a bad host"),
    }
}

// Responses.

#[test]
fn reads_a_content_length_body() {
    let r = parse(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"ok\":true}")
        .unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(r.reason, "OK");
    assert_eq!(r.minor_version, 1);
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.header("CONTENT-LENGTH"), Some("11"));
    assert_eq!(r.text(), Some("{\"ok\":true}"));
    assert!(r.keep_alive);
    assert!(r.is_success());
}

#[test]
fn reads_a_chunked_body_with_extensions_and_trailers() {
    let r = parse(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
          4\r\nWiki\r\n5;name=value\r\npedia\r\nE\r\n in\r\n\r\nchunks.\r\n0\r\nX-Trailer: yes\r\n\r\n",
    )
    .unwrap();
    assert_eq!(r.text(), Some("Wikipedia in\r\n\r\nchunks."));
    assert_eq!(r.header("x-trailer"), Some("yes"));
    assert!(r.keep_alive);
}

#[test]
fn chunked_overrides_content_length() {
    let r = parse(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nTransfer-Encoding: gzip, chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n")
        .unwrap();
    assert_eq!(r.body, b"abc".to_vec());
}

#[test]
fn body_until_close() {
    let r = parse(b"HTTP/1.0 200 OK\r\n\r\nall of it").unwrap();
    assert_eq!(r.text(), Some("all of it"));
    assert_eq!(r.minor_version, 0);
    assert!(!r.keep_alive);
}

#[test]
fn keep_alive_rules() {
    assert!(!parse(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap().keep_alive);
    assert!(!parse(b"HTTP/1.1 200 OK\r\nConnection: Upgrade, Close\r\nContent-Length: 0\r\n\r\n").unwrap().keep_alive);
    assert!(!parse(b"HTTP/1.0 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap().keep_alive);
    assert!(parse(b"HTTP/1.0 200 OK\r\nConnection: keep-alive\r\nContent-Length: 0\r\n\r\n").unwrap().keep_alive);
}

#[test]
fn no_body_statuses_and_head() {
    let r = parse(b"HTTP/1.1 204 No Content\r\nContent-Length: 5\r\n\r\n").unwrap();
    assert!(r.body.is_empty());
    let r = parse(b"HTTP/1.1 304 Not Modified\r\n\r\n").unwrap();
    assert!(r.body.is_empty());
    assert!(r.keep_alive);
    let head = read_response(
        &mut Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 1234\r\n\r\n".to_vec()),
        &Limits::default_limits(),
        true,
    )
    .unwrap();
    assert!(head.body.is_empty());
    assert_eq!(head.header("content-length"), Some("1234"));
}

#[test]
fn skips_interim_responses() {
    let r = parse(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 102 Processing\r\nX: 1\r\n\r\nHTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\nhi")
        .unwrap();
    assert_eq!(r.status, 201);
    assert_eq!(r.text(), Some("hi"));
    assert!(r.header("x").is_none());
}

#[test]
fn status_line_variants() {
    let r = parse(b"HTTP/1.1 404\r\nContent-Length: 0\r\n\r\n").unwrap();
    assert_eq!(r.status, 404);
    assert_eq!(r.reason, "");
    assert!(!r.is_success());
    let r = parse(b"HTTP/1.1 502 Bad  Gateway \r\nContent-Length: 0\r\n\r\n").unwrap();
    assert_eq!(r.reason, "Bad  Gateway ");
    // A bare LF ends lines too.
    let r = parse(b"HTTP/1.1 200 OK\nContent-Length: 2\n\nok").unwrap();
    assert_eq!(r.text(), Some("ok"));
}

#[test]
fn header_values_are_trimmed() {
    let r = parse(b"HTTP/1.1 200 OK\r\nX-Spaced: \t padded value \t\r\nX-Empty:\r\nContent-Length: 0\r\n\r\n").unwrap();
    assert_eq!(r.header("x-spaced"), Some("padded value"));
    assert_eq!(r.header("x-empty"), Some(""));
}

#[test]
fn refuses_malformed_responses() {
    assert!(is_malformed(parse(b"HTTP/2 200 OK\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.2 200 OK\r\n\r\n")));
    assert!(is_malformed(parse(b"ICY 200 OK\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 20 OK\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 2000 OK\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 099 Low\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nNo-Colon\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nSpace : x\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nA: 1\r\n folded\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999999999999999\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nabc\r\n0\r\n\r\n")));
    assert!(is_malformed(parse(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")));
}

#[test]
fn repeated_equal_content_lengths_are_fine() {
    let r = parse(b"HTTP/1.1 200 OK\r\nContent-Length: 2, 2\r\nContent-Length: 2\r\n\r\nok").unwrap();
    assert_eq!(r.text(), Some("ok"));
}

#[test]
fn truncated_responses() {
    match parse(b"") {
        Err(Error::ClosedBeforeResponse) => {}
        other => panic!("{:?}", other),
    }
    let truncated: [&[u8]; 4] = [
        b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort",
        b"HTTP/1.1 200 OK\r\nContent-Le",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nab",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n",
    ];
    for bytes in truncated.iter() {
        match parse(bytes) {
            Err(Error::ConnectionClosed) => {}
            other => panic!("{:?}", other),
        }
    }
}

#[test]
fn limits_are_enforced() {
    // A long line.
    assert!(is_too_large(parse_with(b"HTTP/1.1 200 OK\r\nX-Long: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n\r\n", small_limits())));
    // Too many headers.
    assert!(is_too_large(parse_with(b"HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\nD: 4\r\n\r\n", small_limits())));
    // Content-Length over the limit is refused before reading.
    assert!(is_too_large(parse_with(b"HTTP/1.1 200 OK\r\nContent-Length: 17\r\n\r\n", small_limits())));
    // Chunks that add up past the limit.
    assert!(is_too_large(parse_with(
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n8\r\n12345678\r\n9\r\n123456789\r\n0\r\n\r\n",
        small_limits()
    )));
    // A body until close that runs long.
    assert!(is_too_large(parse_with(b"HTTP/1.1 200 OK\r\n\r\n12345678901234567", small_limits())));
    // Exactly at the limits is fine.
    let r = parse_with(b"HTTP/1.1 200 OK\r\nA: 1\r\nB: 2\r\nC: 3\r\n\r\n1234567890123456", small_limits()).unwrap();
    assert_eq!(r.body.len(), 16);
}

#[test]
fn line_limit_counts_without_the_line_break() {
    let line = b"0123456789\r\n";
    assert_eq!(read_line(&mut Cursor::new(line.to_vec()), 10).unwrap(), Some(b"0123456789".to_vec()));
    assert!(read_line(&mut Cursor::new(line.to_vec()), 9).is_err());
    // A line split across many small reads.
    let mut reader = BufReader::with_capacity(3, Cursor::new(line.to_vec()));
    assert_eq!(read_line(&mut reader, 10).unwrap(), Some(b"0123456789".to_vec()));
    let mut reader = BufReader::with_capacity(3, Cursor::new(line.to_vec()));
    assert!(read_line(&mut reader, 9).is_err());
}

#[test]
fn reads_through_tiny_buffers() {
    let bytes = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n".to_vec();
    let mut reader = BufReader::with_capacity(1, Cursor::new(bytes));
    let r = read_response(&mut reader, &Limits::default_limits(), false).unwrap();
    assert_eq!(r.text(), Some("Wikipedia"));
}

// Connections over an in-memory stream.

/// A stream that reads canned bytes and records what is written.
struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.input.read(buffer)
    }
}

impl Write for Duplex {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn connection_carries_several_requests() {
    let replies = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\none\
                    HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\ntwo\r\n0\r\n\r\n\
                    HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 5\r\n\r\nthree"
        .to_vec();
    let stream = Duplex { input: Cursor::new(replies), output: Vec::new() };
    let mut connection = Connection::new(stream, "api", Limits::default_limits());
    assert_eq!(connection.send(&Request::get("/1")).unwrap().text(), Some("one"));
    assert!(connection.is_usable());
    assert_eq!(connection.send(&Request::get("/2")).unwrap().text(), Some("two"));
    assert_eq!(connection.send(&Request::get("/3")).unwrap().text(), Some("three"));
    assert!(!connection.is_usable());
    match connection.send(&Request::get("/4")) {
        Err(Error::ClosedBeforeResponse) => {}
        _ => panic!("sent on a closed connection"),
    }
    let written = text(&connection.into_inner().output);
    assert_eq!(written.matches("Host: api\r\n").count(), 3);
    assert!(written.starts_with("GET /1 HTTP/1.1\r\n"));
    assert!(written.contains("GET /3 HTTP/1.1\r\n"));
    assert!(!written.contains("GET /4"));
}

#[test]
fn connection_is_unusable_after_an_error() {
    let stream = Duplex { input: Cursor::new(b"HTTP/9 nope\r\n\r\n".to_vec()), output: Vec::new() };
    let mut connection = Connection::new(stream, "api", Limits::default_limits());
    assert!(connection.send(&Request::get("/")).is_err());
    assert!(!connection.is_usable());
}

// The client over real sockets on localhost.

/// Reads one request head and its Content-Length body; returns the head and the body.
fn read_request(reader: &mut BufReader<TcpStream>) -> Option<(String, Vec<u8>)> {
    let mut head = String::new();
    let mut length = 0;
    loop {
        let line = read_line(reader, 8192).ok()??;
        let line = String::from_utf8(line).unwrap();
        if line.is_empty() {
            break;
        }
        let lowered = line.to_ascii_lowercase();
        if lowered.starts_with("content-length: ") {
            length = lowered["content-length: ".len()..].parse::<usize>().unwrap();
        }
        head.push_str(&line);
        head.push('\n');
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok()?;
    Some((head, body))
}

/// A server that answers each accepted connection's requests from `replies`, in order,
/// with each element listing the replies for one connection. It echoes the request body.
fn serve(replies: Vec<Vec<&'static str>>) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let mut seen = Vec::new();
        for connection_replies in replies.into_iter() {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut writer = stream;
            for reply in connection_replies.into_iter() {
                let (head, body) = match read_request(&mut reader) {
                    Some(request) => request,
                    None => break,
                };
                seen.push(head);
                let mut out = Vec::new();
                out.extend_from_slice(reply.replace("{len}", &body.len().to_string()).as_bytes());
                out.extend_from_slice(&body);
                writer.write_all(&out).unwrap();
            }
            // Dropping the stream closes this connection.
        }
        seen
    });
    (port, handle)
}

const ECHO: &str = "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n";
const ECHO_CLOSE: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n";

#[test]
fn client_reuses_a_keep_alive_connection() {
    let (port, server) = serve(vec![vec![ECHO, ECHO, ECHO]]);
    let mut client = Client::new("127.0.0.1", port);
    for i in 0..3 {
        let body = format!("{{\"n\":{}}}", i);
        let r = client.post("/bot1:A/echo", "application/json", body.clone().into_bytes()).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.text(), Some(body.as_str()));
    }
    client.close();
    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen[0].starts_with("POST /bot1:A/echo HTTP/1.1\n"));
    assert!(seen[0].contains(&format!("Host: 127.0.0.1:{}\n", port)));
}

#[test]
fn client_reconnects_after_close() {
    // The first connection closes after one reply; the client opens a second.
    let (port, server) = serve(vec![vec![ECHO_CLOSE], vec![ECHO]]);
    let mut client = Client::new("127.0.0.1", port);
    assert_eq!(client.post("/a", "text/plain", b"first".to_vec()).unwrap().text(), Some("first"));
    assert_eq!(client.post("/b", "text/plain", b"second".to_vec()).unwrap().text(), Some("second"));
    client.close();
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn client_retries_once_on_a_stale_connection() {
    // The first connection answers once and then closes without saying so, as an idle
    // keep-alive connection does. The retry lands on the second connection.
    let (port, server) = serve(vec![vec![ECHO], vec![ECHO]]);
    let mut client = Client::new("127.0.0.1", port);
    assert_eq!(client.get("/one").unwrap().status, 200);
    // Wait until the server has closed the first connection and is accepting again.
    thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(client.get("/two").unwrap().status, 200);
    client.close();
    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].starts_with("GET /two HTTP/1.1\n"));
}

#[test]
fn client_reports_a_refused_connection() {
    // Bind and drop a listener to find a port that is very likely closed.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let mut client = Client::new("127.0.0.1", port);
    match client.get("/") {
        Err(Error::Io(_)) => {}
        other => panic!("{:?}", other),
    }
}

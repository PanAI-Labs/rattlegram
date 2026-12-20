use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

use json::{Object, Value};

use crate::bot::decode_envelope;
use crate::{ApiError, Bot, Error, User};

const TOKEN: &str = "123456789:AAH-test_TOKEN";

fn api_error(result: Result<Value, Error>) -> ApiError {
    match result {
        Err(Error::Api(e)) => e,
        other => panic!("expected an API error, got {:?}", other),
    }
}

fn is_bad_response(result: Result<Value, Error>) -> bool {
    match result {
        Err(Error::BadResponse(_)) => true,
        _ => false,
    }
}

// The envelope.

#[test]
fn ok_envelope_gives_the_result() {
    let result = decode_envelope(200, br#"{"ok":true,"result":{"id":1}}"#).unwrap();
    assert_eq!(result.get("id").unwrap().as_i64(), Some(1));
    assert_eq!(decode_envelope(200, br#"{"ok":true,"result":true}"#).unwrap(), Value::Bool(true));
}

#[test]
fn error_envelope_gives_an_api_error() {
    let e = api_error(decode_envelope(401, br#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#));
    assert_eq!(e.error_code, 401);
    assert_eq!(e.description, "Unauthorized");
    assert_eq!(e.retry_after, None);
}

#[test]
fn error_envelope_parameters() {
    let e = api_error(decode_envelope(
        429,
        br#"{"ok":false,"error_code":429,"description":"Too Many Requests: retry after 7","parameters":{"retry_after":7}}"#,
    ));
    assert_eq!(e.retry_after, Some(7));
    let e = api_error(decode_envelope(
        400,
        br#"{"ok":false,"error_code":400,"description":"Bad Request: group chat was upgraded to a supergroup chat","parameters":{"migrate_to_chat_id":-1001234567890}}"#,
    ));
    assert_eq!(e.migrate_to_chat_id, Some(-1001234567890));
}

#[test]
fn error_code_falls_back_to_the_http_status() {
    let e = api_error(decode_envelope(404, br#"{"ok":false}"#));
    assert_eq!(e.error_code, 404);
    assert_eq!(e.description, "");
}

#[test]
fn non_json_error_page() {
    let e = api_error(decode_envelope(502, b"<html>Bad Gateway</html>"));
    assert_eq!(e.error_code, 502);
    match decode_envelope(200, b"<html>") {
        Err(Error::Json(_)) => {}
        other => panic!("{:?}", other),
    }
}

#[test]
fn malformed_envelopes() {
    assert!(is_bad_response(decode_envelope(200, b"[]")));
    assert!(is_bad_response(decode_envelope(200, br#"{"result":1}"#)));
    assert!(is_bad_response(decode_envelope(200, br#"{"ok":"yes","result":1}"#)));
    assert!(is_bad_response(decode_envelope(200, br#"{"ok":true}"#)));
    assert!(is_bad_response(decode_envelope(400, br#"{"ok":false,"error_code":"400"}"#)));
}

// Users.

#[test]
fn decodes_a_get_me_user() {
    let value = json::parse(
        r#"{"id":123456789,"is_bot":true,"first_name":"Rattle","username":"rattlegram_bot",
            "can_join_groups":true,"can_read_all_group_messages":false,"supports_inline_queries":false,
            "can_connect_to_business":false,"has_main_web_app":false,"some_future_field":{"x":1}}"#,
    )
    .unwrap();
    let user = User::from_json(&value).unwrap();
    assert_eq!(user.id, 123456789);
    assert!(user.is_bot);
    assert_eq!(user.first_name, "Rattle");
    assert_eq!(user.username.as_deref(), Some("rattlegram_bot"));
    assert_eq!(user.last_name, None);
    assert_eq!(user.can_join_groups, Some(true));
    assert_eq!(user.can_read_all_group_messages, Some(false));
    assert_eq!(user.is_premium, None);
}

#[test]
fn decodes_a_person_with_nulls() {
    let value = json::parse(
        r#"{"id":7000000001,"is_bot":false,"first_name":"Анна","last_name":null,"language_code":"ru","is_premium":true}"#,
    )
    .unwrap();
    let user = User::from_json(&value).unwrap();
    assert_eq!(user.id, 7000000001);
    assert_eq!(user.first_name, "Анна");
    assert_eq!(user.last_name, None);
    assert_eq!(user.language_code.as_deref(), Some("ru"));
    assert_eq!(user.is_premium, Some(true));
}

#[test]
fn refuses_bad_users() {
    let bad = [
        r#"[]"#,
        r#"{"is_bot":true,"first_name":"A"}"#,
        r#"{"id":"1","is_bot":true,"first_name":"A"}"#,
        r#"{"id":1.5,"is_bot":true,"first_name":"A"}"#,
        r#"{"id":1,"first_name":"A"}"#,
        r#"{"id":1,"is_bot":true}"#,
        r#"{"id":1,"is_bot":true,"first_name":"A","username":5}"#,
        r#"{"id":1,"is_bot":true,"first_name":"A","is_premium":"no"}"#,
    ];
    for text in bad.iter() {
        match User::from_json(&json::parse(text).unwrap()) {
            Err(Error::BadResponse(_)) => {}
            other => panic!("accepted {}: {:?}", text, other),
        }
    }
}

// The bot.

#[test]
fn tokens_are_checked() {
    assert!(Bot::with_server(TOKEN, "127.0.0.1", 8081).is_some());
    assert!(Bot::with_server("", "127.0.0.1", 8081).is_none());
    assert!(Bot::with_server("123:abc/../x", "127.0.0.1", 8081).is_none());
    assert!(Bot::with_server("123:abc def", "127.0.0.1", 8081).is_none());
    assert!(Bot::with_server("123:abc?x=1", "127.0.0.1", 8081).is_none());
}

#[test]
#[should_panic]
fn new_panics_on_a_bad_token() {
    let _ = Bot::new("not a token");
}

#[test]
fn bot_id_comes_from_the_token() {
    assert_eq!(Bot::new(TOKEN).id(), Some(123456789));
    assert_eq!(Bot::new("abc:def").id(), None);
}

/// One request that the fake server saw.
struct Seen {
    request_line: String,
    headers: Vec<String>,
    body: String,
}

/// A fake Bot API server that answers `replies` in order on one keep-alive connection, each
/// with the given status and JSON body, and returns what it was sent.
fn fake_server(replies: Vec<(u16, &'static str)>) -> (u16, thread::JoinHandle<Vec<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut writer = stream;
        let mut seen = Vec::new();
        for reply in replies.into_iter() {
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            let mut headers = Vec::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let line = line.trim_end().to_string();
                if line.is_empty() {
                    break;
                }
                let lowered = line.to_ascii_lowercase();
                if lowered.starts_with("content-length: ") {
                    length = lowered["content-length: ".len()..].parse::<usize>().unwrap();
                }
                headers.push(line);
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body).unwrap();
            seen.push(Seen {
                request_line: request_line.trim_end().to_string(),
                headers,
                body: String::from_utf8(body).unwrap(),
            });
            let reason = if reply.0 == 200 { "OK" } else { "Error" };
            let response = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                reply.0,
                reason,
                reply.1.len(),
                reply.1
            );
            writer.write_all(response.as_bytes()).unwrap();
        }
        seen
    });
    (port, handle)
}

#[test]
fn get_me_against_a_fake_server() {
    let (port, server) = fake_server(vec![(
        200,
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"first_name":"Rattle","username":"rattlegram_bot","can_join_groups":true,"can_read_all_group_messages":false,"supports_inline_queries":false}}"#,
    )]);
    let mut bot = Bot::with_server(TOKEN, "127.0.0.1", port).unwrap();
    let me = bot.get_me().unwrap();
    assert_eq!(me.id, 123456789);
    assert_eq!(me.username.as_deref(), Some("rattlegram_bot"));
    drop(bot);

    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].request_line, format!("POST /bot{}/getMe HTTP/1.1", TOKEN));
    assert!(seen[0].headers.contains(&"Content-Type: application/json".to_string()));
    assert!(seen[0].headers.contains(&format!("Host: 127.0.0.1:{}", port)));
    assert_eq!(seen[0].body, "{}");
}

#[test]
fn calls_reuse_the_connection_and_report_api_errors() {
    let (port, server) = fake_server(vec![
        (200, r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"A"}}"#),
        (400, r#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#),
        (200, r#"{"ok":true,"result":true}"#),
    ]);
    let mut bot = Bot::with_server(TOKEN, "127.0.0.1", port).unwrap();
    assert_eq!(bot.get_me().unwrap().id, 1);

    let mut params = Object::new();
    params.insert("chat_id".to_string(), Value::from_i64(-1001234567890));
    params.insert("text".to_string(), Value::from_str("hi \"there\""));
    match bot.call("sendMessage", &params) {
        Err(Error::Api(e)) => {
            assert_eq!(e.error_code, 400);
            assert_eq!(e.description, "Bad Request: chat not found");
        }
        other => panic!("{:?}", other),
    }
    assert_eq!(bot.call("close", &Object::new()).unwrap(), Value::Bool(true));
    drop(bot);

    // All three went over the one connection that the fake server accepted.
    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[1].request_line, format!("POST /bot{}/sendMessage HTTP/1.1", TOKEN));
    assert_eq!(seen[1].body, r#"{"chat_id":-1001234567890,"text":"hi \"there\""}"#);
    assert_eq!(seen[2].request_line, format!("POST /bot{}/close HTTP/1.1", TOKEN));
}

#[test]
fn no_server_is_an_http_error() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let mut bot = Bot::with_server(TOKEN, "127.0.0.1", port).unwrap();
    match bot.get_me() {
        Err(Error::Http(_)) => {}
        other => panic!("{:?}", other),
    }
}

#[test]
fn api_errors_show_code_and_description() {
    let e = Error::Api(ApiError {
        error_code: 401,
        description: "Unauthorized".to_string(),
        retry_after: None,
        migrate_to_chat_id: None,
    });
    assert_eq!(e.to_string(), "Bot API error 401: Unauthorized");
}

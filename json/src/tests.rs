use crate::{parse, parse_bytes, to_string, ErrorKind, Number, Object, Value, MAX_DEPTH};

fn kind(text: &str) -> ErrorKind {
    match parse(text) {
        Ok(_) => panic!("parsed invalid JSON"),
        Err(e) => e.kind,
    }
}

fn round_trip(text: &str) -> String {
    to_string(&parse(text).unwrap())
}

#[test]
fn literals() {
    assert_eq!(parse("null").unwrap(), Value::Null);
    assert_eq!(parse("true").unwrap(), Value::Bool(true));
    assert_eq!(parse(" \t\r\nfalse \n").unwrap(), Value::Bool(false));
}

#[test]
fn integers_stay_exact() {
    assert_eq!(parse("0").unwrap(), Value::from_i64(0));
    assert_eq!(parse("-0").unwrap(), Value::from_i64(0));
    assert_eq!(parse("42").unwrap(), Value::from_i64(42));
    // A typical Telegram supergroup id needs more than 32 bits.
    assert_eq!(parse("-1001234567890").unwrap().as_i64(), Some(-1001234567890));
    assert_eq!(parse("9223372036854775807").unwrap().as_i64(), Some(i64::MAX));
    assert_eq!(parse("-9223372036854775808").unwrap().as_i64(), Some(i64::MIN));
}

#[test]
fn large_integers_become_floats() {
    match parse("9223372036854775808").unwrap() {
        Value::Number(Number::Float(f)) => assert!(f > 9.2e18),
        _ => panic!("expected a float"),
    }
}

#[test]
fn floats() {
    assert_eq!(parse("1.5").unwrap(), Value::from_f64(1.5));
    assert_eq!(parse("-0.25").unwrap(), Value::from_f64(-0.25));
    assert_eq!(parse("1e3").unwrap(), Value::from_f64(1000.0));
    assert_eq!(parse("2.5E-1").unwrap(), Value::from_f64(0.25));
    assert_eq!(parse("1E+2").unwrap().as_f64(), Some(100.0));
    assert_eq!(parse("3.0").unwrap().as_i64(), Some(3));
    assert_eq!(parse("3.5").unwrap().as_i64(), None);
}

#[test]
fn bad_numbers() {
    assert_eq!(kind("01"), ErrorKind::InvalidNumber);
    assert_eq!(kind("-"), ErrorKind::InvalidNumber);
    assert_eq!(kind("1."), ErrorKind::InvalidNumber);
    assert_eq!(kind("1e"), ErrorKind::InvalidNumber);
    assert_eq!(kind("1e+"), ErrorKind::InvalidNumber);
    assert_eq!(kind(".5"), ErrorKind::UnexpectedByte(b'.'));
    assert_eq!(kind("+1"), ErrorKind::UnexpectedByte(b'+'));
}

#[test]
fn strings_and_escapes() {
    assert_eq!(parse("\"\"").unwrap(), Value::from_str(""));
    assert_eq!(parse("\"hello\"").unwrap(), Value::from_str("hello"));
    assert_eq!(
        parse(r#""a\"b\\c\/d\be\ff\ng\rh\ti""#).unwrap(),
        Value::from_str("a\"b\\c/d\u{8}e\u{c}f\ng\rh\ti")
    );
    assert_eq!(parse(r#""\u0041\u00e9\u4e2d""#).unwrap(), Value::from_str("Aé中"));
    // A surrogate pair: U+1F600.
    assert_eq!(parse(r#""\ud83d\ude00""#).unwrap(), Value::from_str("\u{1F600}"));
    // Raw UTF-8 passes through.
    assert_eq!(parse("\"Привет 👋\"").unwrap(), Value::from_str("Привет 👋"));
}

#[test]
fn bad_strings() {
    assert_eq!(kind("\"abc"), ErrorKind::UnexpectedEnd);
    assert_eq!(kind("\"a\nb\""), ErrorKind::ControlCharacter);
    assert_eq!(kind(r#""\x""#), ErrorKind::InvalidEscape);
    assert_eq!(kind(r#""\u12g4""#), ErrorKind::InvalidUnicode);
    assert_eq!(kind(r#""\ud83d""#), ErrorKind::InvalidUnicode);
    assert_eq!(kind(r#""\ud83d\u0041""#), ErrorKind::InvalidUnicode);
    assert_eq!(kind(r#""\ude00""#), ErrorKind::InvalidUnicode);
    assert_eq!(kind("\"\\"), ErrorKind::UnexpectedEnd);
}

#[test]
fn invalid_utf8() {
    let e = parse_bytes(b"\"ab\xff\"").unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidUtf8);
    assert_eq!(e.offset, 3);
}

#[test]
fn arrays() {
    assert_eq!(parse("[]").unwrap(), Value::Array(Vec::new()));
    assert_eq!(parse("[ ]").unwrap(), Value::Array(Vec::new()));
    let v = parse("[1, \"two\", [true, null]]").unwrap();
    assert_eq!(v.at(0).unwrap().as_i64(), Some(1));
    assert_eq!(v.at(1).unwrap().as_str(), Some("two"));
    assert_eq!(v.at(2).unwrap().at(0).unwrap().as_bool(), Some(true));
    assert!(v.at(2).unwrap().at(1).unwrap().is_null());
    assert!(v.at(3).is_none());
}

#[test]
fn objects() {
    let v = parse(r#"{"ok": true, "result": {"id": 123456789, "is_bot": true, "first_name": "Rattle"}}"#)
        .unwrap();
    assert_eq!(v.get("ok").unwrap().as_bool(), Some(true));
    let me = v.get("result").unwrap();
    assert_eq!(me.get("id").unwrap().as_i64(), Some(123456789));
    assert_eq!(me.get("first_name").unwrap().as_str(), Some("Rattle"));
    assert!(me.get("username").is_none());
    // Keys keep their order.
    let keys: Vec<&str> = me.as_object().unwrap().entries().iter().map(|e| e.0.as_str()).collect();
    assert_eq!(keys, vec!["id", "is_bot", "first_name"]);
}

#[test]
fn duplicate_keys_keep_the_last() {
    let v = parse(r#"{"a": 1, "b": 2, "a": 3}"#).unwrap();
    let object = v.as_object().unwrap();
    assert_eq!(object.len(), 2);
    assert_eq!(object.get("a").unwrap().as_i64(), Some(3));
}

#[test]
fn bad_structure() {
    assert_eq!(kind(""), ErrorKind::UnexpectedEnd);
    assert_eq!(kind("   "), ErrorKind::UnexpectedEnd);
    assert_eq!(kind("[1, 2"), ErrorKind::UnexpectedEnd);
    assert_eq!(kind("[1, 2,]"), ErrorKind::UnexpectedByte(b']'));
    assert_eq!(kind("[1 2]"), ErrorKind::UnexpectedByte(b'2'));
    assert_eq!(kind("{\"a\" 1}"), ErrorKind::UnexpectedByte(b'1'));
    assert_eq!(kind("{a: 1}"), ErrorKind::UnexpectedByte(b'a'));
    assert_eq!(kind("{\"a\": 1,}"), ErrorKind::UnexpectedByte(b'}'));
    assert_eq!(kind("nul"), ErrorKind::UnexpectedEnd);
    assert_eq!(kind("nulL"), ErrorKind::UnexpectedByte(b'L'));
    assert_eq!(kind("true false"), ErrorKind::TrailingCharacters);
    assert_eq!(kind("{} x"), ErrorKind::TrailingCharacters);
}

#[test]
fn error_offsets() {
    assert_eq!(parse("[1, x]").unwrap_err().offset, 4);
    assert_eq!(parse("{\"a\":01}").unwrap_err().offset, 5);
}

#[test]
fn nesting_limit() {
    let mut ok = String::new();
    let mut i = 0;
    while i < MAX_DEPTH {
        ok.push('[');
        i += 1;
    }
    i = 0;
    while i < MAX_DEPTH {
        ok.push(']');
        i += 1;
    }
    assert!(parse(&ok).is_ok());

    let mut deep = String::from("[");
    deep.push_str(&ok);
    deep.push(']');
    assert_eq!(kind(&deep), ErrorKind::TooDeep);

    // Far deeper input fails fast instead of overflowing the stack.
    let mut hostile = String::new();
    i = 0;
    while i < 100000 {
        hostile.push_str("{\"a\":");
        i += 1;
    }
    assert_eq!(kind(&hostile), ErrorKind::TooDeep);
}

#[test]
fn serialize_compact() {
    let mut object = Object::new();
    object.insert("chat_id".to_string(), Value::from_i64(-1001234567890));
    object.insert("text".to_string(), Value::from_str("hi \"there\"\n"));
    object.insert("disable_notification".to_string(), Value::Bool(false));
    object.insert("reply_markup".to_string(), Value::Null);
    object.insert("scores".to_string(), Value::Array(vec![Value::from_f64(1.5), Value::from_f64(2.0)]));
    assert_eq!(
        to_string(&Value::Object(object)),
        r#"{"chat_id":-1001234567890,"text":"hi \"there\"\n","disable_notification":false,"reply_markup":null,"scores":[1.5,2.0]}"#
    );
}

#[test]
fn serialize_escapes_control_characters() {
    assert_eq!(to_string(&Value::from_str("a\u{1}b\u{1f}")), r#""a\u0001b\u001f""#);
    assert_eq!(to_string(&Value::from_str("\u{8}\u{c}\t\r\\")), r#""\b\f\t\r\\""#);
    assert_eq!(to_string(&Value::from_str("中文 👋")), "\"中文 👋\"");
}

#[test]
fn serialize_odd_floats() {
    assert_eq!(to_string(&Value::from_f64(f64::NAN)), "null");
    assert_eq!(to_string(&Value::from_f64(f64::INFINITY)), "null");
    assert_eq!(to_string(&Value::from_f64(-3.0)), "-3.0");
}

#[test]
fn round_trips() {
    let samples = [
        "null",
        "[1,-2,3.25,\"x\"]",
        r#"{"a":{"b":[{},[],""]},"c":"\u0000"}"#,
        r#"{"emoji":"👋","ru":"Привет","quote":"\"","slash":"\\"}"#,
    ];
    for text in samples.iter() {
        let once = round_trip(text);
        assert_eq!(round_trip(&once), once);
        assert_eq!(parse(&once).unwrap(), parse(text).unwrap());
    }
}

#[test]
fn object_editing() {
    let mut object = Object::new();
    assert!(object.is_empty());
    assert_eq!(object.insert("a".to_string(), Value::from_i64(1)), None);
    assert_eq!(object.insert("b".to_string(), Value::from_i64(2)), None);
    assert_eq!(object.insert("a".to_string(), Value::from_i64(3)), Some(Value::from_i64(1)));
    assert_eq!(object.len(), 2);
    assert!(object.contains_key("b"));
    *object.get_mut("b").unwrap() = Value::Null;
    assert_eq!(object.remove("b"), Some(Value::Null));
    assert_eq!(object.remove("b"), None);
    assert_eq!(to_string(&Value::Object(object)), r#"{"a":3}"#);
}

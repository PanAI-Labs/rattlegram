//! Byte-level helpers shared by the request writer and the response parser.

/// Whether `a` and `b` are equal, ignoring ASCII case.
pub fn eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if lower(a[i]) != lower(b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `bytes` starts with `prefix`, byte for byte.
pub fn starts_with(bytes: &[u8], prefix: &[u8]) -> bool {
    if bytes.len() < prefix.len() {
        return false;
    }
    let mut i = 0;
    while i < prefix.len() {
        if bytes[i] != prefix[i] {
            return false;
        }
        i += 1;
    }
    true
}

pub fn lower(b: u8) -> u8 {
    if b >= b'A' && b <= b'Z' {
        b + 32
    } else {
        b
    }
}

/// Whether `b` may appear in a header name (RFC 9110's `tchar`).
pub fn is_token_byte(b: u8) -> bool {
    match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => true,
        b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`'
        | b'|' | b'~' => true,
        _ => false,
    }
}

pub fn is_token(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    for b in bytes.iter() {
        if !is_token_byte(*b) {
            return false;
        }
    }
    true
}

/// `bytes` without leading and trailing spaces and tabs.
pub fn trim(bytes: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && (bytes[start] == b' ' || bytes[start] == b'\t') {
        start += 1;
    }
    while end > start && (bytes[end - 1] == b' ' || bytes[end - 1] == b'\t') {
        end -= 1;
    }
    &bytes[start..end]
}

/// Whether the comma-separated list `list` has `token`, ignoring case, as in
/// `Connection: keep-alive, close` or `Transfer-Encoding: gzip, chunked`.
pub fn list_has(list: &[u8], token: &[u8]) -> bool {
    let mut start = 0;
    let mut i = 0;
    while i <= list.len() {
        if i == list.len() || list[i] == b',' {
            if eq_ignore_case(trim(&list[start..i]), token) {
                return true;
            }
            start = i + 1;
        }
        i += 1;
    }
    false
}

/// The last comma-separated element of `list`, trimmed.
pub fn list_last(list: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut i = 0;
    while i < list.len() {
        if list[i] == b',' {
            start = i + 1;
        }
        i += 1;
    }
    trim(&list[start..])
}

/// A decimal number with no sign, or `None` if it's empty, has another byte, or overflows.
pub fn parse_decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut n: u64 = 0;
    for b in bytes.iter() {
        if *b < b'0' || *b > b'9' {
            return None;
        }
        n = n.checked_mul(10)?.checked_add((*b - b'0') as u64)?;
    }
    Some(n)
}

/// A hexadecimal number, as a chunk size is written, or `None`.
pub fn parse_hex(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut n: u64 = 0;
    for b in bytes.iter() {
        let digit = match *b {
            b'0'..=b'9' => *b - b'0',
            b'a'..=b'f' => *b - b'a' + 10,
            b'A'..=b'F' => *b - b'A' + 10,
            _ => return None,
        };
        n = n.checked_mul(16)?.checked_add(digit as u64)?;
    }
    Some(n)
}

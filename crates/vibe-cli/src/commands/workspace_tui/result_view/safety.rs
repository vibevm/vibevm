//! Fail-closed field projection, not a generic JSON or error formatter.

pub(super) fn safe_text(text: &str) -> String {
    let lower = text.to_lowercase();
    let unsafe_text = text.len() > 240
        || text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        || [
            "token",
            "secret",
            "password",
            "passwd",
            "session",
            "pin",
            "invite",
            "joinchat",
            "key",
            "auth",
            "bearer",
            "://",
            "t.me/",
            "telegram.me/",
            "spot-telegram-",
            "=",
            ":",
            "\\",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
        || text.split_whitespace().any(|word| {
            word.len() > 48 || (word.len() >= 24 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        });
    if unsafe_text {
        "[redacted]".into()
    } else {
        text.to_owned()
    }
}

pub(super) fn alias(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && safe_text(text) == text
}

/// No invite hashes, query strings, fragments, credentials or arbitrary hosts.
pub(super) fn public_url(raw: &str) -> Option<String> {
    let path = raw.strip_prefix("https://t.me/")?;
    let parts: Vec<_> = path.split('/').collect();
    let digits = |s: &str| {
        !s.is_empty()
            && s.len() <= 20
            && s.bytes().all(|b| b.is_ascii_digit())
            && s.parse::<u64>().is_ok_and(|n| n > 0)
    };
    let handle = |s: &str| {
        s.len() >= 5
            && s.len() <= 32
            && s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && ![
                "joinchat",
                "share",
                "proxy",
                "socks",
                "login",
                "addstickers",
            ]
            .contains(&s)
            && safe_text(s) == s
    };
    let valid = match parts.as_slice() {
        [name] => handle(name),
        [name, id] => handle(name) && digits(id),
        ["c", channel, id] => digits(channel) && digits(id),
        _ => false,
    };
    valid.then(|| raw.into())
}

//! Text spellings of Telegram coordinates. Only non-secret targets can be formatted.
const PREFIX: &str = "spot-telegram-";

/// Normalize a text coordinate; the returned string for an invite is private.
pub fn normalize_social_spot_url(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix(PREFIX)?;
    let valid = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
    if rest.is_empty() || !rest.bytes().all(valid) {
        return None;
    }
    if let Some(hash) = rest.strip_prefix("i-") {
        return (!hash.is_empty()).then(|| format!("https://t.me/+{hash}"));
    }
    let mut parts = rest.split('-');
    let first = parts.next()?;
    let mut path = if first == "c" {
        let id = number(parts.next()?)?;
        i64::try_from(id).ok()?;
        format!("c/{id}")
    } else {
        let user = first.to_ascii_lowercase();
        if !(2..=32).contains(&first.len())
            || !first.as_bytes()[0].is_ascii_alphabetic()
            || matches!(
                user.as_str(),
                "joinchat"
                    | "share"
                    | "proxy"
                    | "socks"
                    | "login"
                    | "addstickers"
                    | "addemoji"
                    | "addlist"
                    | "boost"
                    | "invoice"
            )
        {
            return None;
        }
        user
    };
    for (i, part) in parts.enumerate() {
        if i >= 2 {
            return None;
        }
        path.push('/');
        path.push_str(&number(part)?.to_string());
    }
    Some(format!("https://t.me/{path}"))
}
fn number(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|n| *n > 0)
}
/// Format only canonical public or channel-ID URLs. Invites have no printable inverse.
pub fn format_social_telegram_url(canonical_url: &str) -> Option<String> {
    let path = canonical_url.strip_prefix("https://t.me/")?;
    let token = format!("{PREFIX}{}", path.replace('/', "-"));
    (normalize_social_spot_url(&token).as_deref() == Some(canonical_url)
        && !token.starts_with("spot-telegram-i-"))
    .then_some(token)
}

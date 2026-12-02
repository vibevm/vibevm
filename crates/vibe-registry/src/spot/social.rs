//! Text spellings of Telegram coordinates. Only non-secret targets can be formatted.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS");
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SocialLinkKind {
    PublicChat,
    PrivateChannel,
    PrivateInvite,
    Message,
}
/// Explicit conversion result; diagnostic formatting intentionally omits the output token.
pub struct SocialLinkConversion {
    pub kind: SocialLinkKind,
    pub social_link: String,
    pub private_invite: bool,
}
impl std::fmt::Debug for SocialLinkConversion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SocialLinkConversion")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}
pub fn convert_to_social_telegram_link(raw: &str) -> Option<SocialLinkConversion> {
    let raw = raw.trim_ascii();
    if raw
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace() || b == b'\\')
    {
        return None;
    }
    let normalized = normalize_social_spot_url(raw);
    let raw = normalized.as_deref().unwrap_or(raw);
    let canonical = if let Some(query) = raw.strip_prefix("tg://resolve?") {
        let mut domain = None;
        let mut post = None;
        let mut thread = None;
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=')?;
            let dest = match k {
                "domain" => &mut domain,
                "post" => &mut post,
                "thread" => &mut thread,
                _ => return None,
            };
            if dest.replace(v).is_some() {
                return None;
            }
        }
        let user = domain?;
        if !user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        match (thread, post) {
            (None, None) => format!("https://t.me/{user}"),
            (None, Some(p)) => format!("https://t.me/{user}/{}", number(p)?),
            (Some(t), Some(p)) => format!("https://t.me/{user}/{}/{}", number(t)?, number(p)?),
            _ => return None,
        }
    } else if let Some(user) = raw.strip_prefix('@') {
        if !user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        format!("https://t.me/{user}")
    } else if let Some(hash) = raw.strip_prefix("tg://join?invite=") {
        format!("https://t.me/+{hash}")
    } else {
        let (host, path) = raw
            .strip_prefix("https://")
            .unwrap_or(raw)
            .split_once('/')?;
        if !host.eq_ignore_ascii_case("t.me") && !host.eq_ignore_ascii_case("telegram.me") {
            return None;
        }
        format!(
            "https://t.me/{}",
            path.split(['?', '#']).next()?.trim_end_matches('/')
        )
    };
    let path = canonical.strip_prefix("https://t.me/")?;
    let (token, kind) = if let Some(hash) = path
        .strip_prefix('+')
        .or_else(|| path.strip_prefix("joinchat/"))
    {
        (format!("{PREFIX}i-{hash}"), SocialLinkKind::PrivateInvite)
    } else {
        if path.contains('-') || path.is_empty() {
            return None;
        }
        let path = path.to_ascii_lowercase();
        let token = format!("{PREFIX}{}", path.replace('/', "-"));
        let validated = normalize_social_spot_url(&token)?;
        if validated.strip_prefix("https://t.me/") != Some(path.as_str()) {
            return None;
        }
        let kind = if path.starts_with("c/") && path.matches('/').count() == 1 {
            SocialLinkKind::PrivateChannel
        } else if path.contains('/') {
            SocialLinkKind::Message
        } else {
            SocialLinkKind::PublicChat
        };
        (token, kind)
    };
    normalize_social_spot_url(&token)?;
    Some(SocialLinkConversion {
        kind,
        private_invite: kind == SocialLinkKind::PrivateInvite,
        social_link: token,
    })
}

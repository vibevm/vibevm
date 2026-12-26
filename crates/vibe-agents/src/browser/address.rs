#![deny(unsafe_code)]
use super::Error::{self, InvalidAddress};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct AddressBar {
    pub text: String,
    pub suggestions: Vec<String>,
    highlight: Option<usize>,
}
impl AddressBar {
    pub fn new(url: &str, history: &[String]) -> Self {
        let mut suggestions = vec![];
        for s in history.iter().rev() {
            if !suggestions.contains(s) {
                suggestions.push(s.clone())
            }
        }
        Self {
            text: url.into(),
            suggestions,
            highlight: None,
        }
    }
    pub fn selected(&self) -> &str {
        self.highlight
            .and_then(|i| self.suggestions.get(i))
            .unwrap_or(&self.text)
    }
    pub fn step(&mut self, prev: bool) {
        let n = self.suggestions.len();
        if n > 0 {
            self.highlight = Some(if prev {
                (self.highlight.unwrap_or(0) + n - 1) % n
            } else {
                (self.highlight.unwrap_or(n - 1) + 1) % n
            })
        }
    }
    pub fn remove(&mut self) -> Option<String> {
        self.highlight.take().map(|i| self.suggestions.remove(i))
    }
}
fn search(input: &str, engine: &str) -> String {
    let q: String = input.bytes().map(|b| format!("%{b:02X}")).collect();
    let base = match engine.to_ascii_lowercase().as_str() {
        "duckduckgo" => "https://duckduckgo.com/?q=",
        "bing" => "https://www.bing.com/search?q=",
        "brave" => "https://search.brave.com/search?q=",
        _ => "https://www.google.com/search?q=",
    };
    format!("{base}{q}")
}
/// Typed addresses alone can fall back to a search. Never search an explicit URL.
pub fn normalize(input: &str, typed: bool) -> Result<String, Error> {
    normalize_with(input, typed, "")
}
pub fn normalize_with(input: &str, typed: bool, engine: &str) -> Result<String, Error> {
    if input.chars().any(char::is_control) || input.contains('\\') {
        return Err(InvalidAddress);
    }
    let input = input.trim();
    if input == "about:blank" {
        return Ok(input.into());
    }
    let (scheme, rest) = match input.split_once("://") {
        Some((s, r)) if matches!(s, "http" | "https") => (Some(s), r),
        Some(_) => return Err(InvalidAddress),
        None => (None, input),
    };
    if rest.contains(char::is_whitespace) {
        return if typed && scheme.is_none() && !input.contains(':') {
            Ok(search(input, engine))
        } else {
            Err(InvalidAddress)
        };
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let (user, hostport) = authority
        .rsplit_once('@')
        .map_or(("", authority), |(u, h)| (&authority[..=u.len()], h));
    if user.contains([':', '%']) || user.matches('@').count() > 1 {
        return Err(InvalidAddress);
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !hostport.ends_with(']') => {
            (h, Some(p.parse::<u16>().map_err(|_| InvalidAddress)?))
        }
        _ => (hostport, None),
    };
    let host = host.to_ascii_lowercase();
    let single = !host.contains('.');
    let local = host == "localhost" || host.ends_with(".local") || host.ends_with(".localhost");
    let dev = if let Some(v6) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        v6.parse::<std::net::Ipv6Addr>()
            .map_err(|_| InvalidAddress)?
            .is_loopback()
    } else {
        let numeric = host
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
        let loopback = numeric && host.starts_with("127.");
        if typed
            && scheme.is_none()
            && port.is_none()
            && end == rest.len()
            && (!host.is_ascii() || numeric && !loopback && host.split('.').count() < 4)
        {
            return Ok(search(input, engine));
        }
        if numeric
            && (host.split('.').count() > 4 || host.split('.').any(|p| p.parse::<u8>().is_err()))
        {
            return Err(InvalidAddress);
        }
        let underscore = local || (typed || scheme.is_some()) && port.is_some() && single;
        for label in host.split('.') {
            if label.is_empty()
                || label.len() > 63
                || !label.as_bytes()[0].is_ascii_alphanumeric()
                || !label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || underscore && b == b'_')
            {
                return Err(InvalidAddress);
            }
        }
        if typed && scheme.is_none() && single && !local && port.is_none() && end == rest.len() {
            return Ok(search(input, engine));
        }
        (local || loopback || single && port.is_some())
            && (!host.contains('_') || typed && port.is_some())
    };
    let scheme = scheme.unwrap_or(if dev && port != Some(443) {
        "http"
    } else {
        "https"
    });
    let p = match (scheme, port) {
        ("http", Some(80)) | ("https", Some(443)) | (_, None) => String::new(),
        (_, Some(p)) => format!(":{p}"),
    };
    let suffix = if host.contains('_') && end == rest.len() {
        "/"
    } else {
        &rest[end..]
    };
    Ok(format!("{scheme}://{user}{host}{p}{suffix}"))
}

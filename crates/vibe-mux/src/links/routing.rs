#![deny(unsafe_code)]
pub const KEYS: [&str; 4] = [
    "SET-BROWSER-LINK-ROUTING",
    "SET-BROWSER-LINK-PLACEMENT",
    "SET-BROWSER-LINK-ROUTING-BACKGROUND",
    "SET-BROWSER-LINK-ROUTING-MODIFIER-INVERTS",
];
#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Placement {
    #[default]
    Split,
    Tab,
}
#[derive(Default)]
pub struct Preferences {
    pub embedded: bool,
    pub placement: Placement,
    pub background: bool,
    pub invert: bool,
}
pub enum Destination {
    System,
    Embedded(Placement, bool),
}
impl Preferences {
    pub fn destination(
        &self,
        available: bool,
        sign_in: bool,
        same_owner: bool,
        shift: bool,
    ) -> Destination {
        let enabled = if shift {
            self.invert && !self.embedded
        } else {
            self.embedded
        };
        if enabled && available && !sign_in && same_owner {
            Destination::Embedded(self.placement, self.background)
        } else {
            Destination::System
        }
    }
}
pub const INVALID: &str = "Ссылка mailto не открыта: недопустимый адрес";
pub fn mailto(s: &str) -> Result<&str, &'static str> {
    let raw = s.strip_prefix("mailto:").ok_or(INVALID)?;
    let bad = |c: char| c.is_control() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '\\');
    if s.chars().count() > 2048 || s.chars().any(|c| bad(c) || c.is_whitespace() || c == '#') {
        return Err(INVALID);
    }
    for (i, _) in s.match_indices('%') {
        let b = u8::from_str_radix(s.get(i + 1..i + 3).ok_or(INVALID)?, 16).map_err(|_| INVALID)?;
        if b.is_ascii() && bad(b as char) {
            return Err(INVALID);
        }
    }
    let address = if let Some((a, q)) = raw.split_once('?') {
        for item in q.split('&') {
            if !matches!(item.split_once('='), Some(("subject" | "body", _))) {
                return Err(INVALID);
            }
        }
        a
    } else {
        raw
    };
    let (local, domain) = address.split_once('@').ok_or(INVALID)?;
    let valid = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
    if local.is_empty()
        || domain.is_empty()
        || !local.chars().all(|c| valid(c) || c == '+')
        || !domain.chars().all(valid)
    {
        return Err(INVALID);
    }
    Ok(s)
}
#[test]
fn mail() {
    assert!(mailto("mailto:a+b@example.org?subject=Hi%20there&body=ok").is_ok());
    for bad in [
        "//a@b",
        "a@b#",
        "a@b?cc=x",
        "a@b?body=%0d",
        "a@b?body=%27",
        "a@b?body=%3C",
        "a@b c",
        "a@b,c@d",
    ] {
        assert_eq!(mailto(&format!("mailto:{bad}")), Err(INVALID));
    }
}

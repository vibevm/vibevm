use super::{Key, KeyCode, KeyModifiers as Mods};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid key `{0}`")]
pub struct KeyParseError(pub String);

const NAMED: &[(KeyCode, &str)] = &[
    (KeyCode::DoubleShift, "DoubleShift"),
    (KeyCode::Space, "Space"),
    (KeyCode::Enter, "Enter"),
    (KeyCode::Tab, "Tab"),
    (KeyCode::BackTab, "BackTab"),
    (KeyCode::Esc, "Esc"),
    (KeyCode::Backspace, "Backspace"),
    (KeyCode::Delete, "Delete"),
    (KeyCode::Insert, "Insert"),
    (KeyCode::Home, "Home"),
    (KeyCode::End, "End"),
    (KeyCode::PageUp, "PageUp"),
    (KeyCode::PageDown, "PageDown"),
    (KeyCode::Up, "Up"),
    (KeyCode::Down, "Down"),
    (KeyCode::Left, "Left"),
    (KeyCode::Right, "Right"),
];
const MODS: [(Mods, &str); 3] = [
    (Mods::CTRL, "Ctrl"),
    (Mods::ALT, "Alt"),
    (Mods::SHIFT, "Shift"),
];

// Bare characters retain case. Modified ASCII letters store uppercase iff
// shifted, but display uppercase. Char:hex preserves atypical raw events.
fn canonical(c: char, mods: Mods) -> char {
    if mods == Mods::NONE {
        c
    } else if mods.contains(Mods::SHIFT) {
        c.to_ascii_uppercase()
    } else {
        c.to_ascii_lowercase()
    }
}
impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in MODS {
            if self.mods.contains(flag) {
                write!(f, "{name}+")?;
            }
        }
        match self.code {
            KeyCode::F(n) => write!(f, "F{n}"),
            KeyCode::Char(c)
                if c.is_whitespace() || c.is_control() || canonical(c, self.mods) != c =>
            {
                write!(f, "Char:{:X}", c as u32)
            }
            KeyCode::Char(c) if self.mods != Mods::NONE => write!(f, "{}", c.to_ascii_uppercase()),
            KeyCode::Char(c) => write!(f, "{c}"),
            code => f.write_str(NAMED.iter().find(|(k, _)| *k == code).ok_or(fmt::Error)?.1),
        }
    }
}
fn code(raw: &str, mods: Mods) -> Option<KeyCode> {
    if raw.chars().count() == 1 {
        return Some(KeyCode::Char(canonical(raw.chars().next()?, mods)));
    }
    let lower = raw.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("char:") {
        return Some(KeyCode::Char(char::from_u32(
            u32::from_str_radix(hex, 16).ok()?,
        )?));
    }
    if let Some(n) = lower.strip_prefix('f') {
        return Some(KeyCode::F(n.parse().ok()?));
    }
    NAMED
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(raw))
        .map(|(key, _)| *key)
}
fn token(mut raw: &str) -> Option<Key> {
    let mut mods = Mods::NONE;
    while raw.len() > 1 {
        let (flag, rest) = if let Some(rest) = raw.strip_prefix('^') {
            (Mods::CTRL, rest)
        } else if let Some((prefix, rest)) = raw.split_once(['+', '-']) {
            let flag = if prefix.eq_ignore_ascii_case("c") {
                Mods::CTRL
            } else {
                MODS.iter()
                    .find(|(_, name)| name.eq_ignore_ascii_case(prefix))?
                    .0
            };
            (flag, rest)
        } else {
            break;
        };
        if mods.contains(flag) {
            return None;
        }
        mods = Mods(mods.bits() | flag.bits());
        raw = rest;
    }
    Some(Key::new(code(raw, mods)?).with_mods(mods))
}

pub fn parse_chord(raw: &str) -> Result<Vec<Key>, KeyParseError> {
    let mut words = raw.split_whitespace().peekable();
    let mut keys = Vec::new();
    while let Some(mut word) = words.next() {
        let mut part = String::new();
        loop {
            if (word.eq_ignore_ascii_case("shift") || word.eq_ignore_ascii_case("double"))
                && words.next_if(|w| w.eq_ignore_ascii_case("shift")).is_some()
            {
                part.push_str("DoubleShift");
                break;
            }
            part.push_str(word);
            if !MODS.iter().any(|(_, name)| name.eq_ignore_ascii_case(word)) {
                break;
            }
            part.push('+');
            word = words.next().ok_or_else(|| KeyParseError(raw.into()))?;
        }
        keys.push(token(&part).ok_or(KeyParseError(part))?);
    }
    if keys.is_empty() {
        return Err(KeyParseError(raw.into()));
    }
    Ok(keys)
}
pub fn format_chord(keys: &[Key]) -> String {
    keys.iter()
        .map(Key::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn parse_key_token(raw: &str) -> Result<Key, KeyParseError> {
    match parse_chord(raw)?.as_slice() {
        [key] => Ok(*key),
        _ => Err(KeyParseError(raw.into())),
    }
}
/// Keep ambiguous action words in text search; explicit bindings still parse.
pub fn normalize_key_query(raw: &str) -> Option<Vec<Key>> {
    if raw.trim().eq_ignore_ascii_case("delete") {
        return None;
    }
    parse_chord(raw).ok()
}
impl Key {
    pub fn parse(raw: &str) -> Result<Self, KeyParseError> {
        parse_key_token(raw)
    }
}
impl FromStr for Key {
    type Err = KeyParseError;
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}
impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

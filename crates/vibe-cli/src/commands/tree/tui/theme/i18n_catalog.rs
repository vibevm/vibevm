#![deny(unsafe_code)]
use std::collections::HashMap;
pub const LOCALES: [(&str, &str); 11] = [
    ("en", "English"),
    ("zh", "中文（简体）"),
    ("zh-Hant", "繁體中文（台灣）"),
    ("ko", "한국어"),
    ("ja", "日本語"),
    ("es", "Español"),
    ("fr", "Français"),
    ("pt", "Português (Brasil)"),
    ("ru", "Русский"),
    ("tr", "Türkçe"),
    ("de", "Deutsch"),
];
pub const PICKER: [&str; 3] = ["system", "ru", "en"];
pub fn setting(value: &str) -> &'static str {
    LOCALES
        .iter()
        .find(|r| r.0 == value)
        .map_or("system", |r| r.0)
}
pub fn canonical(input: &str) -> Option<String> {
    if input.len() > 128 || !input.is_ascii() {
        return None;
    }
    let raw = input.trim().to_ascii_lowercase();
    let (base, modifier) = raw.split_once('@').unwrap_or((&raw, ""));
    let tag = base.split('.').next()?.replace('_', "-");
    let mut it = tag.split('-').peekable();
    let lang = it.next()?;
    let alpha = |s: &str| s.bytes().all(|c| c.is_ascii_alphabetic());
    if !(2..=8).contains(&lang.len()) || !alpha(lang) || lang == "posix" {
        return None;
    }
    let mut result = lang.to_string();
    let script = match modifier {
        "hant" => "hant",
        "hans" => "hans",
        "latin" => "latn",
        "cyrillic" => "cyrl",
        "" => it.next_if(|s| s.len() == 4 && alpha(s)).unwrap_or(""),
        _ => return None,
    };
    if !script.is_empty() {
        result.push('-');
        result.push_str(&script[..1].to_uppercase());
        result.push_str(&script[1..]);
    }
    if let Some(region) = it.next_if(|s| {
        (s.len() == 2 && alpha(s)) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
    }) {
        result.push('-');
        result.push_str(&region.to_uppercase())
    }
    let mut extension = false;
    let mut need = false;
    for v in it {
        if !(1..=8).contains(&v.len()) || !v.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        if v.len() == 1 {
            if need {
                return None;
            }
            extension = true;
            need = true
        } else {
            if !extension && v.len() < 5 && !(v.len() == 4 && v.as_bytes()[0].is_ascii_digit()) {
                return None;
            }
            need = false
        }
        result.push('-');
        result.push_str(v)
    }
    (!need).then_some(result)
}
#[derive(Debug, PartialEq)]
pub enum Detection {
    Unknown,
    Unsupported,
    Supported(&'static str),
}
impl Detection {
    pub fn resolve(&self) -> &'static str {
        match self {
            Self::Supported(s) => s,
            _ => "en",
        }
    }
}
pub fn detect(preferences: &[&str]) -> Detection {
    let mut result = Detection::Unknown;
    for tag in preferences.iter().filter_map(|s| canonical(s)) {
        result = Detection::Unsupported;
        let mut parts = tag.split('-');
        let lang = parts.next().unwrap_or_default();
        if lang == "zh" {
            match parts.next() {
                Some("Hant" | "TW" | "MO" | "HK") => return Detection::Supported("zh-Hant"),
                Some(s) if s.len() == 4 && s != "Hans" => continue,
                _ => return Detection::Supported("zh"),
            }
        }
        if setting(lang) != "system" {
            return Detection::Supported(setting(lang));
        }
    }
    result
}
pub fn plural(locale: &str, count: i64) -> &'static str {
    let n = count.unsigned_abs();
    match locale {
        "ja" | "ko" | "zh" | "zh-Hant" => "other",
        "ru" => match (n % 10, n % 100) {
            (1, v) if v != 11 => "one",
            (2..=4, v) if !(12..=14).contains(&v) => "few",
            _ => "many",
        },
        "fr" | "pt" if n == 0 => "one",
        "fr" | "pt" | "es" if n > 0 && n % 1_000_000 == 0 => "many",
        _ if n == 1 => "one",
        _ => "other",
    }
}
pub fn counted<'a>(
    key: &str,
    n: i64,
    locale: &str,
    active: &'a HashMap<String, String>,
    english: &'a HashMap<String, String>,
) -> Option<&'a str> {
    let base = match key.rsplit_once('_') {
        Some((k, "zero" | "one" | "two" | "few" | "many" | "other")) => k,
        _ => key,
    };
    for (lang, map) in [(locale, active), ("en", english)] {
        for suffix in [plural(lang, n), "other"] {
            if let Some(v) = map.get(&format!("{base}_{suffix}")) {
                return Some(v);
            }
        }
    }
    None
}
// Canonical Hangul composition: L + V [+ T], or an LV syllable + T.
fn coda(value: &str) -> Option<u32> {
    let mut chars = value.chars().rev().map(u32::from);
    let mut last = chars.next()?;
    let mut tail = 0;
    if (0x11a8..=0x11c2).contains(&last) {
        tail = last - 0x11a7;
        last = chars.next()?
    }
    if (0xac00..=0xd7a3).contains(&last) {
        let c = (last - 0xac00) % 28;
        return (tail == 0 || c == 0).then_some(c + tail);
    }
    ((0x1161..=0x1175).contains(&last) && (0x1100..=0x1112).contains(&chars.next()?))
        .then_some(tail)
}
pub fn particle<'a>(value: &str, marker: &'a str) -> &'a str {
    let Some(c) = coda(value) else { return marker };
    let pair = match marker {
        "은(는)" => ("은", "는"),
        "이(가)" => ("이", "가"),
        "을(를)" => ("을", "를"),
        "과(와)" | "와(과)" => ("과", "와"),
        "(으)로" if c == 8 => return "로",
        "(으)로" => ("으로", "로"),
        "(이)라" => ("이라", "라"),
        _ => return marker,
    };
    if c == 0 { pair.1 } else { pair.0 }
}
pub fn pseudo(s: &str, expand: bool) -> String {
    if s.is_empty() || s.starts_with('[') && s.ends_with(']') {
        return s.into();
    }
    if !expand {
        return format!("[{s}]");
    }
    let accented: String = s
        .chars()
        .map(|c| {
            "aei oucnAEI OUCN"
                .chars()
                .zip("áéí óúçñÁÉÍ ÓÚÇÑ".chars())
                .find(|r| r.0 == c)
                .map_or(c, |r| r.1)
        })
        .collect();
    format!(
        "[{accented}{}]",
        "·".repeat((s.chars().count() * 2).div_ceil(5))
    )
}
#[derive(Default)]
pub struct PlainCache {
    scope: (bool, String, u64),
    entries: HashMap<(String, String), String>,
}
impl PlainCache {
    pub fn activate(&mut self, ready: bool, language: &str, version: u64) -> bool {
        let next = (ready, language.to_owned(), version);
        if self.scope == next {
            return false;
        }
        self.scope = next;
        self.entries.clear();
        true
    }
    pub fn bundle_changed(&mut self, language: &str) -> bool {
        if language == "en"
            || language == self.scope.1
            || language == "zh" && self.scope.1 == "zh-Hant"
        {
            self.entries.clear();
            true
        } else {
            false
        }
    }
    pub fn plain(&mut self, key: &str, fallback: &str, lookup: impl FnOnce() -> String) -> &str {
        if self.entries.len() >= 5000 {
            self.entries.clear()
        }
        self.entries
            .entry((key.into(), fallback.into()))
            .or_insert_with(lookup)
    }
}
#[derive(Default)]
pub struct Picker {
    revision: u64,
    pending: Option<(u64, String, String)>,
    notice: Option<(String, String, u64)>,
}
impl Picker {
    pub fn begin(&mut self, baseline: &str, next: &str) -> Option<u64> {
        if !PICKER.contains(&next) {
            return None;
        }
        self.revision = self.revision.checked_add(1)?;
        self.pending = Some((self.revision, baseline.into(), next.into()));
        self.notice = None;
        Some(self.revision)
    }
    /// Called after catalog readiness, under the settings writer lock.
    pub fn commit(&mut self, ticket: u64, stored: &mut String, now: u64, onboarding: bool) -> bool {
        if ticket != self.revision {
            return false;
        }
        let Some((_, old, next)) = self.pending.take() else {
            return false;
        };
        if *stored != old {
            return false;
        }
        if !onboarding && old != next {
            self.notice = Some((old, next.clone(), now.saturating_add(12000)))
        }
        *stored = next;
        true
    }
    pub fn undo(&mut self, stored: &mut String, now: u64) -> bool {
        let Some((prior, current, end)) = self.notice.take() else {
            return false;
        };
        if now >= end || *stored != current {
            return false;
        }
        *stored = prior;
        true
    }
}
pub fn relative(seconds: u64) -> (u64, &'static str) {
    for (unit, size) in [
        ("year", 31104000),
        ("month", 2592000),
        ("day", 86400),
        ("hour", 3600),
    ] {
        if seconds >= size {
            return (seconds / size, unit);
        }
    }
    (seconds / 60, "minute")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn posix() {
        assert_eq!(
            canonical("sr_RS.UTF-8@latin").as_deref(),
            Some("sr-Latn-RS")
        );
        assert_eq!(
            detect(&["C", "POSIX", &"a".repeat(129)]),
            Detection::Unknown
        );
        assert_eq!(detect(&["zh-Latn"]), Detection::Unsupported);
        for (tag, want) in [
            ("zh_TW", "zh-Hant"),
            ("zh-Hans-HK", "zh"),
            ("zh_CN@hant", "zh-Hant"),
            ("de-DE", "de"),
        ] {
            assert_eq!(detect(&["xx", tag]).resolve(), want)
        }
    }
    #[test]
    fn fallback() {
        let en = HashMap::from([
            ("k_one".into(), "one".into()),
            ("k_other".into(), "many".into()),
        ]);
        assert_eq!(plural("ru", 21), "one");
        assert_eq!(
            counted("k_few", 21, "ru", &HashMap::new(), &en),
            Some("many")
        );
        assert_eq!(relative(86400), (1, "day"))
    }
    #[test]
    fn inflect() {
        assert_eq!(particle("길", "(으)로"), "로");
        assert_eq!(particle("각", "은(는)"), "은");
        assert_eq!(particle("가", "이(가)"), "가");
        assert_eq!(particle("x", "을(를)"), "을(를)");
        assert_eq!(pseudo("can", true), "[çáñ··]")
    }
    #[test]
    fn bounded() {
        let mut c = PlainCache::default();
        c.activate(true, "ru", 0);
        for i in 0..5001 {
            c.plain(&i.to_string(), "", String::new);
        }
        assert_eq!(c.entries.len(), 1);
        assert!(!c.bundle_changed("de"));
        assert!(c.bundle_changed("en"));
        assert!(c.entries.is_empty())
    }
    #[test]
    fn fenced() {
        let mut p = Picker::default();
        let mut s = "en".to_owned();
        let a = p.begin(&s, "system").unwrap();
        let b = p.begin(&s, "ru").unwrap();
        assert!(!p.commit(a, &mut s, 0, false));
        assert!(p.commit(b, &mut s, 0, false));
        assert!(p.undo(&mut s, 11999));
        let c = p.begin(&s, "ru").unwrap();
        s = "system".into();
        assert!(!p.commit(c, &mut s, 0, false));
    }
}

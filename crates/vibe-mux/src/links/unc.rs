#![deny(unsafe_code)]
use std::collections::BTreeSet;
pub fn host(path: &str) -> Option<&str> {
    let tail = path
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| path.strip_prefix(r"\\"))
        .or_else(|| path.strip_prefix("//"))?;
    let (h, rest) = tail.split_once(['\\', '/'])?;
    if rest.is_empty() {
        return None;
    }
    Some(h)
}
fn normalize(h: &str) -> Option<String> {
    let s = h.trim().trim_end_matches('.').to_ascii_lowercase();
    (s.len() <= 253
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-$".contains(c))
        }))
    .then_some(s)
}
#[derive(Default, PartialEq, Eq, Debug, Copy, Clone)]
pub enum Choice {
    Once,
    Always,
    #[default]
    Cancel,
}
#[derive(Default)]
pub struct Approval {
    session: BTreeSet<String>,
    pub persisted: BTreeSet<String>,
}
impl Approval {
    pub fn allowed(&self, h: &str) -> bool {
        normalize(h).is_some_and(|s| {
            matches!(s.as_str(), "wsl$" | "wsl.localhost")
                || self.session.contains(&s)
                || self.persisted.contains(&s)
        })
    }
    pub fn confirm(
        &mut self,
        raw: Option<&str>,
        prompt: impl FnOnce(&str, Choice) -> Choice,
    ) -> Choice {
        let Some(h) = raw.and_then(normalize) else {
            return Choice::Cancel;
        };
        if self.allowed(&h) {
            return Choice::Once;
        }
        let choice = prompt(
            &format!("Windows may send sign-in credentials to {h}. Allow access?"),
            Choice::Cancel,
        );
        if choice != Choice::Cancel {
            self.session.insert(h.clone());
        }
        if choice == Choice::Always {
            self.persisted.insert(h);
        }
        choice
    }
}
#[test]
fn offline_prompt() {
    let mut a = Approval::default();
    let h = host(r"\\missing.invalid\share$\x").unwrap();
    assert_eq!(
        a.confirm(Some(h), |warning, default| {
            assert!(warning.contains(h));
            default
        }),
        Choice::Cancel
    );
    assert!(!a.allowed(h));
    assert_eq!(a.confirm(Some(".."), |_, _| panic!()), Choice::Cancel);
    a.confirm(Some(h), |_, _| Choice::Always);
    assert!(a.persisted.contains(h));
}

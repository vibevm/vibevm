#![deny(unsafe_code)]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Source {
    Screen,
    Title,
    Hook,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Evidence<'a> {
    pub source: Source,
    pub reason: &'a str,
    pub since: Option<u64>,
}
pub fn dialog(screen: &str) -> Option<&str> {
    let mut rows = screen
        .lines()
        .rev()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let bottom = rows.next()?;
    if bottom.eq_ignore_ascii_case("esc to cancel")
        || bottom.to_ascii_lowercase().ends_with(" · esc to cancel")
    {
        return Some(bottom);
    }
    let mut options = 0;
    for row in std::iter::once(bottom).chain(rows).take(12) {
        let choice = row.trim_start_matches(['›', '❯', '>']).trim_start();
        if choice.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && matches!(choice.as_bytes().get(1), Some(b'.' | b')'))
        {
            options += 1;
            if choice != row || options >= 2 {
                return Some(row);
            }
        }
    }
    None
}
/// Title and hook inputs are already classified as waiting by their producers.
pub fn evidence<'a>(
    screen: Option<&'a str>,
    title: Option<&'a str>,
    hook: Option<(&'a str, Option<u64>)>,
    probe: impl FnOnce() -> bool,
) -> Option<Evidence<'a>> {
    if let Some(reason) = screen.and_then(dialog) {
        return Some(Evidence {
            source: Source::Screen,
            reason,
            since: None,
        });
    }
    if let Some(reason) = title.filter(|t| !t.is_empty()) {
        return Some(Evidence {
            source: Source::Title,
            reason,
            since: None,
        });
    }
    let (reason, since) = hook?;
    probe().then_some(Evidence {
        source: Source::Hook,
        reason,
        since,
    })
}
#[test]
fn precedence() {
    let h = Some(("approval", Some(1)));
    let t = Some("waiting");
    assert_eq!(
        evidence(Some("› 1. Trust and run them"), t, h, || panic!())
            .unwrap()
            .source,
        Source::Screen
    );
    assert_eq!(
        evidence(Some("⠏ Thinking... (esc to cancel, 5s)"), t, h, || panic!())
            .unwrap()
            .source,
        Source::Title
    );
    assert_eq!(evidence(None, None, h, || true).unwrap().since, Some(1));
    assert!(evidence(None, None, h, || false).is_none());
}

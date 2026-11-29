/// Map the subset of Python releases representable by this source to semver.
pub(super) fn canonical(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    let s = lower.strip_prefix('v').unwrap_or(&lower);
    let n = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let core = &s[..n];
    let suffix = &s[n..];
    let core = if suffix.is_empty() {
        core
    } else {
        core.strip_suffix('.').unwrap_or(core)
    };
    let mut parts = core
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() > 3 {
        return None;
    }
    parts.resize(3, 0);
    let mut v = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    if !suffix.is_empty() {
        let (label, num) = [
            ("alpha", "a"),
            ("beta", "b"),
            ("preview", "rc"),
            ("pre", "rc"),
            ("rc", "rc"),
            ("dev", "dev"),
            ("a", "a"),
            ("b", "b"),
        ]
        .into_iter()
        .find_map(|(p, l)| suffix.strip_prefix(p).map(|n| (l, n)))?;
        let num = num.strip_prefix(['.', '-', '_']).unwrap_or(num);
        let serial = if num.is_empty() {
            0
        } else {
            num.parse::<u64>().ok()?
        };
        v.push_str(&format!("-{label}.{serial}"));
    }
    Some(v)
}

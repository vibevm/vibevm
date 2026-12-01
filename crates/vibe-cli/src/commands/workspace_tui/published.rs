//! Stable offline publication targets; each link includes its declaration scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PublishedLink {
    pub repo: String,
    pub scope: String,
    pub coordinate: String,
    pub version: String,
    pub kind: String,
}

/// Valid semantic versions sort numerically; non-semver versions use lexical order.
/// Prefer a valid semantic version over an unparseable legacy label.
pub(super) fn newest<'a>(versions: impl Iterator<Item = &'a str>) -> Option<String> {
    versions
        .max_by(
            |a, b| match (semver::Version::parse(a), semver::Version::parse(b)) {
                (Ok(a), Ok(b)) => a.cmp(&b),
                (Ok(_), Err(_)) => std::cmp::Ordering::Greater,
                (Err(_), Ok(_)) => std::cmp::Ordering::Less,
                (Err(_), Err(_)) => a.cmp(b),
            },
        )
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn semver_and_legacy_fallback_are_deterministic() {
        assert_eq!(
            newest(["1.9.0", "1.10.0", "2.0.0-rc.1", "2.0.0"].into_iter()).as_deref(),
            Some("2.0.0")
        );
        assert_eq!(
            newest(["old", "recent"].into_iter()).as_deref(),
            Some("recent")
        );
        assert_eq!(
            newest(["zzz", "0.1.0"].into_iter()).as_deref(),
            Some("0.1.0")
        );
        assert_eq!(newest(std::iter::empty()), None);
    }
}

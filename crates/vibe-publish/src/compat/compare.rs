//! Transitions between the public section addresses of two releases.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use super::{AnchorState, Release};
use serde::Serialize;
use specmark::spec;
use std::collections::BTreeSet;
use vibe_specdoc::UnitKind;

const ADDED: &str = "added";
const REMOVED: &str = "removed-without-tombstone";
const TOMBSTONED: &str = "removed-with-tombstone";
const KIND_CHANGED: &str = "kind-changed";

/// The ordered compatibility report, including only changed addresses.
#[derive(Debug, Clone, Serialize)]
pub struct CompatReport {
    pub protocol: &'static str,
    pub candidate: String,
    pub baseline: String,
    pub anchors: Vec<AnchorRow>,
}

/// The kind fields are present only for a kind change; a plain unit has a null kind.
#[derive(Debug, Clone, Serialize)]
pub struct AnchorRow {
    pub anchor: String,
    pub classification: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind_before: Option<Option<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind_after: Option<Option<&'static str>>,
}

/// Compare independent inventories without resolving or following tombstone heirs.
///
/// ```
/// use vibe_publish::compat::{compare, Release};
/// let release = Release {
///     coordinate: "org.acme/auth".into(),
///     version: semver::Version::new(1, 0, 0),
///     anchors: Default::default(),
/// };
/// let report = compare(&release, &release);
/// assert_eq!(report.errors(), 0);
/// assert!(report.text().ends_with("errors=0 infos=0\n"));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
pub fn compare(candidate: &Release, baseline: &Release) -> CompatReport {
    let keys: BTreeSet<_> = baseline
        .anchors
        .keys()
        .chain(candidate.anchors.keys())
        .collect();
    let anchors = keys
        .into_iter()
        .filter_map(|key| transition(key, baseline.anchors.get(key), candidate.anchors.get(key)))
        .collect();
    CompatReport {
        protocol: "vibe-anchor-compat/1",
        candidate: format!("{}@{}", candidate.coordinate, candidate.version),
        baseline: format!("{}@{}", baseline.coordinate, baseline.version),
        anchors,
    }
}

fn transition(
    key: &str,
    before: Option<&AnchorState>,
    after: Option<&AnchorState>,
) -> Option<AnchorRow> {
    use AnchorState::{Live, Void};
    let (classification, kind_before, kind_after) = match (before, after) {
        (None, None) => return None,
        (Some(_), None) => (REMOVED, None, None),
        (None | Some(Void(_)), Some(Live(_))) => (ADDED, None, None),
        (Some(Live(old)), Some(Live(new))) if old == new => return None,
        (Some(Live(old)), Some(Live(new))) => (
            KIND_CHANGED,
            Some(old.map(UnitKind::as_str)),
            Some(new.map(UnitKind::as_str)),
        ),
        (Some(Void(old)), Some(Void(new))) if old == new => return None,
        (_, Some(Void(_))) => (TOMBSTONED, None, None),
    };
    Some(AnchorRow {
        anchor: key.to_owned(),
        classification,
        kind_before,
        kind_after,
    })
}

impl CompatReport {
    /// Number of breaking address transitions.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
    pub fn errors(&self) -> usize {
        self.anchors
            .iter()
            .filter(|row| matches!(row.classification, REMOVED | KIND_CHANGED))
            .count()
    }

    /// One line per changed address followed by the summary, each terminated by LF.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-REPORT")]
    pub fn text(&self) -> String {
        let mut text = String::new();
        for row in &self.anchors {
            text.push_str(&row.anchor);
            text.push(' ');
            text.push_str(row.classification);
            text.push('\n');
        }
        let errors = self.errors();
        text.push_str(&format!(
            "anchor-compat: candidate={} baseline={} errors={errors} infos={}\n",
            self.candidate,
            self.baseline,
            self.anchors.len() - errors
        ));
        text
    }
}

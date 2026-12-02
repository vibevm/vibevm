specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA");

use super::FilePattern;
use std::borrow::Cow;

/// One named read-only observation in process declaration order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateDef {
    pub id: Cow<'static, str>,
    pub kind: GateKind,
}

/// Evidence requested by a gate, independent of artifact dependency state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateKind {
    NoOpenQuestions,
    NonEmptyArtifact { artifact: Cow<'static, str> },
    PinsFresh,
    ReviewRecorded { pattern: FilePattern },
}

/// The result of checking one gate, independent of artifact state.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateStatus {
    Satisfied,
    Unsatisfied,
    NotApplicable,
}

/// A gate and its deciding evidence, in report field order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GateObservation {
    pub id: Cow<'static, str>,
    pub kind: &'static str,
    pub status: GateStatus,
    pub detail: String,
}

/// Evidence for the pins gate. Each operation row names an id and whether its pin is fresh.
pub enum PinEvidence<'a> {
    NonNative,
    Absent,
    Rows(&'a [(String, bool)]),
}

/// Evidence collected for one gate. Row and file order are supplied by the caller.
pub enum GateEvidence<'a> {
    /// `None` for a nonnative change; each native row is a question id and its answered flag.
    Questions(Option<&'a [(String, bool)]>),
    /// The artifact id and its first matched file (path and contents), if done.
    Content {
        artifact: &'a str,
        first: Option<(&'a str, &'a [u8])>,
    },
    Pins(PinEvidence<'a>),
    /// The review pattern and the first path that matched it, if any.
    Review {
        pattern: &'a str,
        first: Option<&'a str>,
    },
}

/// Evaluate a gate from supplied evidence without reading or changing the workspace.
///
/// ```
/// use vibe_dialect::process::gates::{observe, GateEvidence, GateStatus};
/// let observation = observe("questions", GateEvidence::Questions(Some(&[])));
/// assert_eq!(observation.status, GateStatus::NotApplicable);
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
pub fn observe(id: &str, evidence: GateEvidence<'_>) -> GateObservation {
    use GateStatus::{NotApplicable, Satisfied, Unsatisfied};
    let (kind, (status, detail)) = match evidence {
        GateEvidence::Questions(questions) => (
            "no-open-questions",
            match questions {
                None => (NotApplicable, "no native question model".into()),
                Some([]) => (NotApplicable, "no questions".into()),
                Some(rows) => row_verdict(rows, "answered", "unanswered"),
            },
        ),
        GateEvidence::Content { artifact, first } => (
            "non-empty-artifact",
            match first {
                None => (NotApplicable, format!("artifact {artifact} not done")),
                Some((file, bytes)) => {
                    let status = if has_content(bytes) {
                        Satisfied
                    } else {
                        Unsatisfied
                    };
                    (status, format!("artifact {artifact}: {file}"))
                }
            },
        ),
        GateEvidence::Pins(pins) => (
            "pins-fresh",
            match pins {
                PinEvidence::NonNative => (NotApplicable, "no native delta".into()),
                PinEvidence::Absent => (NotApplicable, "delta.toml absent".into()),
                PinEvidence::Rows([]) => (NotApplicable, "no operations".into()),
                PinEvidence::Rows(rows) => row_verdict(rows, "fresh", "not fresh"),
            },
        ),
        GateEvidence::Review { pattern, first } => (
            "review-recorded",
            match first {
                Some(file) => (Satisfied, format!("matched: {file}")),
                None => (Unsatisfied, format!("no match: {pattern}")),
            },
        ),
    };
    GateObservation {
        id: Cow::Owned(id.to_owned()),
        kind,
        status,
        detail,
    }
}

fn row_verdict(rows: &[(String, bool)], passing: &str, failing: &str) -> (GateStatus, String) {
    let failed: Vec<_> = rows
        .iter()
        .filter(|(_, ok)| !ok)
        .map(|(id, _)| id.as_str())
        .collect();
    if failed.is_empty() {
        (GateStatus::Satisfied, format!("{passing}: {}", rows.len()))
    } else {
        (
            GateStatus::Unsatisfied,
            format!("{failing}: {}", failed.join(", ")),
        )
    }
}

fn after_marker<'a>(bytes: &'a [u8], marker: &[u8]) -> Option<&'a [u8]> {
    let at = bytes.windows(marker.len()).position(|w| w == marker)?;
    Some(&bytes[at + marker.len()..])
}

fn has_content(mut bytes: &[u8]) -> bool {
    if bytes.starts_with(b"<?xml")
        && let Some(rest) = after_marker(bytes, b"?>")
    {
        bytes = rest;
    }
    let end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(bytes.len());
    if bytes[..end].trim_ascii_start().starts_with(b"#") {
        bytes = &bytes[end..];
    }
    loop {
        bytes = bytes.trim_ascii_start();
        let Some(comment) = bytes.strip_prefix(b"<!--") else {
            return !bytes.is_empty();
        };
        let Some(rest) = after_marker(comment, b"-->") else {
            return true;
        };
        bytes = rest;
    }
}

#[cfg(test)]
mod cases;

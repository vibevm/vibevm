specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES");

use crate::change::OperationOutcome;

/// The comparison and historical base fields of one review operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPERATION-MEMBERS"
)]
pub struct DiffFields {
    /// `absent`, `two-way` or `three-way`.
    pub diff_mode: &'static str,
    /// `resolved-git` or `unavailable` for a digest pin; otherwise absent.
    pub pinned_base_status: Option<&'static str>,
    /// Canonical historical section text, only for a verified digest pin.
    pub pinned_base_text: Option<String>,
    /// No proposal on refusal, empty for an unchanged result.
    pub unified_diff: Option<String>,
}

/// Compare canonical section texts. The caller supplies `verified` only after
/// matching historical section bytes to the digest; this projection reads no files.
///
/// ```
/// use vibe_requirements::change::{OperationOutcome, review::diff};
/// let fields = diff(None, Some("new\n"), Some("absent"), None, OperationOutcome::Apply);
/// assert_eq!(fields.diff_mode, "absent");
/// assert_eq!(fields.unified_diff.as_deref(), Some("--- current\n+++ planned\n@@ -0,0 +1,1 @@\n+new\n"));
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES")]
pub fn diff(
    before: Option<&str>,
    after: Option<&str>,
    pin: Option<&str>,
    verified: Option<&str>,
    outcome: OperationOutcome,
) -> DiffFields {
    let (pinned_base_status, base) = if pin.is_some_and(is_digest) {
        (
            Some(if verified.is_some() {
                "resolved-git"
            } else {
                "unavailable"
            }),
            verified,
        )
    } else {
        (None, None)
    };
    let diff_mode = match (before, base) {
        (None, _) => "absent",
        (Some(_), Some(_)) => "three-way",
        (Some(_), None) => "two-way",
    };
    let unified_diff = match outcome {
        OperationOutcome::Refused => None,
        OperationOutcome::AlreadyApplied => Some(String::new()),
        OperationOutcome::Apply | OperationOutcome::Applied => {
            let mut text = String::new();
            if let (Some(base), Some(current)) = (base, before) {
                comparison(&mut text, "base", base, "current", current);
            }
            comparison(
                &mut text,
                "current",
                before.unwrap_or_default(),
                "planned",
                after.unwrap_or_default(),
            );
            Some(text)
        }
    };
    DiffFields {
        diff_mode,
        pinned_base_status,
        pinned_base_text: base.map(str::to_owned),
        unified_diff,
    }
}

fn is_digest(pin: &str) -> bool {
    pin.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn comparison(out: &mut String, from: &str, old: &str, to: &str, new: &str) {
    if old == new {
        return;
    }
    // Keep the terminators: even adding just the last newline changes a line.
    let old: Vec<_> = old.split_inclusive('\n').collect();
    let new: Vec<_> = new.split_inclusive('\n').collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let start = prefix.saturating_sub(3);
    let old_end = old.len() - suffix;
    let new_end = new.len() - suffix;
    let trailing = suffix.min(3);
    let old_count = old_end + trailing - start;
    let new_count = new_end + trailing - start;
    // Nonempty ranges number their first line from one. Empty ranges name the preceding line.
    let old_start = start + usize::from(old_count != 0);
    let new_start = start + usize::from(new_count != 0);
    out.push_str(&format!(
        "--- {from}\n+++ {to}\n@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
    ));
    emit_lines(out, ' ', &old[start..prefix]);
    emit_lines(out, '-', &old[prefix..old_end]);
    emit_lines(out, '+', &new[prefix..new_end]);
    emit_lines(out, ' ', &old[old_end..old_end + trailing]);
}

fn emit_lines(out: &mut String, prefix: char, lines: &[&str]) {
    for line in lines {
        out.push(prefix);
        out.push_str(line);
        if !line.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
    }
}

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES");

use super::diff;
use crate::change::OperationOutcome::{AlreadyApplied, Applied, Apply, Refused};

const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const REPLACE: &str = "--- current\n+++ planned\n@@ -1,1 +1,1 @@\n-old\n+new\n";
const BASE: &str = "--- base\n+++ current\n@@ -1,1 +1,1 @@\n-base\n+old\n";
const ADD: &str = "--- current\n+++ planned\n@@ -0,0 +1,1 @@\n+new\n";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES")]
fn diff_matrix_separates_presence_pin_and_outcome() {
    let three_way = format!("{BASE}{REPLACE}");
    let pins = [
        (None, Some("base\n"), None, None),
        (Some("absent"), Some("base\n"), None, None),
        (Some("sha256:bad"), Some("base\n"), None, None),
        (Some(DIGEST), None, Some("unavailable"), None),
        (
            Some(DIGEST),
            Some("base\n"),
            Some("resolved-git"),
            Some("base\n"),
        ),
    ];
    for (pin, verified, status, base) in pins {
        for (before, mode, comparison) in [
            (None, "absent", ADD),
            if base.is_some() {
                (Some("old\n"), "three-way", three_way.as_str())
            } else {
                (Some("old\n"), "two-way", REPLACE)
            },
        ] {
            for (outcome, expected) in [
                (Apply, Some(comparison)),
                (Applied, Some(comparison)),
                (AlreadyApplied, Some("")),
                (Refused, None),
            ] {
                let result = diff(before, Some("new\n"), pin, verified, outcome);
                assert_eq!(
                    (
                        result.diff_mode,
                        result.pinned_base_status,
                        result.pinned_base_text.as_deref(),
                        result.unified_diff.as_deref()
                    ),
                    (mode, status, base, expected),
                    "before={before:?} pin={pin:?} outcome={outcome:?}"
                );
            }
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES")]
fn line_hunks_keep_bounded_context_and_final_newlines() {
    for (before, after, expected) in [
        (Some("old\n"), Some("old\n"), ""),
        (
            Some("old\n"),
            None,
            "--- current\n+++ planned\n@@ -1,1 +0,0 @@\n-old\n",
        ),
        (
            Some("old"),
            Some("new"),
            "--- current\n+++ planned\n@@ -1,1 +1,1 @@\n-old\n\\ No newline at end of file\n+new\n\\ No newline at end of file\n",
        ),
        (
            Some("old"),
            Some("old\n"),
            "--- current\n+++ planned\n@@ -1,1 +1,1 @@\n-old\n\\ No newline at end of file\n+old\n",
        ),
        (
            Some("1\n2\n3\n4\na\nb\n5\n6\n7\n8\n"),
            Some("1\n2\n3\n4\nz\n5\n6\n7\n8\n"),
            "--- current\n+++ planned\n@@ -2,8 +2,7 @@\n 2\n 3\n 4\n-a\n-b\n+z\n 5\n 6\n 7\n",
        ),
        (
            Some("a\nz"),
            Some("b\nz"),
            "--- current\n+++ planned\n@@ -1,2 +1,2 @@\n-a\n+b\n z\n\\ No newline at end of file\n",
        ),
    ] {
        assert_eq!(
            diff(before, after, None, None, Apply)
                .unified_diff
                .as_deref(),
            Some(expected)
        );
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#DIFF-MODES")]
fn three_way_omits_each_empty_comparison() {
    for (base, after, expected) in [
        ("old\n", "new\n", REPLACE),
        ("base\n", "old\n", BASE),
        ("old\n", "old\n", ""),
    ] {
        let result = diff(Some("old\n"), Some(after), Some(DIGEST), Some(base), Apply);
        assert_eq!(result.unified_diff.as_deref(), Some(expected));
    }
}

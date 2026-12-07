//! Smart byte-level diagnostics for PROP-072 slot digest mismatches.
//!
//! Tests common lossless whitespace and line-ending transformations (trailing
//! newline stripping/insertion, CRLF/LF conversion, trailing spaces/tabs)
//! against the expected SHA-256 digest so operators immediately see the exact
//! failing file, probable root cause, and copy-pasteable remediation.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fs;
use std::path::Path;

use specmark::spec;

use super::{SlotRecord, sha256_bytes, sha256_file, verify_recorded_files};

const MAX_DIAGNOSTIC_READ_BYTES: u64 = 4 * 1024 * 1024;

/// Identified byte-level transformation explaining a PROP-072 SHA-256 mismatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriftCause {
    /// One or more trailing LF (`\n`) bytes were stripped (for example,
    /// `end-of-file-fixer` collapsing `\n\n` to `\n` or removing a final `\n`).
    TrailingLfStripped,
    /// A trailing CRLF (`\r\n`) sequence was stripped.
    TrailingCrlfStripped,
    /// An extra trailing LF (`\n`) byte was appended.
    TrailingLfAdded,
    /// An extra trailing CRLF (`\r\n`) sequence was appended.
    TrailingCrlfAdded,
    /// LF line endings were converted to CRLF (for example `git config core.autocrlf`).
    LfToCrlf,
    /// CRLF line endings were converted to LF.
    CrlfToLf,
    /// Line endings were converted and a trailing newline also changed.
    LineEndingAndTrailingNewline,
    /// Trailing spaces or tabs were added to lines (stripping them matches the record).
    TrailingHorizontalWhitespaceAdded,
}

/// Pure diagnostic finding for one failing slot file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftDiagnosis {
    /// Slot-relative path of the file whose SHA-256 diverged.
    pub rel_path: String,
    /// Identified whitespace or line-ending drift cause.
    pub cause: DriftCause,
}

/// Test common whitespace and EOL transformations on `actual_bytes` against
/// `expected_sha256` (accepting either raw 64-hex or `sha256:<hex>`).
///
/// ```
/// use vibe_workspace::vibedeps::{
///     DriftCause, diagnose_digest_drift, sha256_bytes,
/// };
///
/// let expected = sha256_bytes(b"hello\n\n");
/// let diag = diagnose_digest_drift("README.md", b"hello\n", &expected).unwrap();
/// assert_eq!(diag.cause, DriftCause::TrailingLfStripped);
/// assert_eq!(diag.rel_path, "README.md");
/// ```
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn diagnose_digest_drift(
    rel_path: &str,
    actual_bytes: &[u8],
    expected_sha256: &str,
) -> Option<DriftDiagnosis> {
    let expected = expected_sha256
        .strip_prefix("sha256:")
        .unwrap_or(expected_sha256);

    let make = |cause: DriftCause| {
        Some(DriftDiagnosis {
            rel_path: rel_path.to_owned(),
            cause,
        })
    };

    // 1. Trailing newline stripped (including multi-blank-line collapse \n\n -> \n).
    for suffix in [b"\n".as_slice(), b"\n\n".as_slice(), b"\n\n\n".as_slice()] {
        let mut candidate = Vec::with_capacity(actual_bytes.len() + suffix.len());
        candidate.extend_from_slice(actual_bytes);
        candidate.extend_from_slice(suffix);
        if sha256_bytes(&candidate) == expected {
            return make(DriftCause::TrailingLfStripped);
        }
    }
    for suffix in [b"\r\n".as_slice(), b"\r\n\r\n".as_slice()] {
        let mut candidate = Vec::with_capacity(actual_bytes.len() + suffix.len());
        candidate.extend_from_slice(actual_bytes);
        candidate.extend_from_slice(suffix);
        if sha256_bytes(&candidate) == expected {
            return make(DriftCause::TrailingCrlfStripped);
        }
    }

    // 2. Single extra trailing newline added.
    if let Some(stripped) = actual_bytes.strip_suffix(b"\r\n")
        && sha256_bytes(stripped) == expected
    {
        return make(DriftCause::TrailingCrlfAdded);
    }
    if let Some(stripped) = actual_bytes.strip_suffix(b"\n")
        && sha256_bytes(stripped) == expected
    {
        return make(DriftCause::TrailingLfAdded);
    }

    // 3. CRLF <-> LF conversion.
    let as_lf = crlf_to_lf(actual_bytes);
    if as_lf != actual_bytes && sha256_bytes(&as_lf) == expected {
        return make(DriftCause::LfToCrlf);
    }
    let as_crlf = lf_to_crlf(&as_lf);
    if as_crlf != actual_bytes && sha256_bytes(&as_crlf) == expected {
        return make(DriftCause::CrlfToLf);
    }

    // 4. Combined line-ending conversion + trailing newline change.
    for base in [&as_lf, &as_crlf] {
        for suffix in [b"\n".as_slice(), b"\n\n".as_slice(), b"\r\n".as_slice()] {
            let mut candidate = Vec::with_capacity(base.len() + suffix.len());
            candidate.extend_from_slice(base);
            candidate.extend_from_slice(suffix);
            if sha256_bytes(&candidate) == expected {
                return make(DriftCause::LineEndingAndTrailingNewline);
            }
        }
        if let Some(stripped) = base
            .strip_suffix(b"\r\n")
            .or_else(|| base.strip_suffix(b"\n"))
            && sha256_bytes(stripped) == expected
        {
            return make(DriftCause::LineEndingAndTrailingNewline);
        }
    }

    // 5. Trailing horizontal whitespace (spaces/tabs) per line.
    let trimmed = strip_trailing_horizontal_whitespace(actual_bytes);
    if trimmed != actual_bytes && sha256_bytes(&trimmed) == expected {
        return make(DriftCause::TrailingHorizontalWhitespaceAdded);
    }

    None
}

/// Format an actionable PROP-072 drift hint naming the exact failing file,
/// probable root cause, `vibe reinstall`, and `.pre-commit-config.yaml`.
#[must_use]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn format_drift_hint(rel_path: &str, diag: Option<&DriftDiagnosis>) -> String {
    let cause_text = match diag.map(|item| &item.cause) {
        Some(DriftCause::TrailingLfStripped | DriftCause::TrailingCrlfStripped) => {
            "trailing newline stripped — likely `pre-commit` (`end-of-file-fixer` / `trailing-whitespace`) or an auto-formatter"
        }
        Some(DriftCause::TrailingLfAdded | DriftCause::TrailingCrlfAdded) => {
            "extra trailing newline added — likely `pre-commit` (`end-of-file-fixer`) or editor `insert_final_newline`"
        }
        Some(DriftCause::LfToCrlf | DriftCause::CrlfToLf) => {
            "CRLF/LF line-ending conversion — likely `git config core.autocrlf` or an editor"
        }
        Some(DriftCause::LineEndingAndTrailingNewline) => {
            "CRLF/LF line-ending conversion and trailing newline drift — likely `git config core.autocrlf` and `pre-commit` (`end-of-file-fixer`)"
        }
        Some(DriftCause::TrailingHorizontalWhitespaceAdded) => {
            "trailing whitespace drift — likely an editor or formatter (`trailing-whitespace`)"
        }
        None => {
            "materialized slot bytes were modified — commonly by `pre-commit` (`end-of-file-fixer` / `trailing-whitespace`), an auto-formatter, or `git config core.autocrlf`"
        }
    };
    format!(
        "file `{rel_path}`: {cause_text}; fix: run `vibe reinstall` and add `exclude: ^vibevm/vibedeps/` to `.pre-commit-config.yaml`"
    )
}

/// Verify recorded slot payload files, enriching any SHA-256 mismatch with a
/// smart PROP-072 drift diagnosis.
///
/// Keeps all diagnostic file reads inside `vibe-workspace` so callers in
/// strict-zero `fs-guard` crates (such as `vibe-install`) perform zero raw
/// `std::fs` calls.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW")]
pub fn verify_recorded_files_with_diagnostics(
    slot: &Path,
    record: &SlotRecord,
) -> Result<(), String> {
    let Err(base_error) = verify_recorded_files(slot, record) else {
        return Ok(());
    };
    if let Some(hint) = diagnose_first_mismatched_file(slot, record) {
        return Err(format!("{base_error}; {hint}"));
    }
    Err(base_error)
}

fn diagnose_first_mismatched_file(slot: &Path, record: &SlotRecord) -> Option<String> {
    for file in &record.files {
        let path = slot.join(&file.path);
        let metadata = fs::symlink_metadata(&path).ok()?;
        if !metadata.file_type().is_file() {
            return None;
        }
        let actual = sha256_file(&path).ok()?;
        if actual != file.sha256 {
            let diag = if metadata.len() <= MAX_DIAGNOSTIC_READ_BYTES {
                fs::read(&path)
                    .ok()
                    .and_then(|bytes| diagnose_digest_drift(&file.path, &bytes, &file.sha256))
            } else {
                None
            };
            return Some(format_drift_hint(&file.path, diag.as_ref()));
        }
    }
    None
}

fn crlf_to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'\r' && bytes.get(idx + 1) == Some(&b'\n') {
            out.push(b'\n');
            idx += 2;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    out
}

fn lf_to_crlf(lf_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(lf_bytes.len() + 16);
    for &byte in lf_bytes {
        if byte == b'\n' {
            out.push(b'\r');
        }
        out.push(byte);
    }
    out
}

fn strip_trailing_horizontal_whitespace(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for chunk in bytes.split_inclusive(|&b| b == b'\n') {
        let (body, ending) = if let Some(rest) = chunk.strip_suffix(b"\r\n") {
            (rest, b"\r\n".as_slice())
        } else if let Some(rest) = chunk.strip_suffix(b"\n") {
            (rest, b"\n".as_slice())
        } else {
            (chunk, b"".as_slice())
        };
        let end = body
            .iter()
            .rposition(|&b| b != b' ' && b != b'\t')
            .map_or(0, |i| i + 1);
        out.extend_from_slice(&body[..end]);
        out.extend_from_slice(ending);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vibedeps::{SLOT_RECORD_SCHEMA, SlotFile};
    use vibe_core::{ContentHash, manifest::SpecFormat};

    #[test]
    fn diagnoses_trailing_newline_stripped_including_double_lf_collapse() {
        let original = b"# spec\nbody\n\n";
        let expected = sha256_bytes(original);
        let mutated = b"# spec\nbody\n";

        let diag = diagnose_digest_drift("docs/guide.md", mutated, &expected).unwrap();
        assert_eq!(diag.rel_path, "docs/guide.md");
        assert_eq!(diag.cause, DriftCause::TrailingLfStripped);

        let hint = format_drift_hint("docs/guide.md", Some(&diag));
        assert!(hint.contains("docs/guide.md"), "{hint}");
        assert!(hint.contains("trailing newline stripped"), "{hint}");
        assert!(hint.contains("pre-commit"), "{hint}");
        assert!(hint.contains("end-of-file-fixer"), "{hint}");
        assert!(hint.contains("vibe reinstall"), "{hint}");
        assert!(hint.contains("exclude: ^vibevm/vibedeps/"), "{hint}");
        assert!(hint.contains(".pre-commit-config.yaml"), "{hint}");
    }

    #[test]
    fn diagnoses_sha256_prefix_and_crlf_variants() {
        let original_crlf = b"line1\r\nline2\r\n";
        let expected_prefixed = format!("sha256:{}", sha256_bytes(original_crlf));

        // Trailing CRLF stripped
        let diag = diagnose_digest_drift("a.md", b"line1\r\nline2", &expected_prefixed).unwrap();
        assert_eq!(diag.cause, DriftCause::TrailingCrlfStripped);

        // CRLF -> LF conversion
        let diag = diagnose_digest_drift("a.md", b"line1\nline2\n", &expected_prefixed).unwrap();
        assert_eq!(diag.cause, DriftCause::CrlfToLf);

        // LF -> CRLF conversion
        let original_lf = b"line1\nline2\n";
        let expected_lf = sha256_bytes(original_lf);
        let diag = diagnose_digest_drift("b.md", b"line1\r\nline2\r\n", &expected_lf).unwrap();
        assert_eq!(diag.cause, DriftCause::LfToCrlf);
        let hint = format_drift_hint("b.md", Some(&diag));
        assert!(hint.contains("b.md"), "{hint}");
        assert!(hint.contains("CRLF/LF line-ending conversion"), "{hint}");
        assert!(hint.contains("core.autocrlf"), "{hint}");
        assert!(hint.contains("vibe reinstall"), "{hint}");
        assert!(hint.contains(".pre-commit-config.yaml"), "{hint}");
    }

    #[test]
    fn diagnoses_extra_trailing_newline_and_trailing_spaces() {
        let expected_no_nl = sha256_bytes(b"plain");
        let diag = diagnose_digest_drift("f.txt", b"plain\n", &expected_no_nl).unwrap();
        assert_eq!(diag.cause, DriftCause::TrailingLfAdded);

        let diag = diagnose_digest_drift("f.txt", b"plain\r\n", &expected_no_nl).unwrap();
        assert_eq!(diag.cause, DriftCause::TrailingCrlfAdded);

        let expected_clean = sha256_bytes(b"row1\nrow2\n");
        let diag = diagnose_digest_drift("f.txt", b"row1   \nrow2\t\n", &expected_clean).unwrap();
        assert_eq!(diag.cause, DriftCause::TrailingHorizontalWhitespaceAdded);
    }

    #[test]
    fn diagnoses_combined_eol_and_trailing_newline_drift() {
        let original = b"alpha\nbeta\n\n";
        let expected = sha256_bytes(original);
        let mutated = b"alpha\r\nbeta\r\n";
        let diag = diagnose_digest_drift("spec.xml", mutated, &expected).unwrap();
        assert_eq!(diag.cause, DriftCause::LineEndingAndTrailingNewline);
    }

    #[test]
    fn generic_hint_still_names_file_and_remediation_on_unmatched_drift() {
        let expected = sha256_bytes(b"original content\n");
        assert!(diagnose_digest_drift("x.md", b"completely different", &expected).is_none());
        let hint = format_drift_hint("x.md", None);
        assert!(hint.contains("x.md"), "{hint}");
        assert!(hint.contains("pre-commit"), "{hint}");
        assert!(hint.contains("vibe reinstall"), "{hint}");
        assert!(hint.contains("exclude: ^vibevm/vibedeps/"), "{hint}");
        assert!(hint.contains(".pre-commit-config.yaml"), "{hint}");
    }

    #[test]
    fn verify_recorded_files_with_diagnostics_reports_exact_file_and_cause() {
        let dir = tempfile::tempdir().unwrap();
        let slot = dir.path().join("slot");
        fs::create_dir_all(slot.join("docs")).unwrap();
        let original = b"title\n\n";
        let target = slot.join("docs/guide.md");
        fs::write(&target, b"title\n").unwrap();

        let record = SlotRecord {
            schema: SLOT_RECORD_SCHEMA,
            source_hash: ContentHash::from_validated(format!("sha256:{}", sha256_bytes(b"src"))),
            spec_format: SpecFormat::Mixed,
            converter_recipe: None,
            derived_hash: None,
            overlay_hash: None,
            files: vec![SlotFile {
                path: "docs/guide.md".to_owned(),
                sha256: sha256_bytes(original),
                source: None,
                disposition: None,
            }],
        };

        let err = verify_recorded_files_with_diagnostics(&slot, &record).unwrap_err();
        assert!(err.contains("docs/guide.md"), "{err}");
        assert!(err.contains("trailing newline stripped"), "{err}");
        assert!(err.contains("vibe reinstall"), "{err}");
        assert!(err.contains(".pre-commit-config.yaml"), "{err}");
    }
}

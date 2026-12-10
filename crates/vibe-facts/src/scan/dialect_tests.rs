specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;

#[test]
fn speckit_dot_target_capture_limits() {
    let root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let row: SourceDescriptor = toml::from_str("directory = \".\"\nmedia = \"text/markdown\"\ninterpretation = \"dialect\"\nrole = \"spec\"\nloading = \"scan\"\ndialect = \"speckit\"\nedition = \"1.4\"\nmount = \"speckit\"\nanchor = \"target\"\n").unwrap();
    std::fs::create_dir_all(target.path().join("specs/001-thing")).unwrap();
    std::fs::write(target.path().join("specs/001-thing/spec.md"), "abcdef").unwrap();
    std::fs::write(target.path().join("specs/001-thing/plan.md"), "abcdef").unwrap();
    let capture =
        |limits| capture_dialect_tree_anchored(root.path(), Some(target.path()), &row, limits);
    let defaults = DialectCaptureLimits::default();
    assert!(!capture(defaults).unwrap().files.is_empty());
    for limits in [
        DialectCaptureLimits {
            max_files: 0,
            ..defaults
        },
        DialectCaptureLimits {
            max_file_bytes: 2,
            ..defaults
        },
        DialectCaptureLimits {
            max_total_bytes: 2,
            ..defaults
        },
        DialectCaptureLimits {
            max_depth: 0,
            ..defaults
        },
    ] {
        assert!(capture(limits).is_err());
    }
    assert!(
        capture_dialect_tree_anchored(root.path(), None, &row, defaults)
            .unwrap_err()
            .to_string()
            .contains("--source-dir")
    );
    assert!(capture_dialect_tree_anchored(root.path(), Some(root.path()), &row, defaults).is_err());
}

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use tempfile::tempdir;

use super::{
    BASELINE_SCHEMA, Baseline, BaselineEntry, build_baseline, evaluate_ratchet, is_strict_zero,
    load_baseline, scan_crate_src, scan_source_str, write_baseline,
};

#[test]
fn detects_prod_std_fs_bare_fs_and_imported_calls() {
    let src = r#"
use std::fs::{File, OpenOptions, remove_file};
use std::fs as host_fs;

pub fn prod(p: &std::path::Path) {
    let _ = std::fs::read_to_string(p);
    let _ = ::std::fs::metadata(p);
    let _ = std::fs::File::open(p);
    let _ = File::create(p);
    let _ = OpenOptions::new().read(true).open(p);
    let _ = remove_file(p);
    let _ = host_fs::copy(p, p);
}

mod child {
    use super::*;

    pub fn inherited(p: &std::path::Path) {
        let _ = fs::write(p, b"hi");
        let _ = File::open(p);
    }
}
"#;
    let counts = scan_source_str(src).expect("scan source");
    let expected: BTreeMap<String, usize> = [
        ("File::create".to_string(), 1),
        ("File::open".to_string(), 2),
        ("OpenOptions::new".to_string(), 1),
        ("copy".to_string(), 1),
        ("metadata".to_string(), 1),
        ("read_to_string".to_string(), 1),
        ("remove_file".to_string(), 1),
        ("write".to_string(), 1),
    ]
    .into_iter()
    .collect();
    assert_eq!(counts, expected);
}

#[test]
fn ignores_cfg_test_compound_cfg_and_exempt_items() {
    let src = r#"
use std::fs::{self, DirEntry, FileType, Metadata, Permissions, ReadDir};
use std::os::unix::fs::PermissionsExt;

pub fn allowed(p: &std::path::Path) -> Option<Metadata> {
    let _ = std::fs::symlink_metadata(p);
    let _ = fs::symlink_metadata(p);
    let _ = std::fs::Permissions::from_mode(0o600);
    let _ = std::os::unix::fs::symlink(p, p);
    let _: Option<(Permissions, FileType, DirEntry, ReadDir)> = None;
    None
}

#[cfg(not(test))]
pub fn still_prod(p: &std::path::Path) {
    let _ = std::fs::read(p);
}

#[cfg(test)]
mod tests {
    pub fn t(p: &std::path::Path) {
        let _ = std::fs::write(p, b"x");
    }
}

#[cfg(all(test, unix))]
fn unix_test(p: &std::path::Path) {
    let _ = std::fs::create_dir_all(p);
}

#[cfg(any(test, feature = "test-support"))]
fn any_test(p: &std::path::Path) {
    let _ = std::fs::remove_dir_all(p);
}
"#;
    let counts = scan_source_str(src).expect("scan source");
    let expected: BTreeMap<String, usize> = [("read".to_string(), 1)].into_iter().collect();
    assert_eq!(counts, expected);
}

#[test]
fn ignores_out_of_line_test_mod_path_attr_and_test_include() {
    let tmp = tempdir().expect("tempdir");
    let root = tmp.path();
    let src_dir = root.join("crates/vibe-demo/src");
    fs::create_dir_all(src_dir.join("unit_tests")).expect("mkdir unit_tests");
    fs::create_dir_all(src_dir.join("build")).expect("mkdir build");

    fs::write(
        src_dir.join("lib.rs"),
        r#"
pub fn live_read(p: &std::path::Path) {
    let _ = std::fs::read(p);
}

#[cfg(test)]
mod unit_tests;

#[cfg(all(test, unix))]
#[path = "build/native_tests.rs"]
mod native_tests;
"#,
    )
    .expect("write lib.rs");

    fs::write(
        src_dir.join("unit_tests.rs"),
        r#"
mod nested;
fn test_a(p: &std::path::Path) {
    let _ = std::fs::write(p, b"test");
}
"#,
    )
    .expect("write unit_tests.rs");

    fs::write(
        src_dir.join("unit_tests/nested.rs"),
        r#"
fn test_nested(p: &std::path::Path) {
    let _ = std::fs::remove_file(p);
}
"#,
    )
    .expect("write nested.rs");

    fs::write(
        src_dir.join("build/native_tests.rs"),
        r#"
fn native(p: &std::path::Path) {
    let _ = std::fs::rename(p, p);
}
include!("rollback_tests.rs");
"#,
    )
    .expect("write native_tests.rs");

    fs::write(
        src_dir.join("build/rollback_tests.rs"),
        r#"
fn rollback(p: &std::path::Path) {
    let _ = std::fs::create_dir_all(p);
}
"#,
    )
    .expect("write rollback_tests.rs");

    let counts = scan_crate_src(root, "vibe-demo", &src_dir).expect("scan crate");
    let expected: BTreeMap<(String, String, String), usize> = [(
        (
            "vibe-demo".to_string(),
            "crates/vibe-demo/src/lib.rs".to_string(),
            "read".to_string(),
        ),
        1,
    )]
    .into_iter()
    .collect();
    assert_eq!(counts, expected);
}

#[test]
fn ratchet_gates_increases_new_files_and_strict_zero() {
    let baseline = Baseline {
        schema: BASELINE_SCHEMA,
        entries: vec![BaselineEntry {
            krate: "vibe-mcp".to_string(),
            file: "crates/vibe-mcp/src/install.rs".to_string(),
            op: "read_to_string".to_string(),
            count: 2,
        }],
    };

    // Equal count passes cleanly.
    let same: BTreeMap<_, _> = [(
        (
            "vibe-mcp".to_string(),
            "crates/vibe-mcp/src/install.rs".to_string(),
            "read_to_string".to_string(),
        ),
        2,
    )]
    .into_iter()
    .collect();
    let (violations, stale, _, _) = evaluate_ratchet(&same, &baseline, None).expect("evaluate");
    assert!(violations.is_empty());
    assert!(stale.is_empty());

    // Decreased count passes and reports stale advisory.
    let shrunk: BTreeMap<_, _> = [(
        (
            "vibe-mcp".to_string(),
            "crates/vibe-mcp/src/install.rs".to_string(),
            "read_to_string".to_string(),
        ),
        1,
    )]
    .into_iter()
    .collect();
    let (violations, stale, _, _) = evaluate_ratchet(&shrunk, &baseline, None).expect("evaluate");
    assert!(violations.is_empty());
    assert_eq!(stale.len(), 1);

    // Increased by 1 fails.
    let increased: BTreeMap<_, _> = [(
        (
            "vibe-mcp".to_string(),
            "crates/vibe-mcp/src/install.rs".to_string(),
            "read_to_string".to_string(),
        ),
        3,
    )]
    .into_iter()
    .collect();
    let (violations, _, _, _) = evaluate_ratchet(&increased, &baseline, None).expect("evaluate");
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].1, 3);
    assert_eq!(violations[0].2, 2);

    // New file with a call fails.
    let mut with_new = same.clone();
    with_new.insert(
        (
            "vibe-mcp".to_string(),
            "crates/vibe-mcp/src/new_file.rs".to_string(),
            "write".to_string(),
        ),
        1,
    );
    let (violations, _, _, _) = evaluate_ratchet(&with_new, &baseline, None).expect("evaluate");
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].0.1, "crates/vibe-mcp/src/new_file.rs");

    // Diff filtering skips untouched files.
    let changed: BTreeSet<String> = ["crates/vibe-mcp/src/install.rs".to_string()]
        .into_iter()
        .collect();
    let (violations, _, _, _) =
        evaluate_ratchet(&with_new, &baseline, Some(&changed)).expect("evaluate");
    assert!(violations.is_empty());

    // Strict-zero crate cannot be frozen and fails ratchet.
    let strict_live: BTreeMap<_, _> = [(
        (
            "vibe-secrets".to_string(),
            "crates/vibe-secrets/src/lib.rs".to_string(),
            "read".to_string(),
        ),
        1,
    )]
    .into_iter()
    .collect();
    assert!(build_baseline(&strict_live).is_err());
    let (violations, _, _, _) = evaluate_ratchet(&strict_live, &baseline, None).expect("evaluate");
    assert_eq!(violations.len(), 1);
    assert!(is_strict_zero(&violations[0].0.0));
}

#[test]
fn line_number_shifts_do_not_affect_ratchet() {
    let tmp = tempdir().expect("tempdir");
    let root = tmp.path();
    let src_dir = root.join("crates/vibe-settings/src");
    fs::create_dir_all(&src_dir).expect("mkdir");

    let original = r#"
pub fn load(p: &std::path::Path) {
    let _ = std::fs::read_to_string(p);
}
"#;
    fs::write(src_dir.join("lib.rs"), original).expect("write original");
    let live_before = scan_crate_src(root, "vibe-settings", &src_dir).expect("scan before");
    let baseline = build_baseline(&live_before).expect("build baseline");

    let baseline_path = root.join("safefs-baseline.json");
    write_baseline(&baseline_path, &baseline).expect("write baseline");
    let loaded = load_baseline(&baseline_path).expect("load baseline");

    let shifted = format!("{}\n{}", "// comment line\n".repeat(30), original);
    fs::write(src_dir.join("lib.rs"), shifted).expect("write shifted");
    let live_after = scan_crate_src(root, "vibe-settings", &src_dir).expect("scan after");

    let (violations, stale, _, _) = evaluate_ratchet(&live_after, &loaded, None).expect("evaluate");
    assert!(violations.is_empty());
    assert!(stale.is_empty());
}

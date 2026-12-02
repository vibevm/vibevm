//! The conformance corpus of openspec/2.2 against the recorded outputs of @fission-ai/openspec 2.2.0 (PROP-082 CORPUS-UPSTREAM-COMPARISON). It reads committed files only.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON");

use std::path::{Path, PathBuf};

/// The directory of one case.
fn case_dir(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus/openspec/2.2")
        .join(case)
}

/// Every regular file below `dir`: its path relative to `dir` with `/` as
/// separator, and its bytes; sorted by path in byte order.
fn files_below(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

const RECORDED: [&str; 6] = [
    "scenario-loss",
    "lost-update",
    "validate-green-not-applicable",
    "rename-then-modify",
    "rename-and-modify-in-one-change",
    "new-capability",
];

fn check_upstream_toml(case: &str) {
    let text = std::fs::read_to_string(case_dir(case).join("upstream/UPSTREAM.toml")).unwrap();
    let table = toml::from_str::<toml::Table>(&text).unwrap();
    for key in table.keys() {
        assert!(
            matches!(
                key.as_str(),
                "tool" | "version" | "command" | "recorded_at" | "sha256"
            ),
            "{case}: unknown key {key}"
        );
    }
    let field = |key| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_else(|| panic!("{case}: missing or non-string {key}"))
    };
    assert_eq!(field("tool"), "@fission-ai/openspec", "{case}: tool");
    assert_eq!(field("version"), "2.2.0", "{case}: version");
    field("command");
    let stamp = field("recorded_at");
    assert!(
        stamp.ends_with('Z')
            && stamp.chars().count() >= 20
            && stamp.as_bytes()[..11]
                .iter()
                .enumerate()
                .all(|(i, &b)| match i {
                    4 | 7 => b == b'-',
                    10 => b == b'T',
                    _ => b.is_ascii_digit(),
                }),
        "{case}: invalid recorded_at {stamp}"
    );
    if table.contains_key("sha256") {
        assert!(
            field("sha256")
                .strip_prefix("sha256:")
                .is_some_and(|s| s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))),
            "{case}: invalid sha256"
        );
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON")]
fn recordings_are_well_formed() {
    for case in RECORDED {
        check_upstream_toml(case);
        let dir = case_dir(case).join("upstream");
        assert!(
            dir.join("after").is_dir(),
            "{case}: missing after directory"
        );
        assert!(
            dir.join("stdout.txt").is_file(),
            "{case}: missing stdout.txt"
        );
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON")]
fn a_refusal_leaves_the_input() {
    let dir = case_dir("scenario-loss");
    assert_eq!(
        files_below(&dir.join("upstream/after")),
        files_below(&dir.join("input"))
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON")]
fn agreed_specs_equal_upstream() {
    for (case, step) in [
        ("rename-then-modify", "after-4"),
        ("new-capability", "after-1"),
    ] {
        let dir = case_dir(case);
        let actual = files_below(&dir.join("upstream/after/specs"));
        let expected = files_below(&dir.join("expected").join(step).join("specs"));
        assert!(
            actual
                .iter()
                .map(|f| &f.0)
                .eq(expected.iter().map(|f| &f.0)),
            "{case}: different spec paths"
        );
        for ((path, got), (_, want)) in actual.iter().zip(&expected) {
            assert_eq!(
                String::from_utf8_lossy(got),
                String::from_utf8_lossy(want),
                "{case}: {path}"
            );
            assert_eq!(got, want, "{case}: {path} differs in bytes");
        }
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON")]
fn the_case_without_upstream_has_none() {
    assert!(
        !case_dir("non-requirement-heading")
            .join("upstream")
            .exists()
    );
}

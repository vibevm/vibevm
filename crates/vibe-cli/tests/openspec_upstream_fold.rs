//! Acceptance trial 3 of POLYGLOT-PLATFORM: OpenSpec changes folded by vibe, with no upstream tool present, against the files @fission-ai/openspec 2.2.0 wrote when it was recorded (PROP-082 CORPUS-UPSTREAM-COMPARISON). The test reads recorded files only.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON");

use std::fs;
use std::path::{Path, PathBuf};
use vibe_test_support::UserScratch;

/// The project of every case: the coordinate `org.acme/auth` and the source
/// row of PROP-082 section 1.
const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"auth\"\n",
    "version = \"1.0.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
);

/// The directory of one case of the corpus.
fn case_dir(case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vibe-dialect/tests/corpus/openspec/2.2")
        .join(case)
}

/// Every regular file below `dir` with its path relative to `dir` (separator
/// `/`) and its bytes, sorted by path; empty when `dir` does not exist.
fn files_below(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).unwrap() {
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
                out.push((name, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, dir, &mut out);
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Copy the case's `input/` into a scratch project and run `steps`, each the
/// words after `vibe` of the case fact with its exit code.
fn folded(case: &str, steps: &[(&[&str], i32)]) -> tempfile::TempDir {
    assert!(
        case_dir(case).join("upstream/UPSTREAM.toml").is_file(),
        "{case}: upstream/ is not recorded; the gate POLY-GATE-UPSTREAM-CORPUS has not been passed"
    );
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
    for (path, bytes) in files_below(&case_dir(case).join("input")) {
        let file = root.path().join("openspec").join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    for (args, code) in steps {
        let out = UserScratch::new()
            .vibe()
            .args(*args)
            .arg("--path")
            .arg(root.path())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(*code),
            "{case}: vibe {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    root
}

/// The files below `ours` equal those below `theirs`: the same paths, and
/// each pair byte for byte (shown as text first, for a readable difference).
fn same_files(case: &str, ours: &Path, theirs: &Path) {
    let ours = files_below(ours);
    let theirs = files_below(theirs);
    let paths =
        |files: &[(String, Vec<u8>)]| files.iter().map(|file| file.0.clone()).collect::<Vec<_>>();
    assert_eq!(
        paths(&ours),
        paths(&theirs),
        "{case}: other files than upstream"
    );
    for ((path, mine), (_, upstream)) in ours.iter().zip(&theirs) {
        assert_eq!(
            String::from_utf8_lossy(mine),
            String::from_utf8_lossy(upstream),
            "{case}: {path} differs from upstream"
        );
        assert_eq!(
            mine, upstream,
            "{case}: {path} differs from upstream in its bytes"
        );
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-THEN-MODIFY"
)]
fn trial_3_rename_then_modify_equals_upstream() {
    let case = "rename-then-modify";
    let root = folded(
        case,
        &[
            (&["change", "pin", "rename-idle-timeout", "--json"], 0),
            (&["change", "apply", "rename-idle-timeout", "--json"], 0),
            (&["change", "pin", "shorten-session-timeout", "--json"], 0),
            (&["change", "apply", "shorten-session-timeout", "--json"], 0),
        ],
    );
    same_files(
        case,
        &root.path().join("openspec/specs"),
        &case_dir(case).join("upstream/after/specs"),
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-NEW-CAPABILITY")]
fn trial_3_new_capability_equals_upstream() {
    let case = "new-capability";
    let root = folded(
        case,
        &[(&["change", "apply", "add-notifications", "--json"], 0)],
    );
    same_files(
        case,
        &root.path().join("openspec/specs"),
        &case_dir(case).join("upstream/after/specs"),
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-SCENARIO-LOSS")]
fn trial_3_scenario_loss_refuses_like_upstream() {
    let case = "scenario-loss";
    let root = folded(
        case,
        &[
            (
                &["change", "apply", "drop-scenario", "--plan-only", "--json"],
                1,
            ),
            (&["change", "apply", "drop-scenario", "--json"], 1),
        ],
    );
    same_files(
        case,
        &root.path().join("openspec"),
        &case_dir(case).join("upstream/after"),
    );
}

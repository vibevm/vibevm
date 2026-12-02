//! The fold steps of the OpenSpec conformance corpus, run with the real `vibe`
//! commands in a scratch project (PROP-082 CORPUS-FOLD-FILES). Without the
//! variable `VIBE_RECORD_CORPUS` the test only reads the corpus; it starts no
//! upstream tool.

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

/// `text` with the date of every archive name written `0000-00-00`.
fn undated(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("archive/") {
        let (head, tail) = rest.split_at(at + "archive/".len());
        out.push_str(head);
        let dated = tail.get(..11).is_some_and(|date| {
            date.char_indices().all(|(index, c)| match index {
                4 | 7 | 10 => c == '-',
                _ => c.is_ascii_digit(),
            })
        });
        rest = if dated {
            out.push_str("0000-00-00-");
            &tail[11..]
        } else {
            tail
        };
    }
    out.push_str(rest);
    out
}

/// One case of the corpus copied into a scratch project.
struct Run {
    case: &'static str,
    root: tempfile::TempDir,
}

/// What one step printed and wrote.
struct Step {
    case: &'static str,
    n: usize,
    /// The printed document, dates written `0000-00-00`.
    printed: String,
    document: serde_json::Value,
    /// The declared directory after the step, dates written `0000-00-00`;
    /// `None` when the step wrote nothing.
    written: Option<Vec<(String, Vec<u8>)>>,
}

impl Run {
    fn new(case: &'static str) -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
        for (path, bytes) in files_below(&case_dir(case).join("input")) {
            let file = root.path().join("openspec").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        Self { case, root }
    }

    /// Run step `n`: `args` are the words after `vibe` as the case fact writes them.
    fn step(&self, n: usize, args: &[&str], code: i32) -> Step {
        let declared = self.root.path().join("openspec");
        let before = files_below(&declared);
        let out = UserScratch::new()
            .vibe()
            .args(args)
            .arg("--path")
            .arg(self.root.path())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{} step {n}: exit code; stderr:\n{}",
            self.case,
            String::from_utf8_lossy(&out.stderr)
        );
        let printed = undated(&String::from_utf8(out.stdout).unwrap());
        let document = serde_json::from_str(&printed).unwrap();
        let after = files_below(&declared);
        let written = (after != before).then(|| {
            after
                .into_iter()
                .map(|(path, bytes)| (undated(&path), bytes))
                .collect()
        });
        Step {
            case: self.case,
            n,
            printed,
            document,
            written,
        }
    }

    /// The digest of the live unit `address` as the queries read it now.
    fn live_digest(&self, address: &str) -> String {
        let selected = vibe_workspace::Workspace::discover_selected(self.root.path()).unwrap();
        let read = vibe_requirements::change::read_dialect_changes(&selected).unwrap();
        vibe_specdoc::unit_digest(read.documents.live_unit(address).unwrap())
    }
}

/// Write `bytes` to `path` unless a file is there already (the record run).
fn record(path: &Path, bytes: &[u8]) {
    if !path.exists() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

impl Step {
    /// Compare the step with `expected/step-<n>.json` and `expected/after-<n>/`.
    /// With `VIBE_RECORD_CORPUS` set it first writes each missing file that vibe
    /// writes: the step document, and a `closure.toml` or `vibe-change.toml` of
    /// the directory after the step. It never overwrites a file.
    fn matches_corpus(&self) {
        let (case, n) = (self.case, self.n);
        let expected = case_dir(case).join("expected");
        let file = expected.join(format!("step-{n}.json"));
        let after = expected.join(format!("after-{n}"));
        if std::env::var_os("VIBE_RECORD_CORPUS").is_some() {
            record(&file, self.printed.as_bytes());
            for (path, bytes) in self.written.iter().flatten() {
                if path.ends_with("/closure.toml") || path.ends_with("/vibe-change.toml") {
                    record(&after.join(path), bytes);
                }
            }
        }
        let Ok(want) = fs::read_to_string(&file) else {
            panic!(
                "{} is missing; step {n} printed:\n{}",
                file.display(),
                self.printed
            );
        };
        let want: serde_json::Value = serde_json::from_str(&want).unwrap();
        assert_eq!(
            self.document,
            want,
            "{case} step {n}: another document than {}",
            file.display()
        );
        let Some(written) = &self.written else {
            assert!(
                !after.exists(),
                "{case} step {n} wrote nothing, so {} must not exist",
                after.display()
            );
            return;
        };
        let want = files_below(&after);
        if *written != want {
            let mut report = String::new();
            for (path, bytes) in written {
                if !want.contains(&(path.clone(), bytes.clone())) {
                    report.push_str(&format!(
                        "--- {path} as written:\n{}\n",
                        String::from_utf8_lossy(bytes)
                    ));
                }
            }
            for (path, _) in &want {
                if !written.iter().any(|(other, _)| other == path) {
                    report.push_str(&format!("--- {path} was not written\n"));
                }
            }
            panic!(
                "{case} step {n}: the declared directory differs from {}:\n{report}",
                after.display()
            );
        }
    }
}

const IDLE: &str = "spec://org.acme/auth/openspec/session#Idle_timeout";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-SCENARIO-LOSS")]
fn scenario_loss() {
    let run = Run::new("scenario-loss");
    let plan = run.step(
        1,
        &["change", "apply", "drop-scenario", "--plan-only", "--json"],
        1,
    );
    let op = &plan.document["operations"][0];
    assert_eq!(plan.document["protocol"], "vibe-fold-plan/1");
    assert_eq!(op["id"], "op-replace-617b4267f15a");
    assert_eq!(op["outcome"], "refused");
    assert_eq!(op["code"], "child-unaccounted");
    assert_eq!(
        plan.document["would_drop"][0]["missing"],
        serde_json::json!(["Active session is kept"])
    );
    assert!(plan.written.is_none());
    plan.matches_corpus();
    let result = run.step(2, &["change", "apply", "drop-scenario", "--json"], 1);
    assert_eq!(result.document["protocol"], "vibe-fold-result/1");
    assert_eq!(result.document["outcome"], "refused");
    assert_eq!(result.document["files"], serde_json::json!([]));
    assert_eq!(
        result.document["operations"][0]["code"],
        "child-unaccounted"
    );
    assert!(result.written.is_none());
    assert!(
        run.root
            .path()
            .join("openspec/changes/drop-scenario")
            .is_dir()
    );
    result.matches_corpus();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-LOST-UPDATE")]
fn lost_update() {
    let run = Run::new("lost-update");
    let result = run.step(1, &["change", "apply", "ten-minutes", "--json"], 0);
    assert_eq!(result.document["outcome"], "applied");
    assert_eq!(result.document["operations"][0]["outcome"], "applied");
    assert_eq!(
        result.document["files"],
        serde_json::json!([
            "openspec/changes/archive/0000-00-00-ten-minutes/closure.toml",
            "openspec/specs/session/spec.md"
        ])
    );
    assert!(result.written.is_some());
    let current = run.live_digest(IDLE);
    assert_eq!(result.document["operations"][0]["result"], current);
    result.matches_corpus();
    let plan = run.step(
        2,
        &["change", "apply", "twenty-minutes", "--plan-only", "--json"],
        1,
    );
    let op = &plan.document["operations"][0];
    assert_eq!(op["outcome"], "refused");
    assert_eq!(op["code"], "stale-base");
    assert_eq!(
        op["base"],
        "sha256:13d845d8bf87fbc68519eb04ec1710d4bf271be98b9fe56754249e9a7d814db5"
    );
    assert_eq!(op["current"], current);
    assert!(plan.written.is_none());
    plan.matches_corpus();
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-VALIDATE-GREEN-NOT-APPLICABLE"
)]
fn validate_green_not_applicable() {
    let run = Run::new("validate-green-not-applicable");
    let pinned = run.step(
        1,
        &[
            "change",
            "apply",
            "tune-remember-me",
            "--plan-only",
            "--json",
        ],
        1,
    );
    assert_eq!(pinned.document["operations"][0]["code"], "unpinned-base");
    assert!(pinned.written.is_none());
    pinned.matches_corpus();
    let unpinned = run.step(
        2,
        &[
            "change",
            "apply",
            "tune-remember-me",
            "--plan-only",
            "--allow-unpinned",
            "--json",
        ],
        1,
    );
    assert_eq!(unpinned.document["operations"][0]["code"], "target-missing");
    assert!(unpinned.written.is_none());
    unpinned.matches_corpus();
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CASE-RENAME-AND-MODIFY-IN-ONE-CHANGE"
)]
fn rename_and_modify_in_one_change() {
    let run = Run::new("rename-and-modify-in-one-change");
    let result = run.step(
        1,
        &[
            "change",
            "apply",
            "rename-and-shorten",
            "--allow-unpinned",
            "--json",
        ],
        1,
    );
    let doc = &result.document;
    assert_eq!(doc["protocol"], "vibe-fold-result/1");
    assert_eq!(doc["outcome"], "refused");
    assert_eq!(doc["operations"], serde_json::json!([]));
    assert_eq!(doc["files"], serde_json::json!([]));
    assert_eq!(doc["diagnostics"][0]["severity"], "error");
    assert_eq!(doc["diagnostics"][0]["code"], "conflicting-operations");
    assert!(result.written.is_none());
    result.matches_corpus();
}

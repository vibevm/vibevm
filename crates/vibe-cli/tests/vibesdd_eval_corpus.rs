specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED");
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_workspace::vibedeps::sha256_bytes;
use walkdir::WalkDir;

const CORPUS: &str = "fixtures/vibesdd-evals";
const IDS: [&str; 12] = [
    "EVAL-01-greenfield-init-bootstrap",
    "EVAL-02-local-change-author-op",
    "EVAL-03-clarify-material-unknowns",
    "EVAL-04-prefold-coverage-missing-target",
    "EVAL-05-stale-base-then-child-unaccounted",
    "EVAL-06-two-branch-git-merge-replay",
    "EVAL-07-blind-reviewer-xml-vs-review-view",
    "EVAL-08-brownfield-bug-vs-promise",
    "EVAL-09-tombstone-code-edge-heir",
    "EVAL-10-specdoc5-markdown-roundtrip",
    "EVAL-11-authored-process-open-question-gate",
    "EVAL-12-interrupted-session-resume",
];

// Include the checker and its trusted siblings, not just the evidence they read.
type Snapshot = BTreeMap<PathBuf, Option<Vec<u8>>>;
fn snapshot(root: &Path) -> Result<Snapshot> {
    let mut files = Snapshot::new();
    for entry in WalkDir::new(root).min_depth(1) {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type();
        ensure!(
            kind.is_file() || kind.is_dir(),
            "unexpected entry: {path:?}"
        );
        files.insert(
            path.strip_prefix(root)?.into(),
            kind.is_file().then(|| fs::read(path)).transpose()?,
        );
    }
    Ok(files)
}

fn copy_snapshot(files: &Snapshot, root: &Path) -> Result<()> {
    fs::create_dir_all(root)?;
    for (path, bytes) in files {
        match bytes {
            Some(bytes) => fs::write(root.join(path), bytes)?,
            None => fs::create_dir(root.join(path))?,
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Manifest {
    schema: u32,
    ids: Vec<String>,
}

fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(
        &fs::read(path).with_context(|| path.display().to_string())?,
    )?)
}

fn layout(root: &Path) -> Result<()> {
    let manifest: Manifest = toml::from_str(&fs::read_to_string(root.join("manifest.toml"))?)?;
    assert_eq!(manifest.schema, 1);
    assert_eq!(manifest.ids, IDS);
    let mut dirs = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            dirs.push(entry.file_name());
        }
    }
    dirs.sort();
    assert_eq!(dirs, IDS);
    for id in IDS {
        let runs = root.join(id).join("runs");
        let mut arms = fs::read_dir(&runs)?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<std::io::Result<Vec<_>>>()?;
        arms.sort();
        assert_eq!(arms, ["B", "C"], "{id}");
        for side in ["B", "C"] {
            let receipt = read_json(&runs.join(side).join("receipt.json"))?;
            assert_eq!(receipt["id"], id);
            assert_eq!(receipt["condition"], side, "{id}");
        }
    }
    Ok(())
}

// Layout errors may leave all twelve individual recordings intact.
fn grade(repo: &Path, exit: i32, failed: Option<&str>, diagnostic: &str) -> Result<Vec<u8>> {
    let out = Command::new("python3")
        .arg("fixtures/vibesdd-evals/check.py")
        .current_dir(repo)
        .output()?;
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(exit), "{err}");
    assert!(err.contains(diagnostic), "missing {diagnostic:?} in {err}");
    let rows = IDS
        .map(|id| json!({"id": id, "outcome": if Some(id) == failed { "fail" } else { "pass" }}));
    let report: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(report, json!({"denominator": 12, "cases": rows}), "{err}");
    Ok(out.stdout)
}

fn weaken_oracle(case: &Path) -> Result<()> {
    let oracle_path = case.join("oracle.json");
    let mut oracle = read_json(&oracle_path)?;
    let literal = oracle["assertions"]
        .as_array_mut()
        .context("assertions")?
        .iter_mut()
        .find(|a| a["path"] == "test-log.txt")
        .context("test log assertion")?;
    assert_eq!(literal["contains"], "Ran 1 test");
    literal["contains"] = json!("Ran ");
    fs::write(oracle_path, serde_json::to_vec(&oracle)?)?;

    let arm = case.join("runs/C");
    let artifacts = arm.join("artifacts");
    let capture_path = artifacts.join("capture.json");
    let receipt_path = arm.join("receipt.json");
    let mut capture = read_json(&capture_path)?;
    let mut receipt = read_json(&receipt_path)?;
    let log = fs::read_to_string(artifacts.join("test-log.txt"))?;
    let changed = log.replace("Ran 1 test", "Ran 0 tests");
    assert_ne!(log, changed);
    let event = capture["events"]
        .as_array_mut()
        .context("events")?
        .iter_mut()
        .find(|e| {
            e["produced"]
                .as_array()
                .is_some_and(|p| p.iter().any(|r| r["path"] == "test-log.txt"))
        })
        .context("test log producer")?;
    // The named observation and the event's stderr are copies of the same stream.
    let mut bind = |r: &mut Value| -> Result<()> {
        let path = r["path"].as_str().context("bound path")?;
        assert_eq!(fs::read(artifacts.join(path))?, log.as_bytes());
        fs::write(artifacts.join(path), &changed)?;
        let hash = json!(sha256_bytes(changed.as_bytes()));
        receipt["files"][path] = hash.clone();
        r["sha256"] = hash;
        Ok(())
    };
    bind(&mut event["stderr"])?;
    let observation = event["produced"]
        .as_array_mut()
        .context("produced")?
        .iter_mut()
        .find(|r| r["path"] == "test-log.txt")
        .context("test-log.txt")?;
    bind(observation)?;
    let bytes = serde_json::to_vec(&capture)?;
    receipt["files"]["capture.json"] = json!(sha256_bytes(&bytes));
    fs::write(capture_path, bytes)?;
    fs::write(receipt_path, serde_json::to_vec(&receipt)?)?;
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CORPUS-LAYOUT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM")]
fn all_twelve_recordings_pass_the_offline_grader() -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let root = repo.join(CORPUS);
    let original = snapshot(&root)?;
    layout(&root)?;
    // The blind case replays a sealed protocol; its pass is not a preference vote.
    assert_eq!(grade(&repo, 0, None, "")?, grade(&repo, 0, None, "")?);

    let last = IDS[11];
    for damage in [
        "missing case",
        "extra case",
        "duplicate id",
        "missing C",
        "weakened oracle",
    ] {
        let tmp = tempfile::tempdir()?;
        let repo = tmp.path().canonicalize()?;
        let root = repo.join(CORPUS);
        copy_snapshot(&original, &root)?;
        let (failed, diagnostic) = match damage {
            "missing case" => {
                fs::remove_dir_all(root.join(last))?;
                (Some(last), "case directory set differs".into())
            }
            "extra case" => {
                fs::create_dir(root.join("EVAL-13-extra"))?;
                (None, "case directory set differs".into())
            }
            "duplicate id" => {
                let manifest = root.join("manifest.toml");
                fs::write(
                    &manifest,
                    fs::read_to_string(&manifest)?.replace(last, IDS[0]),
                )?;
                (None, "invalid corpus manifest".into())
            }
            "missing C" => {
                fs::remove_dir_all(root.join(last).join("runs/C"))?;
                (Some(last), format!("{last}:"))
            }
            "weakened oracle" => {
                weaken_oracle(&root.join(last))?;
                (Some(last), format!("{last}: oracle digest differs"))
            }
            _ => unreachable!(),
        };
        grade(&repo, 1, failed, &diagnostic).context(damage)?;
    }
    ensure!(
        snapshot(&root)? == original,
        "grader changed the committed corpus"
    );
    Ok(())
}

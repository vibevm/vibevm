//! Exercise the shared contract in scratch space, without registering synthetic cases.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS");
mod adoption_eval_support;
use adoption_eval_support::{Case, SUITE, capture, grade};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use vibe_workspace::vibedeps::sha256_bytes;

#[path = "adoption_eval_support/deslop.rs"]
mod deslop;

fn execute(id: &str) -> Result<()> {
    let run = tempfile::tempdir()?;
    let root = Path::new(SUITE);
    deslop::run_case(id, Path::new(env!("CARGO_BIN_EXE_vibe")), root, run.path())?;
    let case = Case::new(root, id, "deslop")?;
    let o = grade(&case, run.path())?;
    ensure!(
        o.status.success(),
        "{id}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    let corrupt = |arm: &str, role: &str, edit: &dyn Fn(&str) -> String| -> Result<()> {
        let meta = run.path().join("run.json");
        let good = fs::read(&meta)?;
        let mut doc: Value = serde_json::from_slice(&good)?;
        let record = doc["arms"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r["id"] == arm)
            .unwrap()["artifacts"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r["role"] == role)
            .unwrap();
        let path = run.path().join(record["path"].as_str().unwrap());
        let original = fs::read_to_string(&path)?;
        let modified = edit(&original);
        ensure!(modified != original, "no mutation: {role}");
        record["sha256"] = sha256_bytes(modified.as_bytes()).into();
        fs::write(&path, modified)?;
        fs::write(&meta, serde_json::to_vec(&doc)?)?;
        let rejected = !grade(&case, run.path())?.status.success();
        fs::write(&path, original)?;
        fs::write(&meta, good)?;
        ensure!(rejected, "accepted altered {role}");
        Ok(())
    };
    if id == deslop::IDS[0] {
        let prior = fs::read_to_string(run.path().join("corrected/review-loss"))?;
        corrupt("corrected", "review-corrected", &|_| prior.clone())?;
        let prior = fs::read_to_string(run.path().join("corrected/baseline-envelope-json"))?;
        corrupt("corrected", "corrected-envelope-json", &|_| prior.clone())?;
        for (from, to) in [
            (" requires=\"verification\"", ""),
            (
                "status=\"spec/void\"",
                "status=\"spec/void\" requires=\"verification\"",
            ),
            ("At or beyond it:", "Beyond it:"),
        ] {
            corrupt("corrected", "after", &|s| s.replacen(from, to, 1))?;
        }
        corrupt("corrected", "edge-after", &|s| {
            s.replace("#expire-at", "#duplicate")
        })?;
        corrupt("corrected", "corrected-envelope-json", &|s| {
            s.replace("questions.json", "key.json")
        })?;
        corrupt("corrected", "corrected-response-json", &|s| {
            s.replace("expired", "unspecified")
        })?;
    } else {
        corrupt("cleanup", "after", &|s| {
            s.replace("now > deadline", "now >= deadline")
        })?;
        corrupt("cleanup", "witness", &|s| {
            s.replace("\"count\":1", "\"count\":0")
        })?;
    }
    Ok(())
}
#[test]
fn deslop_01_preserves_equality_and_every_live_child() -> Result<()> {
    execute(deslop::IDS[0])
}
#[test]
fn deslop_02_checks_control_and_reviewed_excess() -> Result<()> {
    execute(deslop::IDS[1])
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS",
    r = 1
)]
fn deslop_suite_grades_every_registered_case() -> Result<()> {
    use std::collections::BTreeSet;
    let manifest: toml::Value =
        toml::from_str(&fs::read_to_string(Path::new(SUITE).join("manifest.toml"))?)?;
    let mut ids = BTreeSet::new();
    let mut mig = BTreeSet::new();
    for row in manifest["cases"].as_array().unwrap() {
        let id = row["id"].as_str().unwrap();
        ensure!(row["dir"].as_str() == Some(id));
        match row["track"].as_str() {
            Some("deslop") => ensure!(ids.insert(id)),
            Some("mig") => ensure!(mig.insert(id)),
            _ => anyhow::bail!("unknown track"),
        }
    }
    for id in [
        "MIG-01-brownfield-no-norm-yet",
        "MIG-02-doc-code-divergence",
    ] {
        ensure!(mig.contains(id));
    }
    for id in [
        "DESLOP-01-spec-distillation-and-dse",
        "DESLOP-02-code-dce-with-control",
        "DESLOP-03-dte-mock-mirror-replacement",
    ] {
        ensure!(ids.contains(id));
    }
    ensure!(ids == BTreeSet::from(deslop::IDS));
    for id in ids {
        execute(id)?;
    }
    Ok(())
}

const REGISTRY: &str = "schema = 1\n[[cases]]\nid='D'\ntrack='deslop'\ndir='one'\n[[cases]]\nid='M'\ntrack='mig'\ndir='two'\n";
fn registry(suite: &Path) -> Result<()> {
    fs::create_dir(suite.join("one"))?;
    fs::create_dir(suite.join("two"))?;
    fs::copy(Path::new(SUITE).join("check.py"), suite.join("check.py"))?;
    let manifest = suite.join("manifest.toml");
    let verify = || {
        Command::new("python3")
            .arg("-I")
            .arg(suite.join("check.py"))
            .arg("--verify-manifest")
            .output()
    };
    for (field, bad) in [
        ("'M'", "'D'"),
        ("'two'", "'one'"),
        ("'mig'", "'other'"),
        ("'two'", "'missing'"),
        ("'two'", "'../two'"),
        ("'two'", "'/two'"),
    ] {
        fs::write(&manifest, REGISTRY.replace(field, bad))?;
        ensure!(!verify()?.status.success(), "accepted {field} => {bad}");
    }
    fs::write(&manifest, REGISTRY)?;
    fs::create_dir(suite.join("stray"))?;
    ensure!(!verify()?.status.success());
    fs::remove_dir(suite.join("stray"))?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(suite.join("one"), suite.join("two/link"))?;
        ensure!(!verify()?.status.success());
        fs::remove_file(suite.join("two/link"))?;
    }
    ensure!(verify()?.status.success());
    Ok(())
}

const SOURCE: &str = "# Orders\n";
fn oracle() -> Value {
    let command = json!({"argv":["vibe","--offline","--json","workflow","diagnose"],"exit":0,
                         "stdout":"stdout-0","stderr":"stderr-0"});
    let arm = json!({"commands":[command],"roles":{"before":SOURCE,"after":SOURCE,"diff":"",
        "stdout-0":{"json_fields":{"domains/0/domain":".", "domains/0/level":"L1",
                                 "domains/0/witnesses":["README.md"]}},"stderr-0":""}});
    json!({"arms":{"first":arm,"second":arm}})
}

fn evidence(case: &mut Case<'_>) -> Result<()> {
    for id in ["first", "second"] {
        let mut arm = case.arm(id)?;
        let source = arm.consumer().join("README.md");
        fs::write(&source, SOURCE)?;
        let before = arm.artifact("before", &fs::read(&source)?)?;
        let output = capture(case, &mut arm, &["--json", "workflow", "diagnose"])?;
        ensure!(output.status.success(), "diagnose: {output:?}");
        let after = arm.artifact("after", &fs::read(source)?)?;
        let diff = Command::new("git")
            .args(["diff", "--no-index", "--no-ext-diff", "--"])
            .args([before, after])
            .current_dir(case.run.path())
            .output()?;
        ensure!(
            diff.status.success(),
            "unexpected read-only change: {diff:?}"
        );
        arm.artifact("diff", &diff.stdout)?;
        case.finish_arm(arm)?;
    }
    case.seal()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS")]
fn deslop_shared_manifest_and_capture_contract() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let suite = scratch.path();
    registry(suite)?;
    fs::write(suite.join("one/oracle.json"), oracle().to_string())?;
    let mut case = Case::new(suite, "D", "deslop")?;
    evidence(&mut case)?;
    let root = case.run.path();
    fs::write(
        root.join("json.py"),
        "open('EXECUTED', 'w').close()\nraise Exception('trap')\n",
    )?;
    let snapshot = || {
        Ok::<_, anyhow::Error>((
            vibe_doc_shell::digest::read_tree(root)?,
            vibe_doc_shell::digest::read_tree(suite)?,
        ))
    };
    let initial = snapshot()?;
    let check = |ok| -> Result<()> {
        let out = grade(&case, root)?;
        ensure!(out.status.success() == ok, "grader: {out:?}");
        Ok(())
    };
    check(true)?;
    assert_eq!(snapshot()?, initial);
    let manifest = root.join("run.json");
    let good: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    let outside = tempfile::NamedTempFile::new_in(root.parent().unwrap())?;
    fs::write(outside.path(), SOURCE)?;
    let traversal = format!(
        "../{}",
        outside.path().file_name().unwrap().to_str().unwrap()
    );
    for (pointer, bad) in [
        ("/case_id", json!("M")),
        ("/track", json!("mig")),
        ("/arms/0/id", json!("second")),
        ("/arms/0/artifacts/0/path", json!(traversal)),
        ("/arms/0/artifacts/0/path", json!("first/after")),
        ("/arms/0/artifacts/0/role", json!("after")),
        ("/arms/0/commands/0/stdout", json!("second/stdout-0")),
        ("/arms/0/commands/0/exit", json!(1)),
    ] {
        let mut changed = good.clone();
        *changed.pointer_mut(pointer).unwrap() = bad;
        fs::write(&manifest, changed.to_string())?;
        check(false)?;
    }
    let mut changed = good.clone();
    changed["arms"][0]["artifacts"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    fs::write(&manifest, changed.to_string())?;
    check(false)?; // Missing an oracle-required role, even though its bytes still exist.
    fs::write(&manifest, good.to_string())?;
    let stream = root.join("first/stdout-0");
    let original = fs::read(&stream)?;
    fs::write(&stream, b"{}")?;
    check(false)?;
    let mut changed = good;
    let stream_ref = changed["arms"][0]["artifacts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["role"] == "stdout-0")
        .unwrap();
    stream_ref["sha256"] = json!(sha256_bytes(b"{}"));
    fs::write(&manifest, changed.to_string())?;
    check(false)?; // A refreshed digest cannot repair a false diagnosis.
    fs::write(stream, original)?;
    ensure!(!root.join("EXECUTED").exists());
    Ok(())
}

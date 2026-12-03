specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use std::{collections::BTreeMap, env, fs, path::PathBuf, process::Command};

const CASE: &str = "EVAL-02-local-change-author-op";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const D: &str = "spec://org.demo/eval/D";
const R: &str = "spec://org.demo/eval/D#Receipt";
const SPEC: &str = "vibevm/vibespecs";
const PAYLOAD: &str = "payload/op-001.xml";
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vibesdd-evals")
        .join(CASE)
}
fn baseline(inputs: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let mut files: BTreeMap<String, String> = serde_json::from_slice(inputs[0].1)?;
    files.retain(|p, _| !p.starts_with("changes/"));
    Ok(serde_json::to_vec(&files)?)
}

// Explicit collection uses a caller-owned empty directory; grading never recollects.
#[test]
#[ignore]
fn collect_recorded_pair() -> Result<()> {
    use Action::*;
    let dst =
        PathBuf::from(env::var_os("EVAL02_DEST").context("set EVAL02_DEST")?).canonicalize()?;
    ensure!(
        !dst.starts_with(
            root()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .canonicalize()?
        ) && dst.read_dir()?.next().is_none()
    );
    let input = root().join("input");
    let source = format!("{SPEC}/changes/{ID}");
    let manifest = format!("{source}/change.toml");
    let delta = format!("{source}/delta.toml");
    let payload = format!("{source}/{PAYLOAD}");
    let bindings = [
        (manifest.as_str(), "change.toml"),
        (delta.as_str(), "delta.toml"),
    ];
    let actions = [
        CliBind {
            args: &["--json", "spec", "new", "D.xml", "--title", "Domain"],
            cwd: None,
            stdout: None,
            stderr: None,
            exit_json: None,
            files: &[("vibevm/vibespecs/D.xml", "before.xml")],
            bind_on_nonzero: false,
        },
        SnapshotTree {
            cwd: None,
            dir: SPEC,
            dest: "seed.json",
        },
        Project {
            inputs: &["seed.json"],
            dest: "baseline.before.json",
            transform: baseline,
        },
        Cli(&["--json", "change", "new", "--title", "Receipt", "--id", ID]),
        CliBind {
            args: &[
                "--json", "change", "op", "add", "--change", ID, "--op-id", "op-001", "--parent",
                D, "--target", R, "--kind", "req", "--key", "Receipt", "--title", "Receipt",
                "--pin",
            ],
            cwd: None,
            stdout: None,
            stderr: None,
            exit_json: None,
            files: &bindings,
            bind_on_nonzero: false,
        },
        CaptureFile {
            cwd: None,
            src: &payload,
            dest: "op-001.xml",
        },
        CliBind {
            args: &["--json", "change", "apply", ID, "--plan-only"],
            cwd: None,
            stdout: Some("preview.json"),
            stderr: None,
            exit_json: None,
            files: &[("vibevm/vibespecs/D.xml", "after.xml")],
            bind_on_nonzero: false,
        },
        SnapshotTree {
            cwd: None,
            dir: SPEC,
            dest: "final.json",
        },
        Project {
            inputs: &["final.json"],
            dest: "baseline.after.json",
            transform: baseline,
        },
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[payload.as_str()],
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_02.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL02_FREEZE").is_some() {
        let c = controls(
            &case,
            tools.pins()?,
            "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
            "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
        );
        fs::write(dst.join("tools.json"), serde_json::to_vec(&c)?)?;
    } else {
        collect_pair(&case, &tools, &dst)?;
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_02_matches_its_oracle() -> Result<()> {
    let case = root().canonicalize()?;
    let scratch = tempfile::tempdir()?;
    let out = Command::new("python3")
        .args(["-IB", "-c", CHECK])
        .arg(case.parent().unwrap().join("check.py"))
        .arg(case)
        .arg(scratch.path())
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}
const CHECK: &str = r#"
import contextlib, io, json, runpy, shutil, sys
from pathlib import Path
checker, case, scratch = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
check = g['check_full_case']; read = g['read']; sha = g['digest']; compact = g['compact']
original = g['tree_hash'](g['tree'](case)); assert check(case)
d = 'spec://org.demo/eval/D'
fields = dict(id='op-001', class_='add', target=d+'#Receipt', parent=d, base='absent', freshness='fresh')
expected = [{'path':'preview.json','pointer':'/operations/0/'+k.rstrip('_'),'equals':v} for k,v in fields.items()]
assert json.loads(read(case/'oracle.json')) == {'schema':1, 'assertions':expected}
for run, (name, reason) in enumerate([('preview.json','receipt differs'), ('baseline.after.json','baseline projection'), ('delta.toml','operation target')]):
    copy = scratch/str(run)/case.name; shutil.copytree(case, copy)
    arm = copy/'runs/C'; art = arm/'artifacts'; p = art/name
    if run == 0: p.unlink()
    else:
        data = read(p)
        changed = (b'{}' if run == 1 else data.replace(b'#Receipt"', b'#Other"'))
        assert changed != data; p.write_bytes(changed)
        capture = art/'capture.json'; c = json.loads(read(capture)); receipt = arm/'receipt.json'; r = json.loads(read(receipt))
        for e in c['events']:
            for ref in e['produced']:
                if ref['path'] == name: ref['sha256'] = sha(changed)
        capture.write_text(compact(c)); r['files'].update({name:sha(changed),'capture.json':sha(read(capture))}); receipt.write_text(compact(r))
        assert g['check_case'](copy), 'generic bindings must still pass'
    with contextlib.redirect_stderr(io.StringIO()) as err: accepted = check(copy)
    assert not accepted and reason in err.getvalue(), err.getvalue()
assert g['tree_hash'](g['tree'](case)) == original and check(case)
"#;

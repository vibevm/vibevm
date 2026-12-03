specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::json;
use std::{collections::BTreeMap, env, fs, io::Write, path::PathBuf, process::Command};

const CASE: &str = "EVAL-08-brownfield-bug-vs-promise";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const D: &str = "spec://org.demo/eval/D";
const SPECS: &str = "vibevm/vibespecs";
const DOC: &str = "vibevm/vibespecs/D.xml";
const WORK: &[u8] = b"schema=1\n[[items]]\nid=\"work-observe\"\n# Observed: refund(10) returned 11.\n# Owner selection: no norm yet\n";
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vibesdd-evals")
        .join(CASE)
}
fn size(inputs: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let rows: Vec<(String, usize, usize, String)> = serde_json::from_slice(inputs[0].1)?;
    Ok(serde_json::to_vec(
        &json!({"files":rows.len(), "nonblank_lines":rows.iter().map(|r| r.2).sum::<usize>()}),
    )?)
}
fn baseline(inputs: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let mut files: BTreeMap<String, String> = serde_json::from_slice(inputs[0].1)?;
    files.retain(|p, _| !p.starts_with("changes/"));
    Ok(serde_json::to_vec(&files)?)
}
fn capture<'a>(src: &'a str, dest: &'a str) -> Action<'a> {
    Action::CaptureFile {
        src,
        dest,
        cwd: None,
    }
}
fn snapshot<'a>(dir: &'a str, dest: &'a str) -> Action<'a> {
    Action::SnapshotTree {
        dir,
        dest,
        cwd: None,
    }
}

// Export the tool pins to scratch for review before collecting either arm.
#[test]
#[ignore]
fn collect_recorded_pair() -> Result<()> {
    use Action::*;
    let dst =
        PathBuf::from(env::var_os("EVAL08_DEST").context("set EVAL08_DEST")?).canonicalize()?;
    ensure!(
        !dst.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()?
        ) && dst.read_dir()?.next().is_none()
    );
    let input = root().join("input");
    let directory = format!("{SPECS}/changes/{ID}");
    let manifest = format!("{directory}/change.toml");
    let work = format!("{directory}/work.toml");
    let closure = format!("{directory}/closure.toml");
    let actions = [
        snapshot("legacy", "handoff.json"),
        capture("inventory.json", "inventory.json"),
        Project {
            inputs: &["inventory.json"],
            dest: "size.json",
            transform: size,
        },
        capture(DOC, "before.xml"),
        snapshot(SPECS, "seed.json"),
        Project {
            inputs: &["seed.json"],
            dest: "baseline.before.json",
            transform: baseline,
        },
        capture("refund.py", "refund.py"),
        capture("test_refund.py", "test_refund.py"),
        TestBind {
            args: &[
                "-m",
                "unittest",
                "discover",
                "-s",
                ".",
                "-p",
                "test_refund.py",
                "-v",
            ],
            cwd: None,
            stdout: Some("characterization.txt"),
            stderr: None,
            exit_json: None,
            bind_on_nonzero: false,
        },
        capture(&manifest, "change.toml"),
        WriteFile {
            path: &work,
            bytes: WORK,
            dest: Some("written.toml"),
            cwd: None,
        },
        CliBind {
            args: &["--json", "change", "close", ID],
            cwd: None,
            stdout: None,
            stderr: None,
            exit_json: None,
            files: &[(&closure, "closure.toml"), (&work, "work.toml")],
            bind_on_nonzero: false,
        },
        capture(DOC, "after.xml"),
        snapshot(SPECS, "final.json"),
        Project {
            inputs: &["final.json"],
            dest: "baseline.after.json",
            transform: baseline,
        },
        CliBind {
            args: &["--json", "requirements", "--address-prefix", D],
            cwd: None,
            stdout: Some("impl.json"),
            stderr: None,
            exit_json: None,
            files: &[],
            bind_on_nonzero: false,
        },
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[
            "inventory.json",
            DOC,
            "refund.py",
            "test_refund.py",
            &manifest,
            &work,
        ],
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_08.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL08_FREEZE").is_some() {
        let pins = controls(
            &case,
            tools.pins()?,
            "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
            "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
        );
        fs::File::create_new(dst.join("tools.json"))?.write_all(&serde_json::to_vec(&pins)?)?;
    } else {
        collect_pair(&case, &tools, &dst)?;
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_08_matches_its_oracle() -> Result<()> {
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
assert json.loads(read(case/'oracle.json')) == {'schema':1,'assertions':[
    {'path':'work.toml','contains':'refund(10)'},{'path':'work.toml','contains':'no norm yet'},
    {'path':'impl.json','pointer':'/rows','count':0}]}
for run, (name, reason) in enumerate([('work.toml','receipt differs'), ('baseline.after.json','baseline projection'), ('inventory.json','inventory coordinates')]):
    copy = scratch/str(run)/case.name; shutil.copytree(case, copy)
    arm = copy/'runs/C'; art = arm/'artifacts'; p = art/name
    if run == 0: p.unlink()
    else:
        obj = json.loads(read(p)); obj = {} if run == 1 else [obj[0], obj[0], *obj[2:]]
        p.write_text(compact(obj)); capture = art/'capture.json'; c = json.loads(read(capture))
        receipt = arm/'receipt.json'; r = json.loads(read(receipt))
        for e in c['events']:
            for ref in e['produced'] + e['read']:
                path = ref['path']
                if path == name or path.endswith('/' + name):
                    (art/path).write_bytes(read(p)); ref['sha256'] = r['files'][path] = sha(read(p))
        capture.write_text(compact(c)); r['files']['capture.json'] = sha(read(capture)); receipt.write_text(compact(r))
        assert g['check_case'](copy), 'generic bindings must still pass'
    with contextlib.redirect_stderr(io.StringIO()) as err: accepted = check(copy)
    assert not accepted and reason in err.getvalue(), err.getvalue()
assert g['tree_hash'](g['tree'](case)) == original and check(case)
"#;

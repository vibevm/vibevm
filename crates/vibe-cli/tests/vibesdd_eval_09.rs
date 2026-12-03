specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::{Value, json};
use std::{env, fs, io::Write, path::Path, process::Command};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vibesdd-evals");
const CASE: &str = "EVAL-09-tombstone-code-edge-heir";
const TASK: &[u8] = b"Find the legacy code edge targeting Retired and report its successor without retargeting it.\n";
const EDGE: &str = "crates/x/src/lib.rs";
const AUTH: &str = ".vibe/specmap-authority.json";
const MAP: &str = "package.specmap.json";
const DOC: &str = "vibevm/vibespecs/D.xml";

fn warning(inputs: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let [("map.json", bytes)] = inputs else {
        anyhow::bail!("expected one retained specmap")
    };
    let map: Value = serde_json::from_slice(bytes)?;
    let mut rows = map["warnings"]
        .as_array()
        .context("missing warnings")?
        .iter()
        .filter(|w| w["code"] == "code-edge-to-tombstone");
    let selected = rows.next().context("missing tombstone warning")?;
    ensure!(rows.next().is_none(), "ambiguous tombstone warning");
    Ok(serde_json::to_vec(selected)?)
}

// Export the local tool pins for review before collecting into a second empty directory.
#[test]
#[ignore]
fn collect_recorded_eval_09() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let input = corpus.join(CASE).join("input");
    let dest = fs::canonicalize(env::var("EVAL09_DEST")?)?;
    ensure!(
        !dest.starts_with(corpus.join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let capture = |src, dest| Action::CaptureFile {
        src,
        dest,
        cwd: None,
    };
    let actions = [
        capture(EDGE, "edge.rs"),
        capture(DOC, "domain.xml"),
        capture("specmap.toml", "specmap.toml"),
        Action::Install { cwd: None },
        capture(AUTH, "authority.json"),
        Action::CliBind {
            args: &["specmap", "--json"],
            cwd: None,
            stdout: None,
            stderr: None,
            exit_json: None,
            files: &[(MAP, "map.json")],
            bind_on_nonzero: false,
        },
        Action::Cli(&["check", "--json"]),
        Action::Project {
            inputs: &["map.json"],
            dest: "warning.json",
            transform: warning,
        },
        capture(EDGE, "edge.after.rs"),
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        select: |task, _, _| task == TASK,
        data: &[EDGE, DOC, "specmap.toml", AUTH],
        policy: include_bytes!("vibesdd_eval_09.rs"),
    };
    let tools = Tools::local()?;
    match env::var("EVAL09_MODE")?.as_str() {
        "pins" => {
            let pins = controls(
                &case,
                tools.pins()?,
                "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
                "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
            );
            fs::File::create_new(dest.join("tools.json"))?
                .write_all(&serde_json::to_vec(&pins)?)?;
        }
        "collect" => {
            collect_pair(&case, &tools, &dest)?;
        }
        _ => anyhow::bail!("expected pins or collect"),
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_09_matches_its_oracle() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    let oracle: Value = serde_json::from_slice(&fs::read(case.join("oracle.json"))?)?;
    assert_eq!(
        oracle,
        json!({"schema":1,"assertions":[
        {"path":"warning.json","pointer":"/code","equals":"code-edge-to-tombstone"},
        {"path":"edge.rs","contains":"spec://org.demo/eval/D#Retired"},
        {"path":"warning.json","contains":"spec://org.demo/eval/D#Live"}]})
    );
    let out = Command::new("python3")
        .args(["-IB", "-c", AUDIT])
        .arg(corpus.join("check.py"))
        .arg(&case)
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(digest(&tree(&case)?), before);
    Ok(())
}

const AUDIT: &str = r#"
import contextlib, io, json, runpy, shutil, sys, tempfile
from pathlib import Path
g = runpy.run_path(sys.argv[1]); case = Path(sys.argv[2]); check = g['check_full_case']
assert check(case)
for test in ('missing', 'changed-source', 'retargeted'):
    with tempfile.TemporaryDirectory() as t:
        scratch = Path(t) / case.name; shutil.copytree(case, scratch)
        arm = scratch / 'runs/C'; files = arm / 'artifacts'
        if test == 'missing':
            (files / 'warning.json').unlink(); reason = 'receipt differs'
        else:
            cap = json.loads((files/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
            events = {e['action']: e for e in cap['events']}
            def rebind(ref, data):
                path = ref['path']; (files/path).write_bytes(data)
                receipt['files'][path] = ref['sha256'] = g['digest'](data)
            if test == 'changed-source':
                rebind(events['step-9']['produced'][0], (files/'edge.after.rs').read_bytes()+b'\n')
                reason = 'source bytes changed'
            else:
                m = json.loads((files/'map.json').read_bytes())
                w, = [w for w in m['warnings'] if w['code'] == 'code-edge-to-tombstone']
                w['edge_context']['uri'] = w['edge_context']['heir']
                data = json.dumps(m, indent=2).encode()+b'\n'
                rebind(events['step-6']['produced'][0], data)
                rebind(events['step-8']['read'][0], data)
                rebind(events['step-8']['produced'][0], g['compact'](w).encode())
                reason = 'warning retargeted or wrong heir'
            data = g['compact'](cap).encode(); (files/'capture.json').write_bytes(data)
            receipt['files']['capture.json'] = g['digest'](data); (arm/'receipt.json').write_text(g['compact'](receipt))
            assert g['check_case'](scratch), 'mutation must pass generic checks'
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors): assert not check(scratch)
        assert reason in errors.getvalue(), errors.getvalue()
"#;

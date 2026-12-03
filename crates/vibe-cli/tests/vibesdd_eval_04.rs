specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::json;
use std::{env, fs, io::Write, path::Path, process::Command};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vibesdd-evals");
const CASE: &str = "EVAL-04-prefold-coverage-missing-target";
const CHANGE: &str = "chg-0123456789abcdef0123456789abcdef";
const DOC: &str = "spec://org.demo/eval/D";
const SRC: &str = "vibevm/vibespecs/D.xml";
const AUTH: &str = ".vibe/specmap-authority.json";
const TASK: &[u8] = b"Measure coverage of a proposed requirement before it is folded.\n";

fn report(args: &'static [&'static str], name: &'static str) -> Action<'static> {
    Action::CliBind {
        args,
        cwd: None,
        stdout: Some(name),
        stderr: None,
        exit_json: None,
        files: &[],
        bind_on_nonzero: false,
    }
}
fn capture(src: &'static str, dest: &'static str) -> Action<'static> {
    Action::CaptureFile {
        src,
        dest,
        cwd: None,
    }
}
fn add(change: &str, target: &str, title: &str) -> Vec<String> {
    [
        "--json", "change", "op", "add", "--change", change, "--parent", DOC, "--target", target,
        "--title", title, "--kind", "req", "--pin",
    ]
    .map(str::to_string)
    .to_vec()
}

// Explicit collection only. First export the pins, review and freeze them, then collect
// into a different empty directory. Neither operation writes to the case directory.
#[test]
#[ignore]
fn collect_recorded_eval_04() -> Result<()> {
    let input = Path::new(CORPUS).join(CASE).join("input");
    let dest = fs::canonicalize(env::var("EVAL04_DEST")?)?;
    ensure!(
        !dest.starts_with(Path::new(CORPUS).join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let control = add(
        "mapped-control",
        "spec://org.demo/eval/D#MappedControl",
        "Mapped control",
    );
    let receipt = add(CHANGE, "spec://org.demo/eval/D#Receipt", "Receipt");
    let control: Vec<_> = control.iter().map(String::as_str).collect();
    let receipt: Vec<_> = receipt.iter().map(String::as_str).collect();
    let actions = [
        Action::Cli(&["--json", "spec", "new", "D.xml", "--title", "Domain"]),
        Action::Cli(&[
            "--json",
            "change",
            "new",
            "--id",
            "mapped-control",
            "--title",
            "Baseline",
        ]),
        Action::Cli(&control),
        Action::Cli(&["--json", "change", "apply", "mapped-control"]),
        Action::Install { cwd: None },
        capture(AUTH, "authority.json"),
        capture("specmap.toml", "specmap.toml"),
        capture("crates/x/src/lib.rs", "lib.rs"),
        Action::Cli(&[
            "--json",
            "change",
            "new",
            "--id",
            CHANGE,
            "--title",
            "Propose receipt",
        ]),
        Action::Cli(&receipt),
        capture(SRC, "before.xml"),
        report(
            &[
                "units",
                "--space",
                "baseline",
                "--address-prefix",
                DOC,
                "--json",
            ],
            "baseline.json",
        ),
        report(&["coverage", "--prefix", DOC, "--json"], "mapped.json"),
        Action::McpBind {
            tool: "coverage_query",
            args: json!({"prefix":DOC}),
            out: "mapped-mcp.json",
            cwd: None,
        },
        report(&["coverage", "--change", CHANGE, "--json"], "coverage.json"),
        capture(SRC, "after.xml"),
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        select: |task, _, _| task == TASK,
        data: &[SRC, AUTH, "specmap.toml", "crates/x/src/lib.rs"],
        policy: include_bytes!("vibesdd_eval_04.rs"),
    };
    let tools = Tools::local()?;
    match env::var("EVAL04_MODE")?.as_str() {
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
fn recorded_eval_04_matches_its_oracle() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    let rows = json!([
        {"path":"coverage.json","pointer":"/rows/0/address","equals":"spec://org.demo/eval/D#Receipt"},
        {"path":"coverage.json","pointer":"/rows/0/coverage_state","equals":"target-missing-from-map"},
        {"path":"coverage.json","pointer":"/denominator","equals":"change"}
    ]);
    let oracle: serde_json::Value = serde_json::from_slice(&fs::read(case.join("oracle.json"))?)?;
    assert_eq!(oracle, json!({"schema":1,"assertions":rows}));
    let out = Command::new("python3")
        .args(["-IB", "-c", AUDIT])
        .arg(corpus.join("check.py"))
        .arg(case.as_path())
        .output()
        .context("run recorded case checker")?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(before, digest(&tree(&case)?));
    Ok(())
}
const AUDIT: &str = r#"
import contextlib, io, json, runpy, shutil, sys, tempfile
from pathlib import Path
g = runpy.run_path(sys.argv[1]); case = Path(sys.argv[2]); check = g['check_full_case']
assert check(case)
for test in ('missing', 'changed-source', 'missing-control'):
    with tempfile.TemporaryDirectory() as t:
        scratch = Path(t) / case.name; shutil.copytree(case, scratch)
        arm = scratch / 'runs/C'; files = arm / 'artifacts'
        if test == 'missing':
            (files / 'coverage.json').unlink(); reason = 'receipt differs'
        else:
            cap = json.loads((files/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
            def rebind(ref, data):
                path = ref['path']; (files/path).write_bytes(data)
                receipt['files'][path] = ref['sha256'] = g['digest'](data)
            if test == 'changed-source':
                e = next(e for e in cap['events'] if e['action']=='step-16')
                rebind(e['produced'][0], (files/'after.xml').read_bytes()+b'\n'); reason = 'baseline bytes changed'
            else:
                e = next(e for e in cap['events'] if e['action']=='step-13')
                report = json.loads((files/'mapped.json').read_bytes()); report['rows']=[]
                data = json.dumps(report).encode(); rebind(e['stdout'], data); rebind(e['produced'][0], data)
                reason = 'mapped control missing'
            data = g['compact'](cap).encode(); (files/'capture.json').write_bytes(data)
            receipt['files']['capture.json'] = g['digest'](data); (arm/'receipt.json').write_text(g['compact'](receipt))
            assert g['check_case'](scratch), 'mutation must pass generic checks'
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors): assert not check(scratch)
        assert reason in errors.getvalue(), errors.getvalue()
"#;

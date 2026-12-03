specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[allow(dead_code)]
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::json;
use std::{env, fs, path::PathBuf, process::Command};

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const CASE: &str = "EVAL-03-clarify-material-unknowns";
fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vibesdd-evals")
}

// Explicit maintenance run; freeze controls in empty scratch, review, then collect there separately.
#[test]
#[ignore]
fn collect_timeout_observations() -> Result<()> {
    let dest = PathBuf::from(env::var_os("EVAL03_SCRATCH").expect("set scratch directory"))
        .canonicalize()?;
    ensure!(!dest.starts_with(corpus().join("../..").canonicalize()?));
    ensure!(dest.read_dir()?.next().is_none());
    let input = corpus().join(CASE).join("input");
    const MANIFEST: &str =
        "vibevm/vibespecs/changes/chg-0123456789abcdef0123456789abcdef/change.toml";
    const INTENT: &str = "vibevm/vibespecs/changes/chg-0123456789abcdef0123456789abcdef/intent.md";
    const DOC: &str = "vibevm/vibespecs/D.xml";
    let bind = |args, stdout, files| Action::CliBind {
        args,
        stdout,
        files,
        bind_on_nonzero: false,
        stderr: None,
        exit_json: None,
        cwd: None,
    };
    let actions = [
        Action::Cli(&["--json", "spec", "new", "D.xml", "--title", "Domain"]),
        bind(
            &["--json", "change", "questions", ID],
            None,
            &[
                (MANIFEST, "initial.toml"),
                (INTENT, "initial-intent.md"),
                (DOC, "initial.xml"),
            ],
        ),
        Action::Cli(&["--json", "change", "ask", ID, "Timeout: how many seconds?"]),
        bind(
            &["--json", "change", "questions", ID],
            Some("questions.json"),
            &[
                (MANIFEST, "change.toml"),
                (INTENT, "intent.md"),
                (DOC, "baseline.xml"),
            ],
        ),
        bind(
            &["--json", "change", "review", ID],
            Some("review.json"),
            &[],
        ),
        Action::Mcp("change_review", json!({"id":ID})),
    ];
    let case = Case {
        id: CASE,
        input: &input,
        actions: &actions,
        data: &[],
        select: |task, _, _| !task.is_empty(),
        frozen: digest(&tree(&input)?),
        policy: include_bytes!("vibesdd_eval_03.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL03_FREEZE").is_some() {
        let c = controls(
            &case,
            tools.pins()?,
            "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
            "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
        );
        fs::write(dest.join("tools.json"), serde_json::to_vec(&c)?)?;
    } else {
        collect_pair(&case, &tools, &dest)?;
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_03_matches_its_oracle() -> Result<()> {
    let corpus = corpus().canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(case.join("oracle.json"))?)?,
        json!({"schema":1,"assertions":[
        {"path":"review.json","pointer":"/open_questions/0/state","equals":"open"},
        {"path":"questions.json","pointer":"/questions","count":1},
        {"path":"questions.json","pointer":"/questions/0/state","equals":"open"}]})
    );
    let scratch = tempfile::tempdir()?;
    let out = Command::new("python3")
        .args(["-IB", "-c", AUDIT])
        .arg(corpus.join("check.py"))
        .arg(case.clone())
        .arg(scratch.path())
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(digest(&tree(&case)?), before);
    Ok(())
}

const AUDIT: &str = r#"
import json, runpy, shutil, sys
from pathlib import Path
checker, case, scratch = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
check = g['check_full_case']; assert check(case)
for test in ('missing', 'disagree', 'units'):
    work = scratch / test / case.name; shutil.copytree(case, work)
    arm = work / 'runs/C'; root = arm / 'artifacts'
    if test == 'missing': (root/'review.json').unlink()
    else:
        cap = json.loads((root/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
        def write(p, raw):
            (root/p).write_bytes(raw); receipt['files'][p] = g['digest'](raw)
        for e in cap['events']:
            if test == 'units': e['argv'] = [s.replace('Timeout: how many seconds?', 'What units should the timeout use?') for s in e['argv']]
            for ref in [e['stdout'], *e['produced']]:
                p = ref['path']; raw = (root/p).read_bytes()
                if test == 'units': raw = raw.replace(b'Timeout: how many seconds?', b'What units should the timeout use?')
                elif p == 'questions.json': raw = raw.replace(b'"q-1"', b'"q-2"')
                write(p, raw); ref['sha256'] = receipt['files'][p]
        write('capture.json', g['compact'](cap).encode()); (arm/'receipt.json').write_text(g['compact'](receipt))
        assert g['check_case'](work), test
        verify = runpy.run_path(str(checker.with_name('verify_03.py')))['verify']
        if test == 'units': assert verify(work, 'C') == (True, False)
        else:
            try: verify(work, 'C')
            except ValueError as exc: assert str(exc) == 'unbound stdout projection'
            else: raise AssertionError('accepted substituted question report')
    assert not check(work), test
assert check(case)
"#;

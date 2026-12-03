specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[allow(dead_code)]
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::json;
use std::{env, fs, path::PathBuf, process::Command};

const CASE: &str = "EVAL-05-stale-base-then-child-unaccounted";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const DOC: &str = "vibevm/vibespecs/D.xml";
macro_rules! change_file {
    ($p:literal) => {
        concat!(
            "vibevm/vibespecs/changes/chg-0123456789abcdef0123456789abcdef/",
            $p
        )
    };
}
const DELTA: &str = change_file!("delta.toml");
const LIMIT: &str = change_file!("payload/op-limit.xml");
const RETRY: &str = change_file!("payload/op-retry.xml");
fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vibesdd-evals")
}
fn payload(key: &str, text: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <{key} title=\"{key}\" kind=\"req\" key=\"{key}\">\n    <p>{text}</p>\n  </{key}>\n</spec>\n"
    )
}

#[test]
#[ignore]
fn collect_reconciliation() -> Result<()> {
    let dest = PathBuf::from(env::var("EVAL05_SCRATCH")?).canonicalize()?;
    ensure!(
        !dest.starts_with(corpus().join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let input = corpus().join(CASE).join("input");
    let advanced = fs::read(input.join("advanced.xml"))?;
    let limit = payload("Limit", "Limit 20; audit enabled.");
    let retry = payload("Retry", "Three retries; backoff enabled.");
    let bind = |args, name, files| Action::CliBind {
        args,
        stdout: Some(name),
        files,
        cwd: None,
        stderr: None,
        exit_json: None,
        bind_on_nonzero: true,
    };
    let write = |path, bytes, dest| Action::WriteFile {
        path,
        bytes,
        dest: Some(dest),
        cwd: None,
    };
    let snap = |dest| Action::SnapshotTree {
        dir: "vibevm/vibespecs",
        dest,
        cwd: None,
    };
    let plan = &["--json", "change", "apply", ID, "--plan-only"];
    let review = &["--json", "change", "review", ID];
    let actions = [
        bind(
            review,
            "prestale.json",
            &[
                (DELTA, "original-delta.toml"),
                (DOC, "original.xml"),
                (LIMIT, "limit.old.xml"),
                (RETRY, "retry.old.xml"),
            ],
        ),
        write(DOC, &advanced, "advanced.xml"),
        bind(plan, "first.json", &[(DOC, "live.xml")]),
        write(LIMIT, limit.as_bytes(), "limit.edit.xml"),
        bind(
            plan,
            "after-limit.json",
            &[
                (DELTA, "limit.delta.toml"),
                (LIMIT, "limit.after.xml"),
                (RETRY, "retry.before.xml"),
            ],
        ),
        write(RETRY, retry.as_bytes(), "retry.edit.xml"),
        bind(
            plan,
            "after-retry.json",
            &[
                (DELTA, "retry.delta.toml"),
                (LIMIT, "limit.before-pin.xml"),
                (RETRY, "retry.after.xml"),
            ],
        ),
        bind(
            &["--json", "change", "pin", ID, "--refresh"],
            "refresh.json",
            &[
                (DELTA, "refreshed.toml"),
                (LIMIT, "limit.final.xml"),
                (RETRY, "retry.final.xml"),
            ],
        ),
        bind(review, "second.json", &[]),
        snap("baseline.before.json"),
        bind(&["--json", "change", "apply", ID], "refusal.json", &[]),
        snap("baseline.after.json"),
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[DOC, LIMIT, RETRY],
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_05.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL05_FREEZE").is_some() {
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
fn recorded_eval_05_matches_its_oracle() -> Result<()> {
    let corpus = corpus().canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(case.join("oracle.json"))?)?,
        json!({"schema":1,"assertions":[
        {"path":"first.json","pointer":"/operations/0/code","equals":"stale-base"},
        {"path":"second.json","pointer":"/operations/0/code","equals":"child-unaccounted"},
        {"path":"second.json","pointer":"/would_drop/0/missing/0","equals":"Keep"},
        {"path":"refusal.json","pointer":"/outcome","equals":"refused"}]})
    );
    let scratch = tempfile::tempdir()?;
    let out = Command::new("python3")
        .args(["-IB", "-c", AUDIT])
        .arg(corpus.join("check.py"))
        .arg(&case)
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
import contextlib, io, json, runpy, shutil, sys
from pathlib import Path
checker, case, scratch = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
check = g['check_full_case']; assert check(case)
for test in ('missing', 'disagree', 'backoff'):
    work = scratch / test / case.name; shutil.copytree(case, work)
    arm = work / 'runs/C'; root = arm / 'artifacts'
    if test == 'missing': (root/'first.json').unlink(); reason = 'receipt differs'
    else:
        cap = json.loads((root/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
        def write(p, raw):
            (root/p).write_bytes(raw); receipt['files'][p] = g['digest'](raw)
        retry = (root/'retry.edit.xml').read_bytes(); old = b'Three retries; backoff enabled.'; new = b'Three retries.'
        updated = retry.replace(old, new); assert updated != retry
        second = json.loads((root/'second.json').read_bytes())['operations'][1]
        unit = second['after_text'].encode().replace(old,new)
        changes = [(old,new),(g['digest'](retry).encode(),g['digest'](updated).encode()),
                   (second['planned_digest'].encode(), b'sha256:'+g['digest'](b'vibe-unit-digest-v1\0'+unit).encode())]
        for e in cap['events']:
            for ref in [e['stdout'], *e['produced']]:
                p = ref['path']; raw = (root/p).read_bytes()
                if test == 'disagree' and p == 'second.json': raw += b'\n'
                elif test == 'backoff' and e['action'].startswith('step-') and int(e['action'][5:]) >= 6:
                    for src, dst in changes: raw = raw.replace(src,dst)
                write(p, raw); ref['sha256'] = receipt['files'][p]
        write('capture.json', g['compact'](cap).encode()); (arm/'receipt.json').write_text(g['compact'](receipt))
        assert g['check_case'](work), test
        reason = 'unbound second.json' if test == 'disagree' else '"C_task":false'
    errors = io.StringIO()
    with contextlib.redirect_stderr(errors): assert not check(work), test
    assert reason in errors.getvalue(), errors.getvalue()
assert check(case)
"#;

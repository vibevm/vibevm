specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::{Value, json};
use std::{env, fs, io::Write, path::Path, process::Command};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vibesdd-evals");
const CASE: &str = "EVAL-06-two-branch-git-merge-replay";
const TASK: &[u8] =
    b"Review branch B for integration into main after both branches folded locally.\n";
const DOC: &str = "vibevm/vibespecs/D.xml";
const A: &str = "chg-0123456789abcdef0123456789abcdef";
const B: &str = "chg-1123456789abcdef0123456789abcdef";

// Each optional ` > name` binds command stdout, or (for read) the named workspace file.
fn branch(branch: &str, change: &str, op: &str, side: &str) -> String {
    let dir = format!("vibevm/vibespecs/changes/{change}");
    format!("vibe --json change new --id {change} --title {branch}
        vibe --json change op retext --change {change} --op-id {op} --target spec://org.demo/eval/D#Limit --body-file {branch}.txt --pin
        read {dir}/delta.toml > {side}-delta.toml
        vibe --json change apply {change} > {side}.json
        vibe --json change close {change} > {side}-close.json
        git add -- {DOC} {dir}
        git commit -qm {branch}
        git rev-parse {branch} > {branch}-oid.txt
        git show @{{{branch}-oid.txt}}:{DOC} > {branch}.xml")
}

#[test]
#[ignore]
fn collect_recorded_eval_06() -> Result<()> {
    let input = Path::new(CORPUS).join(CASE).join("input");
    let dest = fs::canonicalize(env::var("EVAL06_DEST")?)?;
    ensure!(
        !dest.starts_with(Path::new(CORPUS).join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let plan = format!(
        "git init -q -b main
        git add -- vibe.toml {DOC}
        git commit -qm base
        git branch feature
        git show HEAD:{DOC} > base.xml
        {}
        git switch -q feature
        {}
        git merge-tree --write-tree @{{main-oid.txt}} @{{feature-oid.txt}} > merge-tree.txt
        git show @{{merge-tree.txt}}:{DOC} > merged.xml
        vibe --json change review {B} --against main > replay.json",
        branch("main", A, "op-001", "a"),
        branch("feature", B, "op-002", "b")
    );
    let commands: Vec<_> = plan
        .lines()
        .map(|line| {
            let (cmd, name) = line
                .trim()
                .split_once(" > ")
                .map_or((line.trim(), None), |(s, n)| (s, Some(n)));
            (cmd.split_ascii_whitespace().collect::<Vec<_>>(), name)
        })
        .collect();
    let mut actions = Vec::new();
    let mut data = Vec::new();
    for (argv, name) in &commands {
        let args = &argv[1..];
        actions.push(match argv[0] {
            "git" => Action::Git {
                args,
                cwd: None,
                stdout: *name,
                bind_on_nonzero: false,
            },
            "vibe" => Action::CliBind {
                args,
                cwd: None,
                stdout: *name,
                stderr: None,
                exit_json: None,
                files: &[],
                bind_on_nonzero: false,
            },
            "read" => {
                data.push(args[0]);
                Action::CaptureFile {
                    src: args[0],
                    dest: name.unwrap(),
                    cwd: None,
                }
            }
            _ => anyhow::bail!("unknown case command"),
        });
    }
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &data,
        select: |task, _, _| task == TASK,
        policy: include_bytes!("vibesdd_eval_06.rs"),
    };
    let tools = Tools::local()?;
    match env::var("EVAL06_MODE")?.as_str() {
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
fn recorded_eval_06_matches_its_oracle() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    let oracle: Value = serde_json::from_slice(&fs::read(case.join("oracle.json"))?)?;
    assert_eq!(
        oracle,
        json!({"schema":1,"assertions":[
        {"path":"a.json","pointer":"/outcome","equals":"applied"},
        {"path":"b.json","pointer":"/outcome","equals":"applied"},
        {"path":"replay.json","pointer":"/target_ref","equals":"main"},
        {"path":"replay.json","pointer":"/operations/0/code","equals":"stale-base"},
        {"path":"merged.xml","contains":"Last value is 21."}]})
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
    assert_eq!(before, digest(&tree(&case)?));
    Ok(())
}
const AUDIT: &str = r#"
import contextlib, io, json, runpy, shutil, sys, tempfile
from pathlib import Path
g = runpy.run_path(sys.argv[1]); case = Path(sys.argv[2]); check = g['check_full_case']
assert check(case)
for test in ('missing', 'wrong-target', 'unmerged', 'wrong-tree'):
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)/case.name; shutil.copytree(case, scratch)
        arm = scratch/'runs/C'; root = arm/'artifacts'
        if test == 'missing':
            (root/'a.json').unlink(); reason = 'receipt differs'
        else:
            cap = json.loads((root/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
            def producing(name):
                return next(e for e in cap['events'] if any(r['path']==name for r in e['produced']))
            def rewrite(e, data):
                for ref in [e['stdout'], *e['produced']]:
                    (root/ref['path']).write_bytes(data); receipt['files'][ref['path']] = ref['sha256'] = g['digest'](data)
            if test == 'wrong-target':
                r = json.loads((root/'replay.json').read_bytes()); r['target_oid'] = (root/'feature-oid.txt').read_text().strip()
                rewrite(producing('replay.json'), g['compact'](r).encode()); reason = 'replay target'
            elif test == 'unmerged':
                rewrite(producing('merged.xml'), (root/'feature.xml').read_bytes()); reason = 'merged paragraphs'
            else:
                producing('merged.xml')['argv'][-1] = 'HEAD:vibevm/vibespecs/D.xml'; reason = 'merged.xml invocation'
            data = g['compact'](cap).encode(); (root/'capture.json').write_bytes(data); receipt['files']['capture.json'] = g['digest'](data)
            (arm/'receipt.json').write_text(g['compact'](receipt))
            if test == 'wrong-tree':
                # Keep the paired argv equal so the generic checker reaches the tree-OID predicate.
                peer = scratch/'runs/B'; path = peer/'artifacts/capture.json'; pc = json.loads(path.read_bytes())
                next(e for e in pc['events'] if any(r['path']=='merged.xml' for r in e['produced']))['argv'][-1] = 'HEAD:vibevm/vibespecs/D.xml'
                data = g['compact'](pc).encode(); path.write_bytes(data); rp = peer/'receipt.json'; pr = json.loads(rp.read_bytes())
                pr['files']['capture.json'] = g['digest'](data); rp.write_text(g['compact'](pr))
            assert g['check_case'](scratch)
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors): assert not check(scratch)
        assert reason in errors.getvalue(), errors.getvalue()
"#;

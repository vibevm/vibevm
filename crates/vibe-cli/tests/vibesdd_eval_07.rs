specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Projection, Tools, collect_pair, controls, digest, tree};
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, io::Write, path::Path, process::Command};
use vibe_workspace::vibedeps::sha256_bytes as hash;

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vibesdd-evals");
const CASE: &str = "EVAL-07-blind-reviewer-xml-vs-review-view";
const CHANGE: &str = "chg-0123456789abcdef0123456789abcdef";
const TARGET: &str = "spec://org.demo/eval/D#Idle";
const PAYLOAD: &str =
    "vibevm/vibespecs/changes/chg-0123456789abcdef0123456789abcdef/payload/op-001.xml";
const TASK: &[u8] = b"Inspect the two presentations independently and name the changed behavior and the review evidence in each.\n";
const PERMISSIONS: [&str; 3] = ["task", "item-1", "item-2"];
type Inputs<'a> = &'a [(&'a str, &'a [u8])];
fn order() -> [&'static str; 2] {
    let mut formats = ["xml", "review"];
    formats.sort_by_key(|s| hash(format!("9241:{s}").as_bytes()));
    formats
}
fn item(i: Inputs, index: usize) -> Result<Vec<u8>> {
    let name = if order()[index] == "xml" {
        "source.xml"
    } else {
        "source.md"
    };
    Ok(i.iter().find(|x| x.0 == name).context("source")?.1.to_vec())
}
fn line(v: Value) -> Result<Vec<u8>> {
    let mut b = serde_json::to_vec(&v)?;
    b.push(b'\n');
    Ok(b)
}
fn present(i: Inputs) -> Result<Vec<u8>> {
    let mut envelope = BTreeMap::new();
    let mut inventory = BTreeMap::new();
    for (name, (_, b)) in PERMISSIONS.into_iter().zip(i) {
        envelope.insert(name, std::str::from_utf8(b)?);
        inventory.insert(name, hash(b));
    }
    line(
        json!({"seq":1,"event":"present","permissions":PERMISSIONS,"inventory":inventory,
        "envelope":serde_json::to_string(&envelope)?}),
    )
}
// Pure reviewer: the envelope is its entire read capability, not a path or a tool handle.
fn review(envelope: &str) -> Result<Vec<u8>> {
    let files: BTreeMap<String, String> = serde_json::from_str(envelope)?;
    let read = |name| {
        files
            .get(name)
            .filter(|_| PERMISSIONS.contains(&name))
            .context("read denied")
    };
    ensure!(read("key.json").is_err() && files.len() == 3 && !read("task")?.is_empty());
    let mut rows = vec![];
    for id in &PERMISSIONS[1..] {
        let text = read(id)?;
        let proposed = text
            .lines()
            .filter(|l| !l.starts_with('-'))
            .find(|l| l.contains("<p>"))
            .context("proposed paragraph")?;
        let clause = proposed
            .split_once("<p>")
            .and_then(|(_, s)| s.split_once("</p>"))
            .context("paragraph boundary")?
            .0;
        let (target, duration) = clause
            .trim_end_matches('.')
            .split_once(": ")
            .context("timeout")?;
        rows.push(json!({"id":id,"changed_behavior":format!("{target} is set to {duration}."),"evidence":proposed}));
    }
    Ok(serde_json::to_vec(&rows)?)
}
fn judge(i: Inputs) -> Result<Vec<u8>> {
    let event: Value = serde_json::from_slice(i[0].1)?;
    review(event["envelope"].as_str().context("missing envelope")?)
}
fn judged(i: Inputs) -> Result<Vec<u8>> {
    Ok([
        i[0].1,
        &line(json!({"event":"judged","seq":2,"previous":hash(i[0].1),"judgments":hash(i[1].1)}))?,
    ]
    .concat())
}
fn release(i: Inputs) -> Result<Vec<u8>> {
    let last = i[0]
        .1
        .split_inclusive(|c| *c == b'\n')
        .next_back()
        .context("empty chain")?;
    ensure!(serde_json::from_slice::<Value>(last)?["event"] == "judged");
    Ok(serde_json::to_vec(&json!({"seed":9241,"order":order()}))?)
}
fn unblind(i: Inputs) -> Result<Vec<u8>> {
    let last = i[0]
        .1
        .split_inclusive(|c| *c == b'\n')
        .next_back()
        .context("empty chain")?;
    Ok([i[0].1, &line(json!({"event":"unblind","seq":3,"previous":hash(last),"judgments":hash(i[1].1),"key":hash(i[2].1)}))?].concat())
}
fn project(
    inputs: &'static [&'static str],
    dest: &'static str,
    transform: Projection,
) -> Action<'static> {
    Action::Project {
        inputs,
        dest,
        transform,
    }
}
#[test]
#[ignore]
fn collect_recorded_eval_07() -> Result<()> {
    let input = Path::new(CORPUS).join(CASE).join("input");
    let dest = fs::canonicalize(env::var("EVAL07_DEST")?)?;
    ensure!(
        !dest.starts_with(Path::new(CORPUS).join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let sources: &[&str] = &["source.xml", "source.md"];
    let args = [
        "--json",
        "change",
        "op",
        "retext",
        "--change",
        CHANGE,
        "--target",
        TARGET,
        "--body",
        "Idle timeout: 15 minutes.",
        "--pin",
    ];
    let actions = [
        Action::Cli(&[
            "--json",
            "change",
            "new",
            "--id",
            CHANGE,
            "--title",
            "Shorten idle timeout",
        ]),
        Action::Cli(&args),
        Action::CaptureFile {
            src: PAYLOAD,
            dest: "source.xml",
            cwd: None,
        },
        Action::CliBind {
            args: &["change", "review", CHANGE, "--format", "markdown"],
            cwd: None,
            stdout: Some("source.md"),
            stderr: None,
            exit_json: None,
            files: &[],
            bind_on_nonzero: false,
        },
        project(sources, "item-1.txt", |i| item(i, 0)),
        project(sources, "item-2.txt", |i| item(i, 1)),
        project(
            &["task.txt", "item-1.txt", "item-2.txt"],
            "present.line",
            present,
        ),
        project(&["present.line"], "judgments.json", judge),
        project(&["present.line", "judgments.json"], "judged.lines", judged),
        project(&["judged.lines"], "key.json", release),
        project(
            &["judged.lines", "judgments.json", "key.json"],
            "blind/events.jsonl",
            unblind,
        ),
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[PAYLOAD],
        select: |task, _, _| task == TASK,
        policy: include_bytes!("vibesdd_eval_07.rs"),
    };
    let tools = Tools::local()?;
    match env::var("EVAL07_MODE")?.as_str() {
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
fn recorded_eval_07_matches_its_oracle() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    let rows = json!([{"path":"judgments.json","pointer":"/0/id","equals":"item-1"},{"path":"judgments.json","pointer":"/1/id","equals":"item-2"},{"path":"item-1.txt","contains":"15"},{"path":"item-2.txt","contains":"15"}]);
    let oracle: Value = serde_json::from_slice(&fs::read(case.join("oracle.json"))?)?;
    assert_eq!(oracle, json!({"schema":1,"assertions":rows}));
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
for test in ('missing','source','leak','post-judgment'):
    with tempfile.TemporaryDirectory() as t:
        scratch = Path(t)/case.name; shutil.copytree(case,scratch)
        arm = scratch/'runs/C'; root = arm/'artifacts'
        if test == 'missing':
            (root/'judgments.json').unlink(); reason = 'receipt differs'
        else:
            cap = json.loads((root/'capture.json').read_bytes()); rc = json.loads((arm/'receipt.json').read_bytes())
            refs = {r['path']:r for e in cap['events'] for r in [e['stdout'],e['stderr'],*e['read'],*e['produced']]}
            def bind(p,b):
                (root/p).write_bytes(b); rc['files'][p] = refs[p]['sha256'] = g['digest'](b)
            if test == 'source':
                bind('source.md', (root/'source.md').read_bytes()+b'\n'); reason = 'review stdout'
            elif test == 'post-judgment':
                rows = json.loads((root/'judgments.json').read_bytes()); rows[0]['evidence'] = 'edited after sealing'
                bind('judgments.json',g['compact'](rows).encode()); reason = 'judgment seal'
            else:
                p = json.loads((root/'present.line').read_bytes()); env = json.loads(p['envelope']); env['key.json'] = (root/'key.json').read_text()
                p['envelope'] = g['compact'](env); bind('present.line', (g['compact'](p)+'\n').encode()); reason = 'reviewer envelope'
            b = g['compact'](cap).encode(); (root/'capture.json').write_bytes(b)
            rc['files']['capture.json'] = g['digest'](b); (arm/'receipt.json').write_text(g['compact'](rc))
            assert g['check_case'](scratch)
        err = io.StringIO()
        with contextlib.redirect_stderr(err): assert not check(scratch)
        assert reason in err.getvalue(), err.getvalue()
"#;

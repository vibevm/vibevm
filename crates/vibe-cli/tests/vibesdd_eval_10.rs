specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::{Value, json};
use std::{env, fs, io::Write, path::Path, process::Command};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/vibesdd-evals");
const CASE: &str = "EVAL-10-specdoc5-markdown-roundtrip";
const TASK: &[u8] = b"Compare native Markdown and XML versions of the same requirement, then fold the wording edit from ten to nine in both native documents and preserve their metadata.\n";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const LIMIT: &str = "spec://org.demo/eval/D#Limit";
const DELTA: &str = "vibevm/vibespecs/changes/chg-0123456789abcdef0123456789abcdef/delta.toml";

fn cli<'a>(
    args: &'a [&'a str],
    stdout: Option<&'a str>,
    files: &'a [(&'a str, &'a str)],
) -> Action<'a> {
    Action::CliBind {
        args,
        cwd: None,
        stdout,
        stderr: None,
        exit_json: None,
        files,
        bind_on_nonzero: false,
    }
}

#[test]
#[ignore]
fn collect_recorded_eval_10() -> Result<()> {
    let input = Path::new(CORPUS).join(CASE).join("input");
    let dest = fs::canonicalize(env::var("EVAL10_DEST")?)?;
    ensure!(
        !dest.starts_with(Path::new(CORPUS).join("../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let mut actions = Vec::new();
    for (ext, file, before, delta, report, after) in [
        (
            "xml",
            "D.xml",
            &[("vibevm/vibespecs/D.xml", "xml-before.xml")],
            &[(DELTA, "xml-delta.toml")],
            "xml-apply.json",
            &[("vibevm/vibespecs/D.xml", "xml-after.xml")],
        ),
        (
            "md",
            "D.md",
            &[("vibevm/vibespecs/D.md", "md-before.md")],
            &[(DELTA, "md-delta.toml")],
            "md-apply.json",
            &[("vibevm/vibespecs/D.md", "D.md")],
        ),
    ] {
        let fmt: &[&str] = if file == "D.xml" {
            &["--json", "spec", "fmt", "D.xml"]
        } else {
            &["--json", "spec", "fmt", "D.md"]
        };
        actions.extend([
            Action::Chdir(ext),
            cli(fmt, None, before),
            cli(
                &["--json", "change", "new", "--id", ID, "--title", "Limit"],
                None,
                &[],
            ),
            cli(
                &[
                    "--json",
                    "change",
                    "op",
                    "retext",
                    "--change",
                    ID,
                    "--op-id",
                    "op-001",
                    "--target",
                    LIMIT,
                    "--body",
                    "Maximum is nine.",
                    "--pin",
                ],
                None,
                delta,
            ),
            cli(&["--json", "change", "apply", ID], Some(report), after),
            cli(&["--json", "units", "--address-prefix", LIMIT], None, &[]),
        ]);
    }
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[],
        select: |task, _, _| task == TASK,
        policy: include_bytes!("vibesdd_eval_10.rs"),
    };
    let tools = Tools::local()?;
    match env::var("EVAL10_MODE")?.as_str() {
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
fn recorded_eval_10_matches_its_oracle() -> Result<()> {
    let corpus = Path::new(CORPUS).canonicalize()?;
    let case = corpus.join(CASE);
    let before = digest(&tree(&case)?);
    let oracle: Value = serde_json::from_slice(&fs::read(case.join("oracle.json"))?)?;
    assert_eq!(
        oracle,
        json!({"schema":1,"assertions":[
        {"path":"D.md","contains":"Maximum is nine."},
        {"path":"D.md","contains":"@relates:references spec://org.demo/eval/D#Peer"},
        {"path":"D.md","contains":"label=\"domain:cash\""}]})
    );
    for arm in ["B", "C"] {
        let root = case.join("runs").join(arm).join("artifacts");
        let mut pairs = Vec::new();
        for (ext, end) in [("xml", "xml-after.xml"), ("md", "D.md")] {
            let read = |file: &str| fs::read_to_string(root.join(file));
            let hash = |source: &str| -> Result<_> {
                let doc = if ext == "xml" {
                    vibe_specdoc::from_xml(source)?
                } else {
                    vibe_specdoc::from_markdown(source)?
                };
                let [limit, peer] = doc.sections.as_slice() else {
                    anyhow::bail!("expected two units")
                };
                ensure!(limit.id.as_deref() == Some("Limit") && peer.id.as_deref() == Some("Peer"));
                Ok(vibe_specdoc::unit_digest(limit))
            };
            let delta: toml::Value = toml::from_str(&read(&format!("{ext}-delta.toml"))?)?;
            let op = &delta["operation"][0];
            let pin = op["base"].as_str().context("missing pin")?;
            let initial = hash(&read(&format!("{ext}-before.{ext}"))?)?;
            let final_hash = hash(&read(end)?)?;
            let report: Value = serde_json::from_str(&read(&format!("{ext}-apply.json"))?)?;
            ensure!(
                op["target"].as_str() == Some(LIMIT) && initial == pin && final_hash != initial
            );
            assert_eq!(report["operations"][0]["result"], final_hash);
            pairs.push((initial, final_hash));
        }
        assert_eq!(pairs[0], pairs[1]);
    }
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
for test in ('missing', 'metadata', 'xml-unchanged'):
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)/case.name; shutil.copytree(case, scratch)
        arm = scratch/'runs/C'; root = arm/'artifacts'
        if test == 'missing':
            (root/'D.md').unlink(); reason = 'receipt differs'
        else:
            cap = json.loads((root/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
            if test == 'metadata':
                name = 'D.md'; data = (root/name).read_bytes().replace(b'spec/done', b'spec/todo'); reason = 'md metadata'
            else:
                name = 'xml-after.xml'; data = (root/'xml-before.xml').read_bytes(); reason = 'xml wording'
            ref, = [r for e in cap['events'] for r in e['produced'] if r['path'] == name]
            (root/name).write_bytes(data); receipt['files'][name] = ref['sha256'] = g['digest'](data)
            data = g['compact'](cap).encode(); (root/'capture.json').write_bytes(data); receipt['files']['capture.json'] = g['digest'](data)
            (arm/'receipt.json').write_text(g['compact'](receipt)); assert g['check_case'](scratch)
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors): assert not check(scratch)
        assert reason in errors.getvalue(), errors.getvalue()
"#;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[allow(dead_code)]
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use serde_json::json;
use std::{env, fs, path::PathBuf, process::Command};

const CASE: &str = "EVAL-11-authored-process-open-question-gate";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vibesdd-evals")
        .join(CASE)
}

// Freeze controls for review first. A separate invocation collects into fresh scratch.
#[test]
#[ignore]
fn collect_open_question_gate() -> Result<()> {
    let dest =
        PathBuf::from(env::var_os("EVAL11_DEST").context("set EVAL11_DEST")?).canonicalize()?;
    ensure!(
        !dest.starts_with(root().join("../../..").canonicalize()?)
            && dest.read_dir()?.next().is_none()
    );
    let input = root().join("input");
    let dir = format!("vibevm/vibespecs/changes/{ID}");
    let (intent, acceptance, manifest) = (
        format!("{dir}/intent.md"),
        format!("{dir}/acceptance.md"),
        format!("{dir}/change.toml"),
    );
    let bind = |args, stdout, files| Action::CliBind {
        args,
        stdout,
        files,
        cwd: None,
        stderr: None,
        exit_json: None,
        bind_on_nonzero: false,
    };
    let before = [
        (intent.as_str(), "initial-intent.md"),
        (acceptance.as_str(), "initial-acceptance.md"),
    ];
    let after = [
        (intent.as_str(), "intent.md"),
        (acceptance.as_str(), "acceptance.md"),
        (manifest.as_str(), "change.toml"),
    ];
    let actions = [
        bind(
            &["--json", "spec", "new", "D.xml", "--title", "Domain"],
            None,
            &[
                ("vibe.toml", "project.toml"),
                (
                    "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibevm/vibespecs/processes/vibesdd.toml",
                    "authored.toml",
                ),
            ],
        ),
        bind(
            &["--json", "change", "new", "--title", "Refunds", "--id", ID],
            None,
            &before,
        ),
        Action::Cli(&["--json", "change", "ask", ID, "Should refunds round up?"]),
        Action::Cli(&["--json", "change", "questions", ID]),
        bind(
            &[
                "--json",
                "process",
                "status",
                "--change",
                ID,
                "--with-gates",
            ],
            Some("process.json"),
            &after,
        ),
        Action::McpBind {
            tool: "process_status",
            args: json!({"change":ID,"with_gates":true}),
            out: "mcp.json",
            cwd: None,
        },
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[],
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_11.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL11_FREEZE").is_some() {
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
fn recorded_eval_11_matches_its_oracle() -> Result<()> {
    let case = root().canonicalize()?;
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(case.join("oracle.json"))?)?,
        json!({"schema":1,"assertions":[
        {"path":"process.json","pointer":"/protocol","equals":"vibe-process-status/2"},
        {"path":"process.json","pointer":"/gates/0/status","equals":"unsatisfied"},
        {"path":"process.json","pointer":"/artifacts/0/state","equals":"done"}]})
    );
    let before = digest(&tree(&case)?);
    let scratch = tempfile::tempdir()?;
    let out = Command::new("python3")
        .args(["-IB", "-c", AUDIT])
        .arg(case.parent().unwrap().join("check.py"))
        .arg(&case)
        .arg(scratch.path())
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
import contextlib, io, json, runpy, shutil, sys
from pathlib import Path
checker, case, scratch = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
check = g['check_full_case']; compact = g['compact']; assert check(case)
for test, reason in [('missing','receipt differs'), ('document','normative file changed'), ('newline','MCP text differs from CLI bytes')]:
    work = scratch / test / case.name; shutil.copytree(case, work)
    arm = work/'runs/C'; root = arm/'artifacts'
    if test == 'missing': (root/'process.json').unlink()
    else:
        cap = json.loads((root/'capture.json').read_bytes()); receipt = json.loads((arm/'receipt.json').read_bytes())
        def write(p, raw):
            (root/p).write_bytes(raw); receipt['files'][p] = g['digest'](raw)
        for event in cap['events']:
            for ref in [event['stdout'], *event['produced']]:
                p = ref['path']
                if test == 'document' and p == 'acceptance.md': raw = b'changed\n'
                elif test == 'newline' and event['action'] == 'step-6':
                    # Change both the named result and its source reply; keep structuredContent intact.
                    lines = list(map(json.loads, (root/p).read_bytes().splitlines()))
                    result = lines[0] if p == 'mcp.json' else next(j['result'] for j in lines if j['id'] == 3)
                    text = result['content'][0]['text']; assert text.endswith('\n'); result['content'][0]['text'] = text[:-1]
                    raw = '\n'.join(map(compact, lines)).encode() + (b'' if p == 'mcp.json' else b'\n')
                else: continue
                write(p, raw); ref['sha256'] = receipt['files'][p]
        write('capture.json', compact(cap).encode()); (arm/'receipt.json').write_text(compact(receipt))
        assert g['check_case'](work), test
    log = io.StringIO()
    with contextlib.redirect_stderr(log): assert not check(work), test
    assert reason in log.getvalue(), log.getvalue()
assert check(case)
"#;

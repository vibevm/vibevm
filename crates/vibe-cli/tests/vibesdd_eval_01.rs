specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_test_support::UserScratch;

const ID: &str = "EVAL-01-greenfield-init-bootstrap";
const REG: &str = "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0";
const VIEW: &str = "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3";
fn corpus() -> Result<PathBuf> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vibesdd-evals")
        .canonicalize()?)
}
fn report(args: &'static [&'static str], out: &'static str) -> Action<'static> {
    Action::CliBind {
        args,
        cwd: None,
        stdout: Some(out),
        stderr: None,
        exit_json: None,
        files: &[],
        bind_on_nonzero: false,
    }
}

// Run explicitly in two stages: review the printed controls before collection.
#[test]
#[ignore = "requires an explicit empty recording destination"]
fn collect_greenfield_pair() -> Result<()> {
    let input = corpus()?.join(ID).join("input");
    let tools = Tools::local()?;
    let actions = [
        Action::Read("registry"),
        Action::InitBind(&[
            ("vibe.toml", "manifest.toml"),
            ("vibevm/vibespecs/principles.xml", "principles.xml"),
        ]),
        Action::Read("vibevm/vibespecs/boot/STATIC.md"),
        Action::Read(
            "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibevm/vibespecs/skills/vibesdd-inspect/SKILL.md",
        ),
        report(
            &["--json", "spec", "fmt", "--check", "principles.xml"],
            "fmt.json",
        ),
        report(
            &[
                "--json",
                "units",
                "--space",
                "baseline",
                "--address-prefix",
                "spec://local.myproj/myproj/",
                "--limit",
                "256",
            ],
            "baseline.json",
        ),
    ];
    let case = Case {
        id: ID,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &[],
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_01.rs"),
    };
    let pins = controls(&case, tools.pins()?, REG, VIEW);
    if env::var_os("EVAL01_PRINT_CONTROLS").is_some() {
        println!("{pins}");
    } else {
        let dest = env::var_os("EVAL01_RECORD_DIR").context("set EVAL01_RECORD_DIR")?;
        collect_pair(&case, &tools, Path::new(&dest))?;
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_01_matches_its_oracle() -> Result<()> {
    let root = corpus()?;
    let before = digest(&tree(&root.join(ID))?);
    // Use the real generated project snippet as contaminant, never a mock instruction.
    let tmp = tempfile::tempdir()?;
    let u = UserScratch::new();
    u.vibe()
        .current_dir(tmp.path())
        .args(["--offline", "init", "myproj"])
        .assert()
        .success();
    let boot = tmp.path().join("myproj/vibevm/vibespecs/boot/00-core.md");
    ensure!(!fs::read(&boot)?.is_empty());
    let result = Command::new("python3")
        .args(["-IB", "-c", PROBE])
        .arg(root.join("check.py"))
        .arg(root.join(ID))
        .arg(boot)
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(digest(&tree(&root.join(ID))?), before);
    Ok(())
}
const PROBE: &str = r#"
import contextlib, io, json, runpy, shutil, sys, tempfile
from pathlib import Path
checker, case, snippet = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
assert g['assertions']((case/'oracle.json').read_bytes()) == [
    {'path':'manifest.toml','contains':'local.myproj'},
    {'path':'principles.xml','contains':'<title id="root">Principles</title>'},
    {'path':'fmt.json','pointer':'/files/0/canonical','equals':True}]
assert g['check_full_case'](case)
for test, reason in [('delete','receipt differs'), ('project','fmt projection'), ('expose','B post-init exposure')]:
    with tempfile.TemporaryDirectory() as temp:
        copy = Path(temp)/case.name; shutil.copytree(case, copy)
        arm = copy/'runs'/('B' if test=='expose' else 'C'); art = arm/'artifacts'
        if test=='delete':
            (art/'manifest.toml').unlink()
        else:
            receipt = json.loads((arm/'receipt.json').read_bytes()); cap = json.loads((art/'capture.json').read_bytes())
            events = {e['action']:e for e in cap['events']}
            if test=='project':
                file = 'fmt.json'; fmt = json.loads((art/file).read_bytes()); fmt['state']='altered'
                data = json.dumps(fmt).encode(); refs = events['step-5']['produced']; ref = next(r for r in refs if r['path']==file)
            else:
                file = 'post-init/boot/00-core.md'; data = snippet.read_bytes(); ref = {'path':file}; events['post-init']['read'].append(ref)
            (art/file).parent.mkdir(exist_ok=True, parents=True); (art/file).write_bytes(data)
            ref['sha256'] = receipt['files'][file] = g['digest'](data)
            (art/'capture.json').write_bytes(json.dumps(cap).encode()); receipt['files']['capture.json'] = g['digest']((art/'capture.json').read_bytes())
            (arm/'receipt.json').write_text(json.dumps(receipt))
            assert g['check_case'](copy), 'mutation must pass generic capture and oracle checks'
        log = io.StringIO()
        with contextlib.redirect_stderr(log): assert not g['check_full_case'](copy)
        assert reason in log.getvalue(), log.getvalue()
"#;

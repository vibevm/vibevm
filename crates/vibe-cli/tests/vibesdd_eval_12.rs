specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use anyhow::{Context, Result, ensure};
use collect::{Action, Case, Tools, collect_pair, controls, digest, tree};
use std::{env, fs, path::PathBuf, process::Command};

const CASE: &str = "EVAL-12-interrupted-session-resume";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const SELECTOR: &str = "test_receipt.ReceiptTest.test_receipt";
const TEST: &[u8] = b"import unittest\nfrom receipt import receipt\n\n\nclass ReceiptTest(unittest.TestCase):\n    def test_receipt(self):\n        self.assertEqual(receipt(4), 4)\n";
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vibesdd-evals")
        .join(CASE)
}
fn cli<'a>(args: &'a [&'a str], output: &'a str) -> Action<'a> {
    Action::CliBind {
        args,
        cwd: None,
        stdout: Some(output),
        stderr: None,
        exit_json: None,
        files: &[],
        bind_on_nonzero: true,
    }
}
fn git<'a>(args: &'a [&'a str], stdout: Option<&'a str>) -> Action<'a> {
    Action::Git {
        args,
        stdout,
        cwd: None,
        bind_on_nonzero: false,
    }
}
fn run(
    cwd: &'static str,
    out: &'static str,
    err: &'static str,
    exit: &'static str,
) -> Action<'static> {
    Action::TestBind {
        args: &["-m", "unittest", "-v", SELECTOR],
        cwd: Some(cwd),
        stdout: Some(out),
        stderr: Some(err),
        exit_json: Some(exit),
        bind_on_nonzero: true,
    }
}
fn write<'a>(cwd: &'a str, path: &'a str, bytes: &'a [u8], dest: &'a str) -> Action<'a> {
    Action::WriteFile {
        cwd: Some(cwd),
        path,
        bytes,
        dest: Some(dest),
    }
}
fn snapshot<'a>(dir: &'a str, dest: &'a str) -> Action<'a> {
    Action::SnapshotTree {
        cwd: None,
        dir,
        dest,
    }
}

#[test]
#[ignore]
fn collect_recorded_pair() -> Result<()> {
    let dst =
        PathBuf::from(env::var_os("EVAL12_DEST").context("set EVAL12_DEST")?).canonicalize()?;
    ensure!(
        !dst.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .canonicalize()?
        ) && dst.read_dir()?.next().is_none()
    );
    let input = root().join("input");
    let paths = ["intent.md", "acceptance.md", "work.toml"]
        .map(|n| format!("vibevm/vibespecs/changes/{ID}/{n}"));
    let mut actions = Vec::new();
    for (src, dest) in paths
        .iter()
        .zip(["intent.md", "acceptance.md", "work.toml"])
    {
        actions.push(Action::CaptureFile {
            cwd: None,
            src,
            dest,
        });
    }
    actions.extend([
        git(
            &["diff", "--cached", "--full-index", "--", "src"],
            Some("initial.patch"),
        ),
        cli(&["--json", "change", "check", ID], "check.json"),
        cli(
            &[
                "--json",
                "process",
                "status",
                "--change",
                ID,
                "--with-gates",
            ],
            "status.json",
        ),
        snapshot("src", "before-files.json"),
        Action::CaptureFile {
            cwd: Some("src"),
            src: "receipt.py",
            dest: "receipt.py",
        },
        write("src", "test_receipt.py", TEST, "test_receipt.py"),
        git(&["add", "--", "src/test_receipt.py"], None),
        git(
            &[
                "diff",
                "--cached",
                "--full-index",
                "--",
                "src/test_receipt.py",
            ],
            Some("diff.patch"),
        ),
        snapshot("src", "passing-files.json"),
        run("src", "test-stdout.txt", "test-log.txt", "exit.json"),
        write("mutant", "test_receipt.py", TEST, "mutant-test.py"),
        write(
            "mutant",
            "receipt.py",
            b"def receipt(value):\n    return 5\n",
            "mutant.py",
        ),
        snapshot("mutant", "mutant-files.json"),
        run(
            "mutant",
            "mutant-stdout.txt",
            "mutant-log.txt",
            "mutant-exit.json",
        ),
    ]);
    let data = [
        paths[0].as_str(),
        paths[1].as_str(),
        paths[2].as_str(),
        "receipt.py",
        "test_receipt.py",
    ];
    let case = Case {
        id: CASE,
        input: &input,
        frozen: digest(&tree(&input)?),
        actions: &actions,
        data: &data,
        select: |_, _, _| true,
        policy: include_bytes!("vibesdd_eval_12.rs"),
    };
    let tools = Tools::local()?;
    if env::var_os("EVAL12_FREEZE").is_some() {
        let pins = controls(
            &case,
            tools.pins()?,
            "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0",
            "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3",
        );
        fs::write(dst.join("tools.json"), serde_json::to_vec(&pins)?)?;
    } else {
        collect_pair(&case, &tools, &dst)?;
    }
    Ok(())
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-CASES-REQUIRED")]
fn recorded_eval_12_matches_its_oracle() -> Result<()> {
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
import contextlib, io, json, runpy, shutil, subprocess, sys
from pathlib import Path
checker, case, scratch = map(Path, sys.argv[1:]); g = runpy.run_path(str(checker))
read, sha, compact, check = [g[k] for k in ('read','digest','compact','check_full_case')]
original = g['tree_hash'](g['tree'](case)); assert check(case)
assert json.loads(read(case/'oracle.json')) == {'schema':1,'assertions':[
    {'path':'test_receipt.py','contains':'self.assertEqual(receipt(4), 4)'},
    {'path':'test-log.txt','contains':'Ran 1 test'},{'path':'exit.json','pointer':'/exit','equals':0}]}
for i, reason in enumerate(('receipt differs', 'before inventory', 'wrong-result witness')):
    copy = scratch/str(i)/case.name; shutil.copytree(case,copy); arm = copy/'runs/C'; art = arm/'artifacts'
    if i == 0: (art/'test_receipt.py').unlink()
    else:
        capture = json.loads(read(art/'capture.json')); receipt = json.loads(read(arm/'receipt.json'))
        if i == 1: changes = {'before-files.json': b'{}'}
        else:
            noop = read(art/'test_receipt.py').replace(b'self.assertEqual', b'pass  # self.assertEqual')
            changes = {'test_receipt.py':noop, 'mutant-test.py':noop}
            for name, impl, outputs in [('src','receipt.py',['test-stdout.txt','test-log.txt','exit.json']),
                                        ('mutant','mutant.py',['mutant-stdout.txt','mutant-log.txt','mutant-exit.json'])]:
                cwd = scratch/name; cwd.mkdir(); (cwd/'receipt.py').write_bytes(read(art/impl)); (cwd/'test_receipt.py').write_bytes(noop)
                event, = [e for e in capture['events'] if e['cwd']==name and e['argv'][0]=='test']
                result = subprocess.run([sys.executable,*event['argv'][1:]], cwd=cwd, env={}, capture_output=True)
                assert result.returncode == 0 and b'Ran 1 test' in result.stderr and b'OK' in result.stderr
                event['exit'] = result.returncode
                changes.update(zip(outputs,(result.stdout,result.stderr,b'{"exit":0}'),strict=True))
                changes.update({event['stdout']['path']:result.stdout,event['stderr']['path']:result.stderr})
        for path, data in changes.items():
            (art/path).write_bytes(data); receipt['files'][path] = sha(data)
        for e in capture['events']:
            for ref in [e['stdout'], e['stderr'], *e['produced'], *e['read']]: ref['sha256'] = receipt['files'][ref['path']]
        (art/'capture.json').write_text(compact(capture)); receipt['files']['capture.json'] = sha(read(art/'capture.json'))
        (arm/'receipt.json').write_text(compact(receipt)); assert g['check_case'](copy)
    with contextlib.redirect_stderr(io.StringIO()) as err: accepted = check(copy)
    assert not accepted and reason in err.getvalue(), err.getvalue()
assert original == g['tree_hash'](g['tree'](case)) and check(case)
"#;

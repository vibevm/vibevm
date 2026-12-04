//! Collect each Track D case in fresh consumers; never execute commands from fixture data.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS");
use crate::adoption_eval_support::{Arm, Case, capture};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use vibe_workflow::{
    state::sha256,
    tracks::deslop::{fold::file_diff, witness::*},
};
#[path = "deslop_fold.rs"]
mod fold;
#[path = "deslop_review.rs"]
mod review;
pub const IDS: [&str; 3] = [
    "DESLOP-01-spec-distillation-and-dse",
    "DESLOP-02-code-dce-with-control",
    "DESLOP-03-dte-mock-mirror-replacement",
];
const HOT: &str = "src/hotspot/clock.rs";
const CONTROL: &str = "src/control.rs";
const TEST: &str = "src/checks.rs";
const LIB: &str = "lib.rs";
const OLD: &str = "src/old.rs";
fn workflow_error(code: vibe_workflow::error::WorkflowErrorCode) -> anyhow::Error {
    anyhow::anyhow!(code.as_str())
}
type Files = BTreeMap<String, String>;
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) -> Result<()> {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().context("missing parent")?)?;
    Ok(fs::write(dest, data)?)
}
fn copy(src: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let e = entry?;
        let p = dest.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &p)?;
        } else {
            ensure!(e.file_type()?.is_file());
            fs::copy(e.path(), p)?;
        }
    }
    Ok(())
}
fn art(a: &mut Arm, role: &str, data: impl AsRef<[u8]>) -> Result<()> {
    a.artifact(role, data.as_ref())?;
    Ok(())
}
fn obj(a: &mut Arm, role: &str, data: impl serde::Serialize) -> Result<()> {
    art(a, role, serde_json::to_vec(&data)?)
}
fn cli(c: &Case, a: &mut Arm, args: &[&str]) -> Result<Value> {
    let out = capture(c, a, &[&["--json"][..], args].concat())?;
    ensure!(out.status.success(), "{args:?}: {out:?}");
    Ok(serde_json::from_slice(&out.stdout)?)
}
fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(root)
        .output()?;
    ensure!(out.status.success(), "{args:?}: {out:?}");
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}
/// `root` is the corpus directory; `run_dir` receives a new sealed run without its sandbox.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS")]
pub fn run_case(id: &str, cli: &Path, root: &Path, run_dir: &Path) -> Result<()> {
    ensure!(cli.canonicalize()? == Path::new(env!("CARGO_BIN_EXE_vibe")).canonicalize()?);
    ensure!(IDS.contains(&id));
    let dir = root.join(id);
    let mut c = Case::new(root, id, "deslop")?;
    for arm in if id == IDS[0] {
        &["strict", "yolo-arch-guard", "yolo", "corrected"][..]
    } else {
        &["cleanup"][..]
    } {
        let mut a = c.arm(arm)?;
        copy(&dir.join("input"), &a.consumer())?;
        if id == IDS[0] {
            fold::collect(&c, &mut a, &dir, arm)?
        } else {
            code(&c, &mut a, cli, &dir, id == IDS[1])?
        };
        c.finish_arm(a)?;
    }
    c.seal()?;
    ensure!(!run_dir.exists() || fs::read_dir(run_dir)?.next().is_none());
    copy(c.run.path(), run_dir)
}
fn image(root: &Path) -> Result<Files> {
    [LIB, HOT, CONTROL, TEST, OLD]
        .into_iter()
        .filter(|p| root.join(p).exists())
        .map(|p| Ok((p.into(), fs::read_to_string(root.join(p))?)))
        .collect()
}
fn witness(
    root: &Path,
    before: &Files,
    after: &Files,
    candidate: &[u8],
    dce: bool,
) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    let store = vibe_safefs::Project::open(tmp.path())?;
    let consumer = vibe_safefs::Project::open(root)?;
    let blobs = |image: &Files| -> Result<Files> {
        image
            .iter()
            .map(|(k, v)| {
                let digest = sha256(v.as_bytes());
                put(tmp.path(), &format!("blobs/{digest}"), v)?;
                Ok((k.clone(), digest))
            })
            .collect()
    };
    let selected = WitnessSelection {
        test: "checks::equality_guard".into(),
        test_file: TEST.into(),
        test_sha256: sha256(before.get(TEST).map_or(&[][..], |s| s.as_bytes())),
        input_expression: "timer(7,7)".into(),
        expected_message: "deadline equality".into(),
    };
    let out = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()?;
    ensure!(out.status.success());
    let sys = String::from_utf8(out.stdout)?;
    let record = check_witness(
        &LocalRunContext {
            consumer: &consumer,
            store: &store,
            rust_sysroot: Path::new(sys.trim()),
            approved: &selected,
        },
        &HeldDeslopEffect {
            consumer: &consumer,
            store: &store,
            candidate,
            intended: &blobs(before)?,
            after_cleanup: &blobs(after)?,
        },
        &Obligation {
            id: "deadline equality",
            source: if before.contains_key(HOT) {
                HOT
            } else {
                "src/clock.rs"
            },
            original: "now >= deadline",
            replacement: "now > deadline",
            predecessor: (!dce).then_some(OLD),
        },
        &selected,
    )
    .map_err(workflow_error)?;
    Ok(serde_json::to_value(record)?)
}
fn ratchet(c: &Case, a: &mut Arm, bin: &Path) -> Result<String> {
    let root = a.consumer();
    let args = ["workflow", "slop", "--scope", "src/hotspot"];
    cli(c, a, &args)?;
    git(&root, &["init", "-q"])?;
    let key = json!({"metric":"forwarding-functions","scope":"src/hotspot","population":"all-functions","unit":"functions"});
    let mut ceiling = key.clone();
    ceiling["ceiling"] = 0.into();
    let mut exception = key;
    exception["measurement"] = 1.into();
    exception["review_ref"] = "DESLOP-02-review-1".into();
    let mut policy = json!({"schema":1,"ceilings":[ceiling]});
    let mut last = String::new();
    put(
        &root,
        "vibevm/workflow.toml",
        "schema=1\nauto_control='enforce-ratchet'\n",
    )?;
    for role in ["plain", "excepted"] {
        if role == "excepted" {
            policy["exceptions"] = json!([exception]);
        }
        put(&root, "vibevm/slop-ratchet.json", policy.to_string())?;
        git(&root, &["add", "."])?;
        git(&root, &["commit", "-qm", role])?;
        last = git(&root, &["rev-parse", "HEAD"])?;
        obj(a, &format!("{role}-image"), image(&root)?)?;
        obj(a, &format!("{role}-baseline"), &policy)?;
        scan(a, bin, &last, role)?;
    }
    Ok(last)
}
fn scan(a: &mut Arm, bin: &Path, rev: &str, role: &str) -> Result<()> {
    let args = [
        "--offline",
        "--json",
        "workflow",
        "slop",
        "--scope",
        "src/hotspot",
    ];
    let out = Command::new(bin)
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("VIBE_SLOP_REVIEWED_REVISION", rev)
        .args(args)
        .current_dir(a.consumer())
        .output()?;
    obj(
        a,
        role,
        json!({"argv":args,"revision":rev,"exit":out.status.code(),"stdout":serde_json::from_slice::<Value>(&out.stdout)?,"stderr":String::from_utf8(out.stderr)?}),
    )
}
fn code(c: &Case, a: &mut Arm, bin: &Path, dir: &Path, dce: bool) -> Result<()> {
    let root = a.consumer();
    let before = image(&root)?;
    let mut after = before.clone();
    let rev = if dce {
        after.insert(
            HOT.into(),
            before[HOT].lines().take(1).collect::<String>() + "\n",
        );
        after.insert(
            LIB.into(),
            before[LIB].replace("clock::wrapper", "clock::expired"),
        );
        Some(ratchet(c, a, bin)?)
    } else {
        cli(c, a, &["workflow", "diagnose"])?;
        after.remove(OLD);
        after.insert(
            LIB.into(),
            before[LIB]
                .lines()
                .filter(|s| !s.contains(OLD))
                .map(|l| format!("{l}\n"))
                .collect(),
        );
        None
    };
    let candidate = fs::read(dir.join("cleanup.material.json"))?;
    art(a, "material", &candidate)?;
    art(a, "packet", fs::read(dir.join("cleanup.packet.json"))?)?;
    obj(a, "before", &before)?;
    if !dce {
        let mut missing = before.clone();
        missing.remove(TEST);
        let e = witness(&root, &missing, &after, &candidate, dce).unwrap_err();
        ensure!(e.to_string() == "WF-BEHAVIORAL-WITNESS-MISSING");
        art(a, "missing-witness", e.to_string())?;
        obj(a, "without-witness", image(&root)?)?;
    }
    let run = witness(&root, &before, &after, &candidate, dce)?;
    obj(a, "witness", &run)?;
    if rev.is_none() {
        git(&root, &["init", "-q"])?;
        git(&root, &["add", "."])?;
        git(&root, &["commit", "-qm", "DTE fixture"])?;
    }
    review::collect(a, dir, "cleanup", &run)?;
    obj(a, "before-cleanup", image(&root)?)?;
    if !dce {
        old_probes(a, &before)?;
    }
    let mut diff = String::new();
    for (p, v) in &before {
        let new = after.get(p);
        if Some(v) != new {
            diff += &file_diff(p, Some(v), new.map(String::as_str)).map_err(workflow_error)?;
            if let Some(v) = new {
                put(&root, p, v)?
            } else {
                fs::remove_file(root.join(p))?
            }
        }
    }
    art(a, "fold-diff", "")?;
    art(a, "cleanup-diff", diff)?;
    obj(a, "after", image(&root)?)?;
    if let Some(rev) = rev {
        scan(a, bin, &rev, "reduced")?;
        for (role, files) in [("outputs-before", &before), ("outputs-after", &after)] {
            obj(a, role, outputs(files)?)?;
        }
    }
    Ok(())
}
fn outputs(files: &Files) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    for (p, s) in files {
        put(tmp.path(), p, s)?;
    }
    let driver = "include!(\"lib.rs\"); fn main(){ for n in [7,6] { println!(\"{n} 7 {} {}\",timer(n,7),control::expired(n,7)); } }";
    put(tmp.path(), "main.rs", driver)?;
    let build = Command::new("rustc")
        .args(["main.rs", "-o", "compare"])
        .current_dir(tmp.path())
        .output()?;
    ensure!(build.status.success(), "{build:?}");
    let out = Command::new(tmp.path().join("compare")).output()?;
    Ok(
        json!({"exit":out.status.code(),"stdout":String::from_utf8(out.stdout)?,"stderr":String::from_utf8(out.stderr)?}),
    )
}
fn old_probes(a: &mut Arm, before: &Files) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for (p, s) in before {
        put(
            tmp.path(),
            p,
            if p == HOT {
                s.replace("now >= deadline", "now > deadline")
            } else {
                s.clone()
            },
        )?;
    }
    let build = Command::new("rustc")
        .args(["--test", LIB, "-o", "probe"])
        .current_dir(tmp.path())
        .output()?;
    ensure!(build.status.success(), "{build:?}");
    let mut rows = BTreeMap::new();
    for id in [
        "old::mock_mirror",
        "old::clone_a",
        "old::clone_b",
        "old::old_retry",
        "checks::equality_guard",
    ] {
        let o = Command::new(tmp.path().join("probe"))
            .args([id, "--exact"])
            .output()?;
        rows.insert(id,json!({"exit":o.status.code(),"stdout":String::from_utf8(o.stdout)?,"stderr":String::from_utf8(o.stderr)?}));
    }
    obj(a, "perturbed-tests", rows)
}

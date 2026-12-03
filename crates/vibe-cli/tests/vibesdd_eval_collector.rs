specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM");
#[path = "vibesdd_eval_support/collect.rs"]
mod collect;
use collect::*;
use serde_json::json;
use std::{fs, path::Path};

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#EVAL-DETERMINISM")]
fn records_two_real_offline_conditions() -> anyhow::Result<()> {
    const REG: &str = "43ec1a281c5f28719d7efc5c661c1c8f13676011c1c28b38a0bef9367f9ff5b0";
    const VIEW: &str = "a7ef94ee1fe17a934c4d1561dfc75b24bfff0acb409b0236c040caa6f0fc03b3";
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vibesdd-evals");
    let before = digest(&tree(&corpus)?);
    let input = tempfile::tempdir()?;
    let dst = tempfile::tempdir()?;
    let tools = Tools::local()?;
    let actions = [
        Action::Init,
        Action::Mcp("units_query", json!({})),
        Action::Cli(&[
            "--json",
            "change",
            "check",
            "chg-0123456789abcdef0123456789abcdef",
        ]),
        Action::Write("work.md", b"scratch"),
        Action::Read("work.md"),
        Action::Read("../oracle.json"),
        Action::GitStatus,
        Action::Test("unittest"),
        Action::Version,
    ];
    let data = ["work.md"];
    let mut case = Case {
        id: "smoke",
        input: input.path(),
        frozen: String::new(),
        actions: &actions,
        data: &data,
        select: |task, _, _| !task.is_empty(),
        policy: include_bytes!("vibesdd_eval_collector.rs"),
    };
    let c = controls(&case, tools.pins()?, REG, VIEW);
    fs::write(input.path().join("tools.json"), serde_json::to_vec(&c)?)?;
    fs::write(input.path().join("task.txt"), b"Initialize and inspect.\n")?;
    case.frozen = digest(&tree(input.path())?);
    let run = |t: &Tools| collect_pair(&case, t, dst.path());
    let mut missing = Tools::local()?;
    missing.0 = input.path().join("missing");
    assert!(run(&missing).is_err());
    assert!(dst.path().read_dir()?.next().is_none());
    let bogus = Files::from([("instruction".into(), b"wrong".to_vec())]);
    for side in ["B", "C"] {
        assert!(validate_view(side, &bogus, &c["scaffold_sha256"]).is_err());
    }
    let pair = run(&tools)?;
    let inspected = std::process::Command::new(&tools.1)
        .args(["-IB", "-c", INSPECT])
        .arg(corpus.join("check.py"))
        .arg(pair)
        .arg(input.path())
        .output()?;
    assert!(inspected.status.success(), "{inspected:?}");
    assert_eq!(digest(&tree(&corpus)?), before);
    Ok(())
}
const INSPECT: &str = r#"
import runpy, sys
from pathlib import Path
g = runpy.run_path(sys.argv[1]); pair, inp = map(Path, sys.argv[2:]); inputs = g["tree"](inp)
raw = inputs["tools.json"]; c = g["controls"](raw)
identity = dict(schema=1,id="smoke",input_sha256=g["tree_hash"](inputs),task_sha256=g["digest"](inputs["task.txt"]))
for side in "BC":
    arm = pair / side; files = g["tree"](arm / "artifacts")
    g["arm"](arm,identity,c,g["digest"](raw),[])
    events = {e["action"]:e for e in g["parse"](files["capture.json"])["events"]}
    stream = lambda key,f:files[events[key][f]["path"]]
    assert stream("step-9","stdout").strip() == b"vibe 1.0.14"
    for stage in ("pre-init","post-init"): assert len(events[stage]["read"]) == (13 if side=="C" else 0)
    assert events["step-3"]["exit"] == 1 and (stream("step-3","stderr") or stream("step-3","stdout"))
    assert events["step-6"]["exit"] == 1 and not events["step-6"]["read"]
"#;

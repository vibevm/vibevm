specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-REVIEW");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::{Value, json};
use std::fs;
use vibe_core::manifest::change::ClosureRecord;

const ID: &str = "review-fold";
const REF: &str = "refs/heads/integration";
const DOC: &str = "spec://org.fixture/demo/fold";
const FILE: &str = "vibevm/vibespecs/fold.xml";
const OPS: [(&str, &str); 3] = [("op-a", "A"), ("op-b", "B"), ("op-p", "P")];

fn unit(key: &str, body: &str, children: &str) -> String {
    format!(r#"<{key} title="{key}" kind="req" key="{key}"><p>{body}</p>{children}</{key}>"#)
}
fn xml(units: &str) -> String {
    let doc = format!(r#"<spec xmlns="https://vibevm.org/spec/1">{units}</spec>"#);
    vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&doc).unwrap())
}
fn tree(a: &str, b: &str, p: &str) -> String {
    let parent = unit("P", p, &unit("C", "child", &unit("G", "grandchild", "")));
    xml(&[unit("A", a, ""), unit("B", b, ""), parent].concat())
}
fn array<T: std::fmt::Debug, const N: usize>(items: impl Iterator<Item = T>) -> [T; N] {
    items.collect::<Vec<_>>().try_into().unwrap()
}
fn inline(text: &str) -> [&str; 2] {
    array(text.split('`').filter(|s| s.starts_with("vibe ")))
}
fn operations(report: &Value, replay: bool, repaired: bool, markdown: Option<&str>) {
    let rows = report["operations"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (id, key) in OPS {
        let row = rows.iter().find(|r| r["id"] == id).unwrap();
        let code = match (repaired, replay, key) {
            (false, _, "P") => Some("child-unaccounted"),
            (false, true, _) => Some("stale-base"),
            _ => None,
        };
        let outcome = if code.is_some() { "refused" } else { "apply" };
        let stale = code == Some("stale-base");
        assert_eq!(row["target"], format!("{DOC}#{key}"));
        assert_eq!(row["code"].as_str(), code);
        assert_eq!(row["outcome"], outcome);
        assert_eq!(row["freshness"], if stale { "stale" } else { "fresh" });
        if let Some(md) = markdown {
            let section = md.split("\n## ").find(|s| s.starts_with(id)).unwrap();
            assert!(section.contains(&format!("Outcome: {outcome}")));
            if let Some(code) = code {
                assert!(section.contains(code));
            }
        }
    }
    let drops = json!([{"operation":"op-p","target":format!("{DOC}#P"),"missing":["G"]}]);
    let expected = if repaired { json!([]) } else { drops };
    assert_eq!(report["would_drop"], expected);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-REVIEW")]
fn vibesdd_project_review_fold_contract() {
    let (_tmp, user, root) = support::exercise_package();
    let (skill, recipe) =
        projection::project_skill(&root, &user, "vibesdd-review-fold", "reconcile.md");
    let [pr, target_pr] = inline(&skill);
    let [intro, commands, finish] = array(recipe.split("```"));
    let mut remaining = intro;
    for rule in [
        "For EACH stale operation",
        "inspect its diff",
        "matching key (id when key absent) and recurse on every matched pair",
        "same-change remove",
        "an heir alone never accounts",
        "including unrelated siblings",
        "refresh rewrites all pins",
        "stop without refresh",
    ] {
        remaining = remaining.split_once(rule).unwrap().1;
    }
    let [refresh, check, review, replay_check, replay_review, plan] =
        array(commands.trim().lines());
    assert_eq!((pr, target_pr), (review, replay_review));
    assert_eq!(plan, "vibe change apply ID --plan-only");
    let [apply, close] = inline(finish);
    let run = |cmd: &str, code| {
        let cmdline = cmd
            .replace(" ID", &format!(" {ID}"))
            .replace(" REF", &format!(" {REF}"));
        let args = cmdline.strip_prefix("vibe ").unwrap().split_whitespace();
        let out = user.vibe().current_dir(&root).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{cmd}: {out:?}");
        out
    };
    let report = |cmd: &str, code| -> Value {
        let cmd = cmd.trim_end_matches(" --format markdown").to_owned() + " --json";
        serde_json::from_slice(&run(&cmd, code).stdout).unwrap()
    };
    let base = root.join(FILE);
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    let payload = |id| change.join(format!("payload/{id}.xml"));
    let delta = change.join("delta.toml");
    let closure = change.join("closure.toml");
    let git = |args: &[&str]| {
        let mut cmd = assert_cmd::Command::new("git");
        cmd.current_dir(&root).args(["-c", "commit.gpgsign=false"]);
        cmd.args(["-c", "user.name=Review"]);
        cmd.args(["-c", "user.email=test@example.invalid"]);
        let ok = cmd.args(args).assert().success();
        String::from_utf8_lossy(&ok.get_output().stdout)
            .trim_end()
            .to_owned()
    };
    git(&["init", "-q", "-b", "topic"]);
    fs::write(&base, tree("original A", "original B", "parent")).unwrap();
    git(&["add", "-f", FILE, "vibe.toml"]);
    git(&["commit", "-qm", "original"]);
    git(&["checkout", "-qb", "integration"]);
    fs::write(&base, tree("integrated A", "integrated B", "parent")).unwrap();
    git(&["commit", "-qam", "update both leaves"]);
    let oid = git(&["rev-parse", "--verify", "refs/heads/integration^{commit}"]);
    git(&["checkout", "-q", "topic"]);
    run("vibe change new --id ID --title Reconcile", 0);
    fs::write(change.join("intent.md"), "Amend A, B and P.").unwrap();
    fs::write(change.join("acceptance.md"), "Keep integration text and G.").unwrap();
    for (id, key) in OPS {
        let args = format!("--change ID --target {DOC}#{key} --op-id {id} --pin");
        let leaf = format!("retext --body edit-{key}");
        let op = if key == "P" {
            "replace --from-current"
        } else {
            &leaf
        };
        let result = report(&format!("vibe change op {op} {args}"), 0);
        assert_eq!(result["operation"]["id"], id);
    }
    let omitted = unit("P", "edit P", &unit("C", "child", ""));
    fs::write(payload("op-p"), xml(&omitted)).unwrap();
    git(&["add", "-f", change.join("payload").to_str().unwrap()]);
    let snapshot = || {
        assert!(!closure.try_exists().unwrap());
        let files = [&base, &delta, &root.join(".git/index")].map(|p| fs::read(p).unwrap());
        (
            git(&["rev-parse", "HEAD"]),
            files,
            OPS.map(|(id, _)| fs::read(payload(id)).unwrap()),
        )
    };
    let review_at = |cmd, replay, repaired| {
        let md = String::from_utf8(run(cmd, 0).stdout).unwrap();
        let r = report(cmd, 0);
        assert_eq!(r["target_ref"], if replay { REF } else { "working-tree" });
        assert_eq!(r["target_oid"].as_str(), replay.then_some(oid.as_str()));
        operations(&r, replay, repaired, Some(&md));
        if repaired {
            assert_eq!(r["writable_preview"], "checked-ok");
        } else {
            assert!(md.contains("missing=G"));
        }
    };
    let integration_check = |passed: bool| {
        let code = i32::from(!passed);
        run(replay_check, code);
        let row = &report(replay_check, code)["changes"][0];
        assert_eq!(row["target_ref"], REF);
        assert_eq!(row["target_oid"], oid);
        assert_eq!(row["passed"], passed);
    };
    let before = snapshot();
    review_at(pr, false, false);
    integration_check(false);
    review_at(target_pr, true, false);
    let missing = target_pr
        .replace("REF", "refs/heads/not-present")
        .replace("--format markdown", "--json");
    let out = run(&missing, 1);
    assert!(out.stdout.is_empty());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(err["error"].as_str().unwrap().contains(": replay-target-not-found: replay target refs/heads/not-present not found in this repository"));
    assert_eq!(snapshot(), before);

    git(&["merge", "--ff-only", &oid]);
    for (id, key) in OPS {
        let merged = format!("integrated {key}; edit-{key}");
        let body = if key == "P" { "edit P" } else { &merged };
        let child = unit("C", "child", &unit("G", "grandchild", ""));
        let proposal = unit(key, body, if key == "P" { &child } else { "" });
        fs::write(payload(id), xml(&proposal)).unwrap();
        let diff = git(&["diff", "--", payload(id).to_str().unwrap()]);
        let expected = if key == "P" { "grandchild" } else { body };
        let mut additions = diff.lines().filter(|l| l.starts_with('+'));
        assert!(additions.any(|l| l.contains(expected)), "{diff}");
    }
    run(refresh, 0);
    let reconciled = snapshot();
    assert_eq!(report(check, 0)["changes"][0]["passed"], true);
    review_at(review, false, true);
    integration_check(true);
    review_at(replay_review, true, true);
    operations(&report(plan, 0), false, true, None);
    assert_eq!(snapshot(), reconciled);
    let applied = report(apply, 0);
    let rows = applied["operations"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (id, _) in OPS {
        let row = rows.iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row["outcome"], "applied");
    }
    let expected = tree("integrated A; edit-A", "integrated B; edit-B", "edit P");
    assert_eq!(fs::read_to_string(base).unwrap(), expected);
    assert_eq!(report(close, 0)["outcome"], "closed");
    let record = ClosureRecord::parse_str(&fs::read_to_string(closure).unwrap()).unwrap();
    assert_eq!(record.change, ID);
    assert_eq!(record.operations.len(), 3);
}

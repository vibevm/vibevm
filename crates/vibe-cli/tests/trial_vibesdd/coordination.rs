specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE");

use super::support::{ID, init_flow, isolated, mcp, report, run};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const MAIN: &str = "chg-00000000000000000000000000000001";
const TOPIC: &str = "chg-00000000000000000000000000000002";
const DOC: &str = "vibevm/vibespecs/D.xml";
const LIMIT: &str = "spec://org.demo/eval/D#Limit";
const RETRY: &str = "spec://org.demo/eval/D#Retry";

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_04_to_06() {
    trial_04_merge_replay();
    trial_05_reconcile_all_stale_pins();
    trial_06_authored_question_parity();
}

fn git(user: &UserScratch, root: &Path, args: &[&str]) -> String {
    let out = isolated(user, assert_cmd::Command::new("git"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

fn project(user: &UserScratch, root: &Path, sections: &str) -> String {
    git(user, root, &["init", "-b", "main"]);
    fs::create_dir_all(root.join("vibevm/vibespecs")).unwrap();
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.demo'\nname='eval'\nversion='1.0.0'\n",
    )
    .unwrap();
    let xml =
        format!("<spec xmlns=\"https://vibevm.org/spec/1\"><title>D</title>{sections}</spec>");
    let canonical = vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&xml).unwrap());
    fs::write(root.join(DOC), &canonical).unwrap();
    run(user, root, &["--offline", "install"], 0);
    git(user, root, &["add", "."]);
    git(user, root, &["commit", "-m", "Base"]);
    canonical
}

fn change(user: &UserScratch, root: &Path, id: &str) -> PathBuf {
    run(
        user,
        root,
        &["change", "new", "--title", "Adjust policy", "--id", id],
        0,
    );
    let dir = root.join("vibevm/vibespecs/changes").join(id);
    fs::write(
        dir.join("intent.md"),
        "# Intent\nClarify the receipt policy.\n",
    )
    .unwrap();
    fs::write(
        dir.join("acceptance.md"),
        "# Acceptance\nReceipts follow the stated policy.\n",
    )
    .unwrap();
    dir
}

fn replace(user: &UserScratch, root: &Path, id: &str, op: &str, target: &str) {
    run(
        user,
        root,
        &[
            "change",
            "op",
            "replace",
            "--change",
            id,
            "--op-id",
            op,
            "--target",
            target,
            "--from-current",
            "--pin",
        ],
        0,
    );
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn pins(dir: &Path) -> BTreeMap<String, String> {
    let delta: toml::Value = toml::from_str(&text(&dir.join("delta.toml"))).unwrap();
    delta["operation"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap().to_owned(),
                r["base"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn digest(xml: &str, key: &str) -> String {
    let doc = vibe_specdoc::from_xml(xml).unwrap();
    vibe_specdoc::unit_digest(
        doc.sections
            .iter()
            .find(|s| s.id.as_deref() == Some(key))
            .unwrap(),
    )
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut tree = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_owned();
            if rel == Path::new(".git") {
                continue;
            }
            let bytes = if path.is_dir() {
                dirs.push(path);
                None
            } else {
                Some(fs::read(path).unwrap())
            };
            tree.insert(rel, bytes);
        }
    }
    tree
}

pub(super) fn trial_04_merge_replay() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, r) = (UserScratch::new(), tmp.path());
    let base = project(
        &u,
        r,
        r#"<Limit title="Limit" kind="req" key="Limit"><p>Left is ten.</p><p>Spacer one.</p><p>Spacer two.</p><p>Spacer three.</p><p>Spacer four.</p><p>Spacer five.</p><p>Right is twenty.</p></Limit>"#,
    );
    let original = digest(&base, "Limit");
    git(&u, r, &["branch", "topic"]);
    let fold = |id, from, to| {
        let dir = change(&u, r, id);
        replace(&u, r, id, "op-limit", LIMIT);
        let payload = dir.join("payload/op-limit.xml");
        let old = text(&payload);
        assert_eq!(old.matches(from).count(), 1);
        fs::write(payload, old.replace(from, to)).unwrap();
        assert_eq!(pins(&dir)["op-limit"], original);
        assert_eq!(
            report(&u, r, &["change", "apply", id], 0)["outcome"],
            "applied"
        );
        assert_eq!(text(&r.join(DOC)), base.replace(from, to));
        assert_eq!(
            report(&u, r, &["change", "close", id], 0)["outcome"],
            "closed"
        );
        assert_eq!(pins(&dir)["op-limit"], original);
        git(&u, r, &["add", "."]);
        git(&u, r, &["commit", "-m", id]);
        git(&u, r, &["rev-parse", "HEAD"])
    };
    let main = fold(MAIN, "Left is ten.", "Left is eleven.");
    git(&u, r, &["switch", "topic"]);
    let topic = fold(TOPIC, "Right is twenty.", "Right is twenty-one.");
    let tree = git(&u, r, &["merge-tree", "--write-tree", "main", "topic"]);
    assert_eq!(
        git(&u, r, &["show", &format!("{tree}:{DOC}")]),
        base.replace("Left is ten.", "Left is eleven.")
            .replace("Right is twenty.", "Right is twenty-one.")
            .trim_end()
    );
    let index = || fs::read(r.join(".git/index")).unwrap();
    let before = (index(), snapshot(r));
    let review = report(&u, r, &["change", "review", TOPIC, "--against", "main"], 0);
    assert_eq!(review["target_ref"], "main");
    assert_eq!(review["target_oid"], main);
    assert_eq!(review["writable_preview"], "unchecked-refused-plan");
    let op = row(&review, "op-limit");
    assert_eq!(op["code"], "stale-base");
    assert_eq!(op["base_pin"], original);
    for key in ["after_text", "unified_diff"] {
        assert_eq!(op.get(key), Some(&Value::Null));
    }
    assert_eq!(git(&u, r, &["rev-parse", "HEAD"]), topic);
    assert_eq!((index(), snapshot(r)), before);
}

fn row<'a>(plan: &'a Value, id: &str) -> &'a Value {
    plan["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap()
}

pub(super) fn trial_05_reconcile_all_stale_pins() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, r) = (UserScratch::new(), tmp.path());
    let base = project(
        &u,
        r,
        r#"<Limit title="Limit" kind="req" key="Limit"><p>Limit 30; existing policy.</p><Keep title="Keep" kind="scenario" key="Keep"><p>Preserve work.</p></Keep></Limit><Retry title="Retry" kind="req" key="Retry"><p>One retry.</p></Retry>"#,
    );
    let dir = change(&u, r, ID);
    replace(&u, r, ID, "op-limit", LIMIT);
    replace(&u, r, ID, "op-retry", RETRY);
    let old_pins = pins(&dir);
    let paths = ["op-limit", "op-retry"].map(|op| dir.join(format!("payload/{op}.xml")));
    let payloads = || paths.each_ref().map(|p| text(p));
    let [old_limit, old_retry] = payloads();
    let current = base
        .replace("Limit 30; existing policy.", "Limit 25; audit enabled.")
        .replace("One retry.", "Two retries; backoff enabled.");
    fs::write(r.join(DOC), &current).unwrap();
    let plan = || report(&u, r, &["change", "apply", ID, "--plan-only"], 1);
    let before = snapshot(r);
    let stale = plan();
    for (op, key) in [("op-limit", "Limit"), ("op-retry", "Retry")] {
        assert_eq!(old_pins[op], digest(&base, key));
        assert_eq!(row(&stale, op)["code"], "stale-base");
        assert_eq!(row(&stale, op)["base"], old_pins[op]);
    }
    assert_eq!(snapshot(r), before);

    let child = "    <Keep title=\"Keep\" kind=\"scenario\" key=\"Keep\">\n      <p>Preserve work.</p>\n    </Keep>\n";
    let limit = old_limit
        .replace("Limit 30; existing policy.", "Limit 20; audit enabled.")
        .replace(child, "");
    fs::write(&paths[0], &limit).unwrap();
    assert_eq!(pins(&dir), old_pins);
    assert_eq!(row(&plan(), "op-retry")["code"], "stale-base");
    assert_eq!(text(&paths[1]), old_retry);
    let retry = old_retry.replace("One retry.", "Three retries; backoff enabled.");
    fs::write(&paths[1], &retry).unwrap();
    // Reverse the intended edits: the original payloads must agree everywhere else.
    let [proposal, other] = payloads();
    assert!(proposal.contains("Limit 20; audit enabled.") && !proposal.contains("<Keep"));
    assert_eq!(
        proposal.replace("Limit 20; audit enabled.", "Limit 30; existing policy."),
        old_limit.replace(child, "")
    );
    assert!(other.contains("Three retries; backoff enabled."));
    assert_eq!(
        other.replace("Three retries; backoff enabled.", "One retry."),
        old_retry
    );
    run(&u, r, &["change", "pin", ID, "--refresh"], 0);
    let refreshed = pins(&dir);
    for (id, key) in [("op-limit", "Limit"), ("op-retry", "Retry")] {
        assert_ne!(refreshed[id], old_pins[id]);
        assert_eq!(refreshed[id], digest(&current, key));
    }
    assert_eq!(payloads(), [proposal, other]);
    let before = snapshot(r);
    let refused = plan();
    assert_eq!(row(&refused, "op-limit")["code"], "child-unaccounted");
    assert_eq!(row(&refused, "op-retry")["freshness"], "fresh");
    assert_eq!(
        refused["would_drop"],
        json!([{"operation":"op-limit","target":LIMIT,"missing":["Keep"]}])
    );
    assert_eq!(snapshot(r), before);
    let applied = report(&u, r, &["change", "apply", ID], 1);
    assert_eq!(applied["outcome"], "refused");
    assert_eq!(applied["files"], json!([]));
    assert_eq!(snapshot(r), before);
    assert!(!dir.join("closure.toml").exists());
    assert_eq!(text(&r.join(DOC)), current);
}

pub(super) fn trial_06_authored_question_parity() {
    let tmp = tempfile::tempdir().unwrap();
    let u = UserScratch::new();
    let r = init_flow(&u, tmp.path());
    change(&u, &r, ID);
    let question = "Should receipts expire?";
    run(&u, &r, &["change", "ask", ID, question], 0);
    let questions = report(&u, &r, &["change", "questions", ID], 0);
    let q = &questions["questions"][0];
    assert_eq!(q["text"], question);
    assert_eq!(q["state"], "open");
    let id = q["id"].as_str().unwrap();
    assert!(!id.is_empty());
    let status = || {
        let bytes = run(&u, &r, &["--json", "process", "status", "--change", ID], 0);
        let tool = mcp(&u, &r, "process_status", json!({"change":ID}));
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert_eq!(
            bytes,
            tool["content"][0]["text"].as_str().unwrap().as_bytes()
        );
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value, tool["structuredContent"]);
        assert_eq!(value["protocol"], "vibe-process-status/2");
        assert_eq!(value["process"], "vibesdd");
        let states: Vec<_> = value["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| (a["id"].as_str().unwrap(), a["state"].as_str().unwrap()))
            .collect();
        assert_eq!(
            states,
            [
                ("intent", "done"),
                ("acceptance", "done"),
                ("delta", "ready"),
                ("work", "ready")
            ]
        );
        value["gates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == "no-open-questions")
            .unwrap()
            .clone()
    };
    let gate = status();
    assert_eq!(gate["kind"], "no-open-questions");
    assert_eq!(gate["status"], "unsatisfied");
    assert!(gate["detail"].as_str().unwrap().contains(id));
    run(&u, &r, &["change", "answer", ID, id, "No."], 0);
    assert_eq!(status()["status"], "satisfied");
}

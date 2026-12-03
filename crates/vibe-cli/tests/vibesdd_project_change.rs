specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-CHANGE");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/reduced.rs"]
mod reduced;
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{Group, manifest::Lockfile};
use vibe_test_support::UserScratch;
use vibe_workspace::vibedeps::{read_slot_record, slot_abs_path};

fn argv(line: &str) -> Vec<String> {
    let cmd = vibe_doc::examples::command::parse(line).unwrap();
    assert_eq!(cmd.program, vibe_doc::examples::command::Program::Vibe);
    cmd.args
}

fn start(user: &UserScratch, root: &Path, args: &[String]) -> (PathBuf, Value) {
    let changes = root.join("vibevm/vibespecs/changes");
    let dirs = || -> BTreeSet<PathBuf> {
        fs::read_dir(&changes)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_dir())
            .collect()
    };
    fs::create_dir_all(&changes).unwrap();
    let before = dirs();
    user.vibe().current_dir(root).args(args).assert().success();
    let created: Vec<_> = dirs().difference(&before).cloned().collect();
    let [dir] = created.try_into().expect("one new directory");
    let m: toml::Value =
        toml::from_str(&fs::read_to_string(dir.join("change.toml")).unwrap()).unwrap();
    let m = serde_json::to_value(m).unwrap();
    assert_eq!(m["change"]["title"], "Limit retries");
    let id = dir.file_name().unwrap().to_str().unwrap();
    assert_eq!(m["change"]["id"], id);
    (dir, m)
}

const ORIGINS: [(&str, &str, &str); 2] =
    [("payments", "limits", "CAP"), ("audit", "events", "LOG")];

fn bound_change(args: &[String]) {
    let reg = reduced::reduced_registry();
    for (name, doc, id) in ORIGINS {
        let slot = reg.path().join(format!("org.acme/{name}/v1.0.0"));
        let common = slot.join("vibevm/vibespecs/common");
        fs::create_dir_all(&common).unwrap();
        fs::write(slot.join("vibe.toml"), format!("[package]\ngroup='org.acme'\nname='{name}'\nversion='1.0.0'\nkind='feat'\nepoch=1\nformat='normal'\n")).unwrap();
        fs::write(common.join(format!("{doc}.xml")), format!(r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">{doc}</title><{id} title="{doc}" kind="req" key="{doc}"><p>Record {doc}.</p></{id}></spec>"#)).unwrap();
    }
    let (_tmp, user, root, init) = support::init_package(reg.path());
    assert!(init.status.success(), "{init:?}");
    let file = root.join("vibe.toml");
    let mut manifest: toml::Table = toml::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    for (name, _, _) in ORIGINS {
        manifest["requires"]["packages"]
            .as_table_mut()
            .unwrap()
            .insert(format!("feat:org.acme/{name}"), "=1.0.0".into());
    }
    fs::write(file, toml::to_string(&manifest).unwrap()).unwrap();
    user.vibe()
        .current_dir(&root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(reg.path())
        .assert()
        .success();
    let lock = Lockfile::read(root.join(Lockfile::FILENAME)).unwrap();
    let (_, saved) = start(&user, &root, args);
    let actual = saved["origins"].as_array().unwrap();
    assert_eq!(actual.len(), 2);
    for (name, doc, id) in ORIGINS {
        let group = Group::parse("org.acme").unwrap();
        let pin = lock.find(&group, name).unwrap();
        assert_eq!(pin.version.to_string(), "1.0.0");
        let slot = slot_abs_path(&root, &group, name, &pin.version);
        let record = read_slot_record(&slot).unwrap();
        let hash = |path: &str| {
            assert!(slot.join(path).is_file());
            let row = record.files.iter().find(|f| f.path == path).unwrap();
            format!("sha256:{}", row.sha256)
        };
        let expected = json!({"package":format!("feat:org.acme/{name}@=1.0.0"), "manifest_sha256":hash("vibe.toml"), "documents":[{"address":format!("spec://org.acme/{name}/common/{doc}#{id}"), "sha256":hash(&format!("vibevm/vibespecs/common/{doc}.xml"))}]});
        assert!(actual.contains(&expected), "{actual:?}");
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-CHANGE")]
fn vibesdd_project_change_contract() {
    let (_tmp, user, root) = support::exercise_package();
    let (skill, recipe) = projection::project_skill(&root, &user, "vibesdd-change", "start.md");
    assert!(skill.contains(
        "Ask only when an unknown changes the contract, never to confirm the stated intent"
    ));
    let fences: Vec<_> = recipe.split("```").collect();
    let [_, bound, roles, local, _] = fences.as_slice() else {
        panic!("expected two fenced examples")
    };
    let bound = argv(bound.trim());
    assert_eq!(bound.len(), 8);
    assert_eq!(
        bound[..5],
        ["change", "new", "--title", "Limit retries", "--from"]
    );
    assert_eq!(bound[6], "--from");
    let roles = roles.trim().strip_prefix("Intent: ").unwrap();
    let (intent, rest) = roles.split_once(" Acceptance: ").unwrap();
    let (acceptance, question) = rest.split_once(" A material unknown").unwrap();
    assert!(question.contains("`vibe change ask ID \"When does the attempt count reset?\"`"));
    assert!(question.contains("Record the answer before an operation that depends on it"));
    let line = skill
        .split('`')
        .find(|s| s.starts_with("vibe change new "))
        .unwrap();
    let (dir, change) = start(&user, &root, &argv(line));
    assert_eq!(change["origins"], json!([]));
    for (role, body) in [("intent", intent), ("acceptance", acceptance)] {
        assert!(!body.trim().is_empty());
        let docs = change["documents"].as_array().unwrap();
        let doc = docs.iter().find(|d| d["role"] == role).unwrap();
        fs::write(dir.join(doc["path"].as_str().unwrap()), body).unwrap();
    }
    let id = change["change"]["id"].as_str().unwrap();
    let run = |line: &str| -> Value {
        let args = argv(line)
            .into_iter()
            .map(|a| if a == "ID" { id.to_owned() } else { a });
        projection::json(user.vibe().current_dir(&root).arg("--json").args(args))
    };
    let mut lines = local.trim().lines();
    assert_eq!(run(lines.next().unwrap())["operation"]["base"], "absent");
    let check = lines.next().unwrap();
    assert_eq!(check, "vibe change check ID");
    assert!(lines.next().is_none());
    let report = run(check);
    let ops = report["changes"][0]["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["target"], "spec://org.fixture/demo/principles#CAP");
    assert_eq!(ops[0]["freshness"], "fresh");
    bound_change(&bound);
}

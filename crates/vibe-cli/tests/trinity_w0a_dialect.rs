//! Selected-node mirror publication and its write boundary.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};
use vibe_test_support::UserScratch;

const SPECS: &str = "vibevm/vibespecs";
const MARKER: &str = "LOWERED.toml";
const DRAFT: &[u8] = b"# Queue\n\n## Purpose\n\nKeep requests in order.\n\n## Requirements\n\n### Requirement: Arrival order\n\nRequests SHALL be queued on arrival.\n";

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn node(root: &Path, name: &str, table: &str, mounts: &[&str], extra: &str) {
    let mut manifest = format!("[{table}]\nname='{name}'\ngroup='org.example'\nversion='1.0.0'\n");
    if table == "package" {
        manifest.push_str("kind='flow'\n");
    }
    manifest.push_str(extra);
    for mount in mounts {
        let source = format!("input-{mount}");
        manifest.push_str(&format!("\n[[{table}.sources]]\ndirectory='{source}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='{mount}'\n"));
        put(&root.join(&source).join("specs/queue/spec.md"), DRAFT);
        for (rel, bytes) in rendered(&source) {
            put(&root.join(SPECS).join(mount).join(rel), &bytes);
        }
    }
    put(&root.join("vibe.toml"), manifest.as_bytes());
}

fn rendered(source: &str) -> BTreeMap<PathBuf, Vec<u8>> {
    let tree = SourceTree {
        files: vec![SourceFile {
            path: "specs/queue/spec.md".into(),
            bytes: DRAFT.into(),
        }],
    };
    let recipe = recipe("openspec", "2.2").unwrap();
    render_tree(recipe.id(), source, &tree, &recipe.lower(&tree))
        .into_iter()
        .map(|file| (file.path.into(), file.bytes))
        .collect()
}

// Include directory entries so an empty directory created outside the mounts is visible.
fn snapshot(root: &Path, skip: &[&Path]) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut entries = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir).unwrap() {
            let item = item.unwrap();
            let path = item.path();
            if skip.contains(&path.as_path()) {
                continue;
            }
            let kind = item.file_type().unwrap();
            let value = if kind.is_dir() {
                dirs.push(path.clone());
                None
            } else {
                assert!(kind.is_file());
                Some(fs::read(&path).unwrap())
            };
            entries.insert(path.strip_prefix(root).unwrap().to_owned(), value);
        }
    }
    entries
}

fn sync(user: &UserScratch, cwd: &Path, path: Option<&Path>, format: &[&str]) -> Output {
    let mut cmd = user.vibe();
    cmd.current_dir(cwd).args(["dialect", "sync"]).args(format);
    if let Some(selected) = path {
        cmd.arg("--path").arg(selected);
    }
    cmd.output().unwrap()
}

fn report(output: Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn row(mount: &str, written: usize, removed: usize) -> Value {
    json!({"mount":mount,"status":if written + removed == 0 {"unchanged"} else {"synced"},"written":written,"removed":removed})
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#UNAPPLIED-CONTENT")]
fn openspec_explains_unapplied_delta_without_blocking() {
    const DELTA: &str = "input-catalog/changes/retire/specs/clock/spec.md";
    const REMOVAL: &str = "## Notes\nHistorical detail.\n\n## REMOVED Requirements\n\n### Requirement: Arrival order\n";
    const ADVISORY: &str = "openspec-remove-absent-baseline";
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    node(
        root,
        "suite",
        "project",
        &[],
        "\n[[project.sources]]\ndirectory='input-catalog'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='catalog'\n",
    );
    let user = UserScratch::new();
    let run = |args: &[&str]| user.vibe().current_dir(root).args(args).output().unwrap();
    let read = |args: &[&str], expected: i32| {
        let before = snapshot(root, &[]);
        let out = run(args);
        assert_eq!(out.status.code(), Some(expected), "{out:?}");
        assert_eq!(snapshot(root, &[]), before);
        out.stdout
    };
    let plan = |expected| -> Value {
        serde_json::from_slice(&read(
            &["change", "apply", "catalog:retire", "--plan-only", "--json"],
            expected,
        ))
        .unwrap()
    };
    let has_code = |p: &Value, code: &str| {
        p["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == code)
    };
    let delta = root.join(DELTA);
    put(&delta, format!("# Retire ordering\n\nClocks no longer queue requests.\nEvents carry timestamps instead.\n\n{REMOVAL}").as_bytes());
    let check = || String::from_utf8(read(&["dialect", "check"], 0)).unwrap();
    let text = check();
    let intro = text
        .lines()
        .find(|line| line.starts_with(&format!("warning unsupported-construct {DELTA}:3-4 ")))
        .unwrap();
    assert!(
        intro.contains("proposal.md") && intro.contains("design.md"),
        "{intro}"
    );
    assert_eq!(text.matches("proposal.md").count(), 1);
    assert_eq!(text.matches("design.md").count(), 1);
    let absent = plan(0);
    let op = &absent["operations"][0];
    assert_eq!(op["outcome"], "already-applied");
    assert!(op["code"].is_null());
    assert!(has_code(&absent, "already-applied"));
    let advisory = absent["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == ADVISORY)
        .unwrap();
    assert_eq!(advisory["severity"], "info");
    assert!(
        op["target"]
            .as_str()
            .unwrap()
            .starts_with("spec://org.example/suite/catalog/clock#")
    );
    assert_eq!(advisory["address"], op["target"]);
    let message = advisory["message"].as_str().unwrap();
    for phrase in ["no baseline", "nothing to delete", "upstream archive"] {
        assert!(message.contains(phrase), "{message}");
    }

    put(&delta, format!("# Retire ordering\n\n{REMOVAL}").as_bytes());
    let text = check();
    assert!(!text.contains("proposal.md") && !text.contains("design.md"));
    assert!(text.contains(&format!("warning unsupported-construct {DELTA}:3-4 ")));
    let baseline = root.join("input-catalog/specs/clock/spec.md");
    let existing = format!(
        "{}\n#### Scenario: First request\n\nThe first request enters an empty queue.\n",
        std::str::from_utf8(DRAFT).unwrap()
    );
    let other = existing.replace("Arrival order", "Request limit");
    put(&baseline, other.as_bytes());
    let missing_unit = plan(0);
    assert_eq!(missing_unit["operations"][0]["outcome"], "already-applied");
    assert!(!has_code(&missing_unit, ADVISORY));

    let populated = format!(
        "{other}\n### Requirement: Arrival order\n\nRequests SHALL enter in order.\n\n#### Scenario: Queued arrival\n\nA later request follows an earlier request.\n"
    );
    put(&baseline, populated.as_bytes());
    let unpinned = plan(1);
    assert_eq!(unpinned["operations"][0]["code"], "unpinned-base");
    assert!(!has_code(&unpinned, ADVISORY));
    assert!(run(&["change", "pin", "catalog:retire"]).status.success());
    let pinned = plan(0);
    assert_eq!(pinned["operations"][0]["outcome"], "apply");
    assert!(!has_code(&pinned, ADVISORY));

    put(
        &delta,
        b"## Historical Requirements\n### Requirement: Arrival order\n",
    );
    let malformed = String::from_utf8(read(&["dialect", "check"], 1)).unwrap();
    assert!(malformed.contains(&format!("error unsupported-construct {DELTA}:1-2 ")));
    assert!(!malformed.contains("proposal.md") && !malformed.contains("design.md"));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-079#TITLE-CODEC-DECODE")]
fn human_requirements_and_units_pair_unicode_title_with_exact_uri() {
    const REQ: &str = "spec://org.example/suite/catalog/menu#Caf-c3-a9";
    const SCENARIO: &str = "spec://org.example/suite/catalog/menu#Caf-c3-a9-s-Hot_caf-c3-a9";
    const NATIVE: &str = "spec://org.example/suite/native#Caf-c3-a9";
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    node(
        root,
        "suite",
        "project",
        &[],
        "\n[[project.sources]]\ndirectory='input'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='catalog'\n",
    );
    put(&root.join("input/specs/menu/spec.md"), "# Menu\n\n## Purpose\n\nPlace orders.\n\n## Requirements\n\n### Requirement: Café\n\nThe menu SHALL list coffee.\n\n#### Scenario: Hot café\n\nThe guest receives coffee.\n".as_bytes());
    put(&root.join(SPECS).join("native.xml"), br#"<spec xmlns="https://vibevm.org/spec/1"><title id="native">Menu</title><Caf-c3-a9 title="Literal" kind="req"><p>Keep this id.</p></Caf-c3-a9></spec>"#);
    let user = UserScratch::new();
    let before = snapshot(root, &[]);
    let run = |args: &[&str]| {
        let output = user.vibe().current_dir(root).args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(snapshot(root, &[]), before);
        String::from_utf8(output.stdout).unwrap()
    };
    let requirements = run(&["requirements"]);
    let columns = "authoring=unmarked requires=unclassified adoption=not-applicable relations=0";
    assert!(
        requirements
            .lines()
            .any(|r| r == format!("{REQ} title=Café {columns}")),
        "{requirements}"
    );
    assert!(
        requirements
            .lines()
            .any(|r| r == format!("{NATIVE} {columns}"))
    );
    let units = run(&["units"]);
    assert_eq!(
        units.lines().skip(2).collect::<Vec<_>>(),
        [
            format!("{REQ} kind=req space=baseline key=Café"),
            format!("{SCENARIO} kind=scenario space=baseline key=Hot café"),
            format!("{NATIVE} kind=req space=baseline"),
        ]
    );
    fn members(value: &Value, expected: &[&str]) {
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), expected.len(), "{object:?}");
        assert!(
            expected.iter().all(|key| object.contains_key(*key)),
            "{object:?}"
        );
    }
    let requirements: Value = serde_json::from_str(&run(&["requirements", "--json"])).unwrap();
    members(
        &requirements,
        &[
            "requirements",
            "observation",
            "query",
            "sources",
            "relation_sources",
            "rows",
            "truncated",
        ],
    );
    let rows = requirements["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (row, address) in rows.iter().zip([REQ, NATIVE]) {
        members(
            row,
            &["address", "adoption", "authoring", "relations", "source"],
        );
        assert_eq!(row["address"], address);
    }
    let units: Value = serde_json::from_str(&run(&["units", "--json"])).unwrap();
    members(
        &units,
        &[
            "protocol",
            "observation",
            "query",
            "units",
            "diagnostics",
            "truncated",
        ],
    );
    let entries = units["units"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    for (entry, (address, key)) in entries.iter().zip([
        (REQ, Some("Café")),
        (SCENARIO, Some("Hot café")),
        (NATIVE, None),
    ]) {
        members(
            entry,
            &[
                "address",
                "kind",
                "key",
                "label",
                "parent",
                "space",
                "digest",
                "source",
                "origin",
                "relations",
            ],
        );
        assert_eq!(entry["address"], address);
        assert_eq!(entry["key"], json!(key));
    }
    assert_eq!(
        run(&["requirements", "--quiet"]),
        "requirements 2: selected=. sources=1 rows=2 truncated=false\n"
    );
    assert_eq!(
        run(&["units", "--quiet"]),
        "units 1: units=3 truncated=false\n"
    );
}

#[test]
fn sync_changes_only_selected_owned_mounts() {
    let scratch = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let root = scratch.path();
    let selected = root.join("worker");
    let sibling = root.join("peer");
    node(
        root,
        "suite",
        "project",
        &["catalog"],
        "\n[workspace]\nmembers=['worker','peer','empty']\n",
    );
    node(&sibling, "peer", "package", &["catalog"], "");
    node(&selected, "worker", "package", &["zeta", "alpha"], "");
    node(&root.join("empty"), "empty", "package", &[], "");
    let parent = selected.join(SPECS);
    let first = parent.join("zeta");
    let second = parent.join("alpha");
    for node in [root, &sibling] {
        put(&node.join(SPECS).join("catalog/queue.xml"), b"not selected");
    }
    let lock = format!(
        "# lock sentinel\npackage=[]\n[meta]\nschema_version={}\ngenerated_by='fixture'\ngenerated_at='2025-01-01T00:00:00Z'\n",
        vibe_core::manifest::CURRENT_SCHEMA_VERSION
    );
    put(&root.join("vibe.lock"), lock.as_bytes());
    put(
        &selected.join(".claude/skills/example/SKILL.md"),
        b"skill sentinel",
    );
    put(&parent.join("boot/INDEX.md"), b"boot sentinel");
    let outside = snapshot(root, &[&first, &second]);
    fs::remove_file(first.join("queue.xml")).unwrap();
    put(&second.join(MARKER), b"old marker");
    let call = || report(sync(&user, &selected, None, &["--json"]));
    let expected = |a, b, c, d| json!({"mounts":[row("zeta",a,b),row("alpha",c,d)],"written":a+c,"removed":b+d});
    assert_eq!(
        report(sync(&user, root, Some(&selected), &["--json"])),
        expected(1, 0, 1, 0)
    );
    put(&first.join("queue.xml"), b"old document");
    assert_eq!(call(), expected(1, 0, 0, 0));
    put(&first.join("obsolete.xml"), b"obsolete");
    assert_eq!(call(), expected(0, 1, 0, 0));
    fs::create_dir(first.join("vacant")).unwrap();
    assert_eq!(call(), expected(0, 1, 0, 0));
    let stamp = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    for (mount, source) in [(&first, "input-zeta"), (&second, "input-alpha")] {
        let files = rendered(source);
        assert_eq!(
            snapshot(mount, &[]),
            files
                .iter()
                .map(|(k, v)| (k.clone(), Some(v.clone())))
                .collect()
        );
        for rel in files.keys() {
            fs::File::options()
                .write(true)
                .open(mount.join(rel))
                .unwrap()
                .set_modified(stamp)
                .unwrap();
        }
    }
    assert_eq!(call(), expected(0, 0, 0, 0));
    for mount in [&first, &second] {
        for rel in [MARKER, "queue.xml"] {
            assert_eq!(
                fs::metadata(mount.join(rel)).unwrap().modified().unwrap(),
                stamp
            );
        }
    }
    for (opts, lines) in [(&[][..], 3), (&["--quiet"][..], 1)] {
        let out = sync(&user, &selected, None, opts);
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert_eq!(text.lines().count(), lines, "{text}");
        assert!(text.contains("written=0 removed=0"));
        if lines == 3 {
            assert!(text.contains("zeta") && text.contains("alpha"));
        }
    }
    assert_eq!(
        report(sync(&user, &root.join("empty"), None, &["--json"])),
        json!({"mounts":[],"written":0,"removed":0})
    );
    assert_eq!(snapshot(root, &[&first, &second]), outside);

    // The second row loses ownership. The first is stale but may not be repaired.
    put(&first.join("queue.xml"), b"leave unchanged on refusal");
    fs::remove_dir_all(&second).unwrap();
    fs::create_dir(&second).unwrap();
    let before = snapshot(root, &[]);
    let refused = sync(&user, &selected, None, &["--json"]);
    assert!(
        !refused.status.success()
            && String::from_utf8_lossy(&refused.stderr).contains("LOWERED.toml"),
        "{refused:?}"
    );
    assert_eq!(snapshot(root, &[]), before);
    fs::remove_dir(&second).unwrap();
    assert_eq!(call(), expected(1, 0, 2, 0));

    #[cfg(unix)]
    {
        // Both valid markers are reachable through a redirected parent. Neither
        // the original selected mounts nor their external lookalikes may change.
        put(&first.join("queue.xml"), b"selected stale");
        let parked = second.with_file_name("parked");
        fs::rename(&second, &parked).unwrap();
        std::os::unix::fs::symlink(&parked, &second).unwrap();
        let first_before = snapshot(&first, &[]);
        let second_before = snapshot(&parked, &[]);
        let out = sync(&user, &selected, None, &["--json"]);
        assert!(!out.status.success(), "{out:?}");
        assert_eq!(snapshot(&first, &[]), first_before);
        assert_eq!(snapshot(&parked, &[]), second_before);
        fs::remove_file(&second).unwrap();
        fs::rename(&parked, &second).unwrap();

        let saved = parent.with_file_name("original");
        fs::rename(&parent, &saved).unwrap();
        let external = tempfile::tempdir().unwrap();
        for mount in ["zeta", "alpha"] {
            put(
                &external.path().join(mount).join(MARKER),
                b"external marker",
            );
            put(
                &external.path().join(mount).join("foreign.xml"),
                b"external bytes",
            );
        }
        let selected_before = snapshot(&saved, &[]);
        let external_before = snapshot(external.path(), &[]);
        std::os::unix::fs::symlink(external.path(), &parent).unwrap();
        let out = sync(&user, &selected, None, &["--json"]);
        assert!(!out.status.success(), "{out:?}");
        assert_eq!(snapshot(&saved, &[]), selected_before);
        assert_eq!(snapshot(external.path(), &[]), external_before);
    }
}

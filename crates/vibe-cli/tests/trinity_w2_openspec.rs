//! Classic delivery is a decision card, not an embedded copy of the external CLI.

use std::{collections::BTreeSet, fs, path::Path};

use semver::{Version, VersionReq};
use vibe_test_support::UserScratch;

const SETUP: &str = "openspec-classic-setup";
const CARD: &str = "references/first-run.md";
const SLOT: &str = "vibevm/vibedeps/org.vibevm.openspec.openspec/1.0.0";
const SENTINEL: &[u8] = b"local loader notes\r\n\xff";

// Interpret the installed checklist against observations. This exercises the card,
// not an upstream init or the behavior of a particular agent reading the card.
fn first_refusal<'a>(card: &'a str, observations: &[(&str, &str)]) -> Option<&'a str> {
    let rows = card.lines().filter(|line| line.starts_with("| ")).skip(2);
    assert_eq!(rows.clone().count(), observations.len());
    for (row, &(label, observed)) in rows.zip(observations) {
        let fields: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        let [check, required, refusal] = fields[..] else {
            panic!("invalid card row: {row}")
        };
        assert_eq!(check, label);
        assert!(refusal.starts_with("Stop: "));
        let passes = if check == "Node version" {
            Version::parse(observed).is_ok_and(|v| VersionReq::parse(required).unwrap().matches(&v))
        } else {
            required.split(" or ").any(|allowed| allowed == observed)
        };
        if !passes {
            return Some(refusal);
        }
    }
    None
}

fn assert_card(card: &str, occupied: &Path) {
    let mut inputs = [
        ("Project and destination", "unambiguous"),
        ("Local CLI", "present"),
        ("Package identity", "@fission-ai/openspec"),
        ("Node version", "22.20.0"),
        ("CLI version", "2.3.0"),
        ("Loader capability", "project-local delivery"),
        ("Target ownership", "vacant"),
    ];
    assert!(first_refusal(card, &inputs).is_none());
    inputs[6].1 = "verified upstream";
    inputs[3].1 = "23.0.0";
    assert!(first_refusal(card, &inputs).is_none());
    for (idx, value, reason) in [
        (0, "two possible destinations", "one exact project"),
        (1, "absent", "no download"),
        (2, "unrelated package", "do not execute"),
        (3, "22.19.9", "runtime"),
        (3, "unknown", "runtime"),
        (4, "2.2.0", "required and observed"),
        (5, "global only", "project-scope capability"),
        (6, "unknown", "preserve existing bytes"),
    ] {
        let mut case = inputs;
        case[idx].1 = value;
        assert!(first_refusal(card, &case).unwrap().contains(reason));
    }
    assert!(fs::symlink_metadata(occupied).unwrap().is_dir());
    inputs[6].1 = "foreign directory";
    assert!(
        first_refusal(card, &inputs)
            .unwrap()
            .contains("colliding path")
    );
    #[cfg(unix)]
    {
        let alias = occupied.with_file_name("openspec-propose");
        std::os::unix::fs::symlink(occupied, &alias).unwrap();
        assert!(fs::symlink_metadata(&alias).unwrap().is_symlink());
        assert_eq!(
            alias.canonicalize().unwrap(),
            occupied.canonicalize().unwrap()
        );
        inputs[6].1 = "link to foreign directory";
        assert!(
            first_refusal(card, &inputs)
                .unwrap()
                .contains("link target")
        );
        assert_eq!(fs::read(alias.join("SKILL.md")).unwrap(), SENTINEL);
    }
    for instruction in [
        "openspec --version",
        "node --version",
        "exact loader destination",
        "resolved symlink target",
        "no writes made",
        "Never download",
        "not an all-workflows preset",
        "`opsx-*` aliases are off by default",
        "upstream-owned `openspec` router",
        "explicit user approval",
        "never remove upstream-owned files",
    ] {
        assert!(card.contains(instruction), "missing: {instruction}");
    }
}

fn upstream_entries(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|s| {
            s != SETUP && (s == "openspec" || s.starts_with("openspec-") || s.starts_with("opsx-"))
        })
        .collect()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-018#skill-decl")]
fn w2_classic_setup_respects_external_ownership() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let loader = root.join(".claude/skills");
    let foreign = loader.join("openspec");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("SKILL.md"), SENTINEL).unwrap();
    let before = upstream_entries(&loader);
    fs::write(root.join("vibe.toml"), "[project]\ngroup='org.example'\nname='notes'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.openspec/openspec'='=1.0.0'\n").unwrap();
    user.vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../vibevm/vibepacks")
                .canonicalize()
                .unwrap(),
        )
        .assert()
        .success();
    let slot = root.join(SLOT);
    let manifest: toml::Table = fs::read_to_string(slot.join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let [skill] = manifest["skill"].as_array().unwrap().as_slice() else {
        panic!("expected only setup")
    };
    assert_eq!(skill["name"].as_str(), Some(SETUP));
    assert!(!manifest.contains_key("requires"));
    let boot = format!("{SLOT}/vibevm/vibespecs/boot/20-flow-openspec-classic.xml");
    let index: toml::Table = fs::read_to_string(root.join("vibevm/vibespecs/boot/INDEX.md"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"].as_str() == Some(&boot))
    );
    let skill_path = format!("{SLOT}/skills/{SETUP}/SKILL.md");
    assert!(
        fs::read_to_string(root.join(boot))
            .unwrap()
            .contains(&skill_path)
    );
    let project_skill = |verb: &str| {
        user.vibe()
            .current_dir(root)
            .args([
                "--offline",
                "skill",
                verb,
                "--scope",
                "project",
                "--agent",
                "claude",
                "--skill",
                SETUP,
                "--yes",
            ])
            .assert()
            .success();
    };
    project_skill("install");
    let setup = loader.join(SETUP);
    let entry = fs::read_to_string(setup.join("SKILL.md")).unwrap();
    assert_eq!(entry, fs::read_to_string(root.join(skill_path)).unwrap());
    assert!(entry.contains(&format!("]({CARD})")));
    assert_eq!(upstream_entries(&loader), before);
    assert!(!root.join("openspec").exists());
    assert_card(&fs::read_to_string(setup.join(CARD)).unwrap(), &foreign);
    let after_preflight = upstream_entries(&loader);
    project_skill("uninstall");
    assert!(!setup.exists());
    assert_eq!(upstream_entries(&loader), after_preflight);
    assert_eq!(fs::read(foreign.join("SKILL.md")).unwrap(), SENTINEL);
    assert!(!root.join("openspec").exists());
}

const ENHANCED: &str = "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0";
const CONTRACT: &str = "references/bindings-contract.md";

fn assert_binding_documents(slot: &Path) {
    let contract = slot.join(CONTRACT);
    let text = fs::read_to_string(&contract).unwrap();
    let readme = fs::read_to_string(slot.join("README.md")).unwrap();
    assert!(readme.contains(&format!("]({CONTRACT})")));
    for (target, fields) in [
        (
            "../templates/project-binding.template.md",
            &[
                "Source root",
                "Implementation root",
                "Full provider identity",
                "Task authority",
                "Portable evidence",
            ][..],
        ),
        (
            "../templates/local-binding.template.md",
            &[
                "Project check ID",
                "Runner and arguments",
                "<checkout-identity>",
                "<change-id>",
                "<context-id>",
            ][..],
        ),
        (
            "analyst-questions.template.md",
            &[
                "Observation and location",
                "Factual discrepancy",
                "Analyst response and evidence",
                "Remaining owner fork",
                "Recommendation and consequence",
                "Actual owner selection",
            ][..],
        ),
    ] {
        assert!(
            text.contains(&format!("]({target})")),
            "missing link to {target}"
        );
        let doc = fs::read_to_string(contract.parent().unwrap().join(target)).unwrap();
        for field in fields {
            assert!(doc.contains(field), "missing {field} in {target}");
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-BOOT")]
fn w2_bindings_follow_installed_providers() {
    for (rules, planning) in [(false, false), (true, false), (false, true), (true, true)] {
        let user = UserScratch::new();
        let consumer = tempfile::tempdir().unwrap();
        let root = consumer.path();
        // Trap accidental discovery of a private runner mapping. Backdate its access
        // timestamp before install so even a read that ignores parse errors is visible.
        let private = user.settings.join("vibeopenspec.local.md");
        fs::write(&private, SENTINEL).unwrap();
        let file = fs::File::options().write(true).open(&private).unwrap();
        file.set_times(
            fs::FileTimes::new()
                .set_accessed(std::time::UNIX_EPOCH + std::time::Duration::from_secs(946684800)),
        )
        .unwrap();
        drop(file);
        let before = fs::metadata(&private).unwrap().accessed().unwrap();

        let mut deps = String::from(
            "[project]\ngroup='org.example'\nname='notes'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.openspec/vibeopenspec'='=1.0.0'\n",
        );
        let main = "21-flow-vibeopenspec.xml";
        let mut expected = vec![main];
        if rules {
            deps.push_str("'flow:org.vibevm.world/working-rules'='=1.0.15'\n");
            expected.push("21a-working-rules.xml");
        }
        if planning {
            deps.push_str("'flow:org.vibevm.world/multi-user-planning'='=1.0.14'\n");
            expected.push("21b-multi-user-planning.xml");
        }
        fs::write(root.join("vibe.toml"), deps).unwrap();
        user.vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../vibevm/vibepacks")
                    .canonicalize()
                    .unwrap(),
            )
            .assert()
            .success();
        let index: toml::Table = fs::read_to_string(root.join("vibevm/vibespecs/boot/INDEX.md"))
            .unwrap()
            .parse()
            .unwrap();
        let prefix = format!("{ENHANCED}/");
        let actual: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["path"].as_str().unwrap().strip_prefix(&prefix))
            .collect();
        let slot = root.join(ENHANCED);
        let boot = "vibevm/vibespecs/boot";
        assert_eq!(
            actual,
            expected
                .iter()
                .map(|name| format!("{boot}/{name}"))
                .collect::<Vec<_>>(),
            "rules={rules} planning={planning}"
        );
        let pointer = fs::read_to_string(slot.join(boot).join(main)).unwrap();
        assert!(pointer.contains(&format!("{ENHANCED}/{CONTRACT}")));
        assert_binding_documents(&slot);
        for name in ["vibeopenspec.project.md", "vibeopenspec.local.md"] {
            assert!(!root.join(name).exists(), "install instantiated {name}");
        }
        assert_eq!(fs::metadata(&private).unwrap().accessed().unwrap(), before);
        assert_eq!(fs::read(private).unwrap(), SENTINEL);
    }
}

// Read the owner's cards directly: registration and loader projection are separate gates.
fn author_card(name: &str) -> String {
    let skills = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v1.0.0/skills");
    let card = fs::read_to_string(skills.join(name).join("SKILL.md")).unwrap();
    assert!(card.starts_with(&format!("---\nname: {name}\ndescription: ")));
    card
}

fn decision<'a>(card: &'a str, observation: &str) -> (&'a str, &'a str) {
    let mut matching = card.lines().filter_map(|line| {
        let cells: Vec<_> = line
            .strip_prefix('|')?
            .strip_suffix('|')?
            .split('|')
            .map(str::trim)
            .collect();
        match cells[..] {
            [when, action, stop] if when == observation => Some((action, stop)),
            _ => None,
        }
    });
    let row = matching
        .next()
        .unwrap_or_else(|| panic!("no instruction for {observation}"));
    assert!(
        matching.next().is_none(),
        "ambiguous instructions for {observation}"
    );
    row
}

fn tree_bytes(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                dirs.push(path);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    out
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE"
)]
fn w2_authoring_routes_stop_at_the_artifact_frontier() {
    let router = author_card("vos");
    let mut next = None;
    for (request, destination, stop) in [
        (
            "Status or hypothetical",
            None,
            "no writes or session allocation",
        ),
        (
            "Investigate behavior",
            Some("vos-explore"),
            "capture needs consent",
        ),
        ("Start a named change", Some("vos-new"), "Scaffold only"),
        (
            "Advance one artifact",
            Some("vos-continue"),
            "one concrete output",
        ),
        (
            "Draft a reviewable plan",
            Some("vos-propose"),
            "plan review",
        ),
        (
            "Explicit batch of missing artifacts",
            Some("vos-ff"),
            "apply prerequisites",
        ),
        (
            "Revise the existing plan",
            Some("vos-update"),
            "affected scope",
        ),
    ] {
        let (action, limit) = decision(&router, request);
        assert!(limit.contains(stop), "{request}: {limit}");
        if let Some(expected) = destination {
            let name = action
                .strip_prefix("Read `")
                .unwrap()
                .strip_suffix("`.")
                .unwrap();
            assert_eq!(name, expected);
            let card = author_card(name);
            if request == "Advance one artifact" {
                next = Some(card);
            }
        } else {
            assert!(action.contains("vibe process status --change ID --with-gates"));
            assert!(action.contains("vibe dialect check"));
        }
    }
    let next = next.unwrap();
    let user = UserScratch::new();
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let write = |path: &str, body: &str| {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    };
    // No loader, classic, working-rules or planning provider in this consumer.
    write(
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='queue'\nversion='1.0.0'\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\n",
    );
    let id = "openspec:order";
    let dir = "openspec/changes/order";
    let base = "openspec/specs/inbox/spec.md";
    let req = "### Requirement: Queue order\n\nThe queue SHALL show the oldest entry first.\n\n#### Scenario: Two entries\n\n- **WHEN** two entries remain\n- **THEN** the oldest appears first\n";
    let baseline = format!(
        "# Inbox\n\n## Purpose\n\nKeep pending messages in a predictable order so readers can find them again.\n\n## Requirements\n\n{req}"
    );
    write(base, &baseline);
    let capabilities = ["inbox", "alerts"];
    write(
        &format!("{dir}/proposal.md"),
        &format!(
            "# Order\n\n## Capabilities\n\n- {}\n",
            capabilities.join("\n- ")
        ),
    );
    write(
        &format!("{dir}/specs/inbox/spec.md"),
        &format!(
            "## MODIFIED Requirements\n\n{}",
            req.replace("oldest", "newest")
        ),
    );
    let run = |args: &[&str], code| {
        let output = user
            .vibe()
            .current_dir(root)
            .args(["--offline", "--json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    for (add_alerts, expected_action, expected_stop) in [
        (
            false,
            "Repair one missing named delta",
            "do not advance to design or tasks",
        ),
        (true, "Draft one ready artifact", "no implementation"),
    ] {
        if add_alerts {
            write(
                &format!("{dir}/specs/alerts/spec.md"),
                "## ADDED Requirements\n\n### Requirement: Alert order\n\nAlerts SHALL follow inbox order.\n\n#### Scenario: Reading alerts\n\n- **WHEN** a reader opens alerts\n- **THEN** the newest appears first\n",
            );
        }
        let before = tree_bytes(root);
        let status = run(&["process", "status", "--change", id, "--with-gates"], 0);
        let check = run(&["dialect", "check"], 0);
        assert_eq!(check["sources"][0]["changes"], 1);
        assert!(
            check["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["severity"] != "error")
        );
        assert_eq!(status["gates"], serde_json::json!([]));
        let artifacts = status["artifacts"].as_array().unwrap();
        let specs = artifacts.iter().find(|a| a["id"] == "specs").unwrap();
        assert_eq!(specs["state"], "done");
        assert!(
            artifacts
                .iter()
                .any(|a| a["id"] == "design" && a["state"] == "ready")
        );
        let files = specs["files"].as_array().unwrap();
        let missing: Vec<_> = capabilities
            .iter()
            .map(|c| format!("specs/{c}/spec.md"))
            .filter(|p| !files.iter().any(|f| f.as_str() == Some(p)))
            .collect();
        let observation = if missing.is_empty() {
            "Complete set, next artifact ready"
        } else {
            assert_eq!(missing, ["specs/alerts/spec.md"]);
            "Partial capability set"
        };
        let (action, stop) = decision(&next, observation);
        assert!(
            action.contains(expected_action) && stop.contains(expected_stop),
            "{observation}: {action}; {stop}"
        );
        assert_eq!(tree_bytes(root), before);
    }

    let update = author_card("vos-update");
    let task = "Check queue order";
    write(&format!("{dir}/tasks.md"), &format!("- [ ] {task}\n"));
    // Compare the same refinement with no freeze, an unrelated freeze, and an affected one.
    for (frozen_task, action_text, stop_text) in [
        (None, "ordinary plan review", "No Neon prerequisite"),
        (
            Some("Check alert delivery"),
            "ordinary plan review",
            "No Neon prerequisite",
        ),
        (
            Some(task),
            "Reopen only that decision",
            "renewed owner freeze approval on that scope",
        ),
    ] {
        let observation = if frozen_task == Some(task) {
            "Recorded Neon freeze on the affected choice"
        } else {
            "No prior freeze on the affected choice"
        };
        let (action, stop) = decision(&update, observation);
        assert!(action.contains(action_text) && stop.contains(stop_text));
        if frozen_task.is_some_and(|other| other != task) {
            let (action, stop) = decision(&update, "Unaffected frozen choice");
            assert!(
                action.contains("Retain its recorded decision")
                    && stop.contains("No reopening or edits")
            );
        }
    }
    run(&["change", "pin", id], 0); // Fixture setup, not an update instruction.
    write(base, &baseline.replace("oldest", "shortest"));
    let before = tree_bytes(root);
    let review = run(&["change", "review", id], 0);
    let plan = run(&["change", "apply", id, "--plan-only"], 1);
    assert_eq!(review["aggregate_freshness"], "stale");
    assert_eq!(plan["freshness"], "stale");
    assert!(
        plan["operations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|op| op["code"] == "stale-base" && op["outcome"] == "refused")
    );
    let (action, stop) = decision(&update, "Stale basis");
    assert!(action.contains("conflicting target") && stop.contains("keep the original pin"));
    assert_eq!(tree_bytes(root), before);
}

fn put(root: &Path, path: &str, body: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, body).unwrap();
}

fn observe(user: &UserScratch, root: &Path, args: &[&str]) -> serde_json::Value {
    let result = user
        .vibe()
        .current_dir(root)
        .args(["--offline", "--json"])
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "{args:?}: {result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}

fn skill_dir(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v1.0.0/skills")
        .join(name)
}

fn check_task_authority(root: &Path) {
    let apply = author_card("vos-apply");
    let tuple = ["notes", "checkout", "sort", "review"];
    for (opt_in, candidate) in [
        (false, tuple),
        (true, tuple),
        (true, ["notes", "other", "sort", "review"]),
    ] {
        let branch = if !opt_in {
            "Ordinary request"
        } else if candidate == tuple {
            "Graph requested, all four identities match"
        } else {
            "Graph requested, binding differs or is incomplete"
        };
        let (action, stop) = decision(&apply, branch);
        if !opt_in {
            assert!(action.contains("`tasks.md`") && stop.contains("Do not look up private"));
            assert!(
                fs::read_to_string(root.join("openspec/changes/sort/tasks.md"))
                    .unwrap()
                    .contains("Display order")
            );
        } else if candidate == tuple {
            let rel = action
                .split_once("](")
                .unwrap()
                .1
                .split_once(')')
                .unwrap()
                .0;
            let guide = fs::read_to_string(skill_dir("vos-apply").join(rel)).unwrap();
            assert!(guide.contains("reads and writes") && guide.contains("human observation"));
        } else {
            assert!(action.starts_with("Stop") && stop.contains("Do not open or modify that plan"));
        }
    }
}

fn check_local_links(root: &Path) {
    let card = author_card("vos-verify");
    let (skip, stop) = decision(&card, "No explicit link audit");
    assert!(skip.starts_with("Skip") && stop.contains("Do not enumerate"));
    let (run, _) = decision(&card, "Explicit local link audit");
    let rel = run.split_once("](").unwrap().1.split_once(')').unwrap().0;
    let guide = skill_dir("vos-verify").join(rel);
    let text = fs::read_to_string(&guide).unwrap();
    let script = guide.parent().unwrap().join(
        text.split_once("[checker](")
            .unwrap()
            .1
            .split_once(')')
            .unwrap()
            .0,
    );
    let lint = |sources: &[&str]| {
        std::process::Command::new("python3")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg(&script)
            .arg(root)
            .args(sources)
            .output()
            .unwrap()
    };
    put(
        root,
        "context/reader.md",
        "[start](../00-start-here.md#links)\n[web](https://example.invalid/offline) [anchor](#next)\n",
    );
    put(root, "00-start-here.md", "[reader](context/reader.md)\n");
    let before = tree_bytes(root);
    assert!(
        lint(&["00-start-here.md", "context/reader.md"])
            .status
            .success()
    );
    assert_eq!(tree_bytes(root), before);
    put(
        root,
        "context/reader.md",
        "[missing](absent.md#x)\n[escape](../../sibling.md)\n[absolute](/forbidden)\n",
    );
    let before = tree_bytes(root);
    let output = lint(&["context/reader.md"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    for (i, reason) in [
        "absent.md",
        "outside project",
        "not a project-relative path",
    ]
    .iter()
    .enumerate()
    {
        assert!(
            errors
                .lines()
                .any(|s| s.starts_with(&format!("context/reader.md:{}:", i + 1))
                    && s.contains(reason)),
            "{errors}"
        );
    }
    assert_eq!(tree_bytes(root), before);
    #[cfg(unix)]
    {
        let alias = root.join("context/alias.md");
        std::os::unix::fs::symlink(root.parent().unwrap().join("private.md"), &alias).unwrap();
        let result = lint(&["context/alias.md"]);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("link traversal")
        );
        let result = lint(&["00-start-here.md"]);
        assert_eq!(result.status.code(), Some(0)); // No recursive traversal of linked Markdown.
        put(root, "context/reader.md", "[alias](alias.md)\n");
        let result = lint(&["context/reader.md"]);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8(result.stderr)
                .unwrap()
                .contains("context/reader.md:1: link traversal")
        );
        fs::remove_file(alias).unwrap();
    }
}

// This run is evidence of one caller assertion, not of the linked-but-unrun Rust test.
fn witness_order(root: &Path) {
    put(
        root,
        "test_order.py",
        "import unittest\nfrom inbox import display\nclass Order(unittest.TestCase):\n    def test_display(self):\n        self.assertEqual(display(['seen', 'unread']), ['unread', 'seen'])\n",
    );
    let run = || {
        std::process::Command::new("python3")
            .current_dir(root)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .args(["-m", "unittest", "test_order.Order.test_display"])
            .output()
            .unwrap()
    };
    put(
        root,
        "inbox.py",
        "def display(entries):\n    return list(entries)\n",
    );
    let red = run();
    let log = String::from_utf8(red.stderr).unwrap();
    assert_eq!(red.status.code(), Some(1));
    assert!(
        log.contains("AssertionError: Lists differ")
            && log.contains("Ran 1 test")
            && log.contains("failures=1"),
        "{log}"
    );
    put(
        root,
        "inbox.py",
        "def display(entries):\n    return list(reversed(entries))\n",
    );
    let green = run();
    let log = String::from_utf8(green.stderr).unwrap();
    assert!(
        green.status.success() && log.contains("Ran 1 test") && log.trim_end().ends_with("OK"),
        "{log}"
    );
}

fn change_observations(user: &UserScratch, root: &Path) {
    let id = "manual:sort";
    let linked = "spec://org.example/notes/manual/inbox#Seen";
    let gap = "spec://org.example/notes/manual/inbox#Unread";
    let neighbor = "spec://org.example/notes/manual/alerts#Notice";
    let review = observe(user, root, &["change", "review", id, "--with-coverage"]);
    let coverage = observe(user, root, &["coverage", "--change", id]);
    assert_eq!(review["coverage"], coverage["rows"]);
    let rows = coverage["rows"].as_array().unwrap();
    let selected: BTreeSet<_> = rows
        .iter()
        .map(|r| r["address"].as_str().unwrap())
        .collect();
    assert_eq!(selected, BTreeSet::from([linked, gap]), "{coverage}");
    let trace = rows.iter().find(|r| r["address"] == linked).unwrap();
    assert_eq!(
        trace["coverage_state"], "edge-present-run-not-observed",
        "{coverage}"
    );
    assert!(trace["observations"].as_array().unwrap().is_empty());
    let query = "kind:req scope:spec://org.example/notes/manual/ lacks:verifies";
    let hits = |r: &serde_json::Value| -> BTreeSet<String> {
        r["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["uri"].as_str().unwrap().to_owned())
            .collect()
    };
    let limited = observe(user, root, &["select", "--where", query, "--limit", "1"]);
    assert_eq!(limited["truncated"], true, "{limited}");
    assert_eq!(hits(&limited), BTreeSet::from([neighbor.into()]));
    let full = observe(user, root, &["select", "--where", query]);
    assert_eq!(full["truncated"], false);
    let all = hits(&full);
    assert!(all.contains(neighbor));
    assert_eq!(
        all.iter()
            .map(String::as_str)
            .filter(|a| selected.contains(a))
            .collect::<Vec<_>>(),
        [gap]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
fn w2_apply_and_verify_distinguish_execution_from_trace() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let provider = "org.vibevm.ai-native/go-ai-native-lang";
    for direct in [true, false] {
        let user = UserScratch::new();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("project");
        let dep = if direct {
            "'lang:org.vibevm.ai-native/go-ai-native-lang'='=1.0.14'"
        } else {
            "'stack:org.vibevm.ai-native/go-ai-native'='=1.0.13'"
        };
        let version = if direct { "1.0.14" } else { "1.0.13" };
        put(
            &root,
            "vibe.toml",
            &format!(
                "[project]\ngroup='org.example'\nname='notes'\nversion='1.0.0'\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='manual'\n[requires.packages]\n{dep}\n"
            ),
        );
        put(
            &root,
            "specmap.toml",
            "namespace='org.example/notes'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs']\n",
        );
        let requirement = |name, order| {
            format!(
                "### Requirement: {name}\n\n`req r1`\n\nThe view SHALL show {name} {order}.\n\n#### Scenario: Reading\n\n- **WHEN** opened\n- **THEN** show {name} {order}\n\n"
            )
        };
        let baseline = "# Display\n\n## Purpose\n\nReaders see entries in a stable order when they open this view.\n\n## Requirements\n\n";
        put(
            &root,
            "openspec/specs/alerts/spec.md",
            &format!("{baseline}{}", requirement("Notice", "first")),
        );
        put(
            &root,
            "openspec/specs/inbox/spec.md",
            &format!(
                "{baseline}{}{}",
                requirement("Seen", "first"),
                requirement("Unread", "last")
            ),
        );
        put(
            &root,
            "openspec/changes/sort/specs/inbox/spec.md",
            &format!(
                "## MODIFIED Requirements\n\n{}{}",
                requirement("Seen", "last"),
                requirement("Unread", "first")
            ),
        );
        put(
            &root,
            "openspec/changes/sort/proposal.md",
            "# Sort the inbox\n",
        );
        put(
            &root,
            "openspec/changes/sort/tasks.md",
            "- [ ] Display order\n",
        );
        put(
            &root,
            "crates/inbox/Cargo.toml",
            "[package]\nname='inbox'\nversion='0.1.0'\n",
        );
        put(
            &root,
            "crates/inbox/src/lib.rs",
            "#[test]\n#[specmark::spec(verifies = \"spec://org.example/notes/manual/inbox#Seen\")]\nfn seen_last() { panic!(\"not executed by the review\"); }\n",
        );
        put(tmp.path(), "private.md", "local binding sentinel\n");
        put(tmp.path(), "plan.toml", "selected='sort'\n");
        user.vibe()
            .current_dir(&root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&registry)
            .assert()
            .success();
        observe(&user, &root, &["dialect", "sync"]); // Fixture setup only.
        observe(&user, &root, &["change", "pin", "manual:sort"]); // Establish the delta's basis before review.
        if direct {
            witness_order(&root);
        }
        check_local_links(&root);
        let before = tree_bytes(tmp.path());
        check_task_authority(&root);
        let stacks = observe(&user, &root, &["list", "--kind", "stack"]);
        let langs = observe(&user, &root, &["list", "--kind", "lang"]);
        let ext = observe(&user, &root, &["extensions"]);
        assert_eq!(stacks["count"], usize::from(!direct));
        assert!(
            langs["packages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == "go-ai-native-lang" && p["version"] == version)
        );
        let lock: toml::Table = fs::read_to_string(root.join("vibe.lock"))
            .unwrap()
            .parse()
            .unwrap();
        let matches: Vec<_> = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                p["group"].as_str() == Some("org.vibevm.ai-native")
                    && p["name"].as_str() == Some("go-ai-native-lang")
            })
            .collect();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["version"].as_str(), Some(version));
        let slot = root
            .join("vibevm/vibedeps/org.vibevm.ai-native.go-ai-native-lang")
            .join(version);
        assert!(
            ext["declarations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["provider"]["identity"] == provider
                    && d["provider"]["version"] == version
                    && d["provider"]["root"].as_str() == slot.to_str())
        );
        let manifest: toml::Table = fs::read_to_string(slot.join("vibe.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let identity = &manifest["package"];
        assert_eq!(identity["group"], matches[0]["group"]);
        assert_eq!(identity["name"], matches[0]["name"]);
        assert_eq!(identity["kind"].as_str(), Some("lang"));
        assert_eq!(identity["version"], matches[0]["version"]);
        let descriptor = slot.join("verify-capability.toml");
        if direct {
            let cap: toml::Table = fs::read_to_string(descriptor).unwrap().parse().unwrap();
            assert_eq!(cap["schema"].as_integer(), Some(1));
            assert_eq!(cap["provider"].as_str(), Some(provider));
            assert_eq!(cap["version"].as_str(), Some(version));
            assert_eq!(cap["verify"]["command"][1].as_str(), Some("test"));
            change_observations(&user, &root);
        } else {
            assert!(
                !descriptor.try_exists().unwrap(),
                "stack must not borrow a newer verifier"
            );
        }
        assert!(
            tree_bytes(tmp.path()) == before,
            "verification changed source, plan or private bytes"
        );
    }
}

// Only execute the command printed in the selected decision row. A Stop row has
// no command; the scratch tree records the difference between advice and a write.
fn card_command(
    user: &UserScratch,
    root: &Path,
    command: &str,
    id: &str,
    exit: i32,
) -> serde_json::Value {
    let words: Vec<_> = command
        .trim_matches('`')
        .split_whitespace()
        .map(|w| match w {
            "ROOT" => root.to_str().unwrap(),
            "ID" => id,
            other => other,
        })
        .collect();
    assert_eq!(words.first(), Some(&"vibe"));
    let out = user
        .vibe()
        .current_dir(root)
        .args(["--offline", "--json"])
        .args(&words[1..])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(exit), "{words:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

const LABEL_HEADER: &str = "# Parcel labels\n\n## Purpose\n\nDescribe how the label is displayed to a clerk.\n\n## Requirements\n\n";
fn label(width: &str) -> String {
    format!(
        "### Requirement: Width\n\nThe label SHALL occupy {width} columns.\n\n#### Scenario: Printing\n\n- **WHEN** a label is printed\n- **THEN** it occupies {width} columns\n"
    )
}

fn label_node(root: &Path, name: &str, kind: &str, extra: &str, mounts: &[&str]) {
    let mut manifest =
        format!("[{kind}]\ngroup='org.example'\nname='{name}'\nversion='1.0.0'\n{extra}\n");
    for mount in mounts {
        manifest.push_str(&format!("[[{kind}.sources]]\ndirectory='src-{mount}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='{mount}'\n"));
        put(
            root,
            &format!("src-{mount}/specs/labels/spec.md"),
            &format!("{LABEL_HEADER}{}", label("four")),
        );
    }
    put(root, "vibe.toml", &manifest);
}

fn propose_width(user: &UserScratch, root: &Path, name: &str, width: &str) -> String {
    let active = format!("src-counter/changes/{name}");
    put(
        root,
        &format!("{active}/specs/labels/spec.md"),
        &format!("## MODIFIED Requirements\n\n{}", label(width)),
    );
    put(
        root,
        &format!("{active}/tasks.md"),
        "- [x] Measure printed label width\n",
    );
    let id = format!("counter:{name}");
    observe(user, root, &["change", "pin", &id]);
    id
}

fn mirror_consent_controls(user: &UserScratch, root: &Path, sync: &str) {
    let sibling = root.join("warehouse");
    label_node(
        root,
        "desk",
        "project",
        "[workspace]\nmembers=['warehouse']",
        &["counter", "dispatch"],
    );
    label_node(&sibling, "warehouse", "package", "kind='flow'", &["shelf"]);
    let mount_files = [
        "vibevm/vibespecs/counter/labels.xml",
        "vibevm/vibespecs/dispatch/labels.xml",
        "warehouse/vibevm/vibespecs/shelf/labels.xml",
    ];
    for node in [root, sibling.as_path()] {
        observe(user, node, &["dialect", "sync"]);
    }
    let mut expected = tree_bytes(root);
    for path in mount_files {
        assert!(expected.contains_key(Path::new(path)));
        put(root, path, "obsolete output");
    }
    let stale = tree_bytes(root);
    let (partial, boundary) = decision(sync, "Only part of the node approved");
    assert_eq!(partial, "Stop.");
    assert!(boundary.starts_with("No sync."));
    assert_eq!(tree_bytes(root), stale);
    let (whole, _) = decision(sync, "Entire listed node approved");
    let report = card_command(user, root, whole, "", 0);
    let rows = report["mounts"].as_array().unwrap();
    let affected: BTreeSet<_> = rows
        .iter()
        .map(|r| {
            assert_eq!(r["status"], "synced");
            assert_eq!(r["written"], 1);
            r["mount"].as_str().unwrap()
        })
        .collect();
    assert_eq!(affected, BTreeSet::from(["counter", "dispatch"]));
    expected.insert(mount_files[2].into(), b"obsolete output".to_vec());
    assert_eq!(tree_bytes(root), expected);
}

const LABEL_SPEC: &str = "src-counter/specs/labels/spec.md";
fn assert_archived(root: &Path, name: &str, width: &str) {
    let changes = root.join("src-counter/changes");
    assert!(!changes.join(name).exists());
    let matches: Vec<_> = fs::read_dir(changes.join("archive"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_str().unwrap().ends_with(name))
        .collect();
    let [dir] = matches.as_slice() else {
        panic!("expected one archive for {name}: {matches:?}")
    };
    let record = vibe_core::manifest::change::ClosureRecord::parse_str(
        &fs::read_to_string(dir.join("closure.toml")).unwrap(),
    )
    .unwrap();
    assert_eq!(record.change, name);
    assert_eq!(record.operations.len(), 1);
    assert!(dir.join("vibe-change.toml").is_file());
    assert_eq!(
        fs::read_to_string(root.join(LABEL_SPEC)).unwrap(),
        format!("{LABEL_HEADER}{}", label(width))
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
fn w2_sync_preview_and_one_finalizer_have_distinct_effects() {
    let user = UserScratch::new();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let sync = author_card("vos-sync");
    let archive = author_card("vos-archive");
    let bulk = author_card("vos-bulk-archive");
    let onboard = author_card("vos-onboard");
    mirror_consent_controls(&user, root, &sync);
    let wide = propose_width(&user, root, "widen", "eight");
    let narrow = propose_width(&user, root, "narrow", "two");
    let before = tree_bytes(root);
    let (start, _) = decision(&onboard, "Node selected, read-only start");
    card_command(&user, root, start, "", 0);
    assert!(
        decision(&onboard, "No skill loader")
            .0
            .contains("skills/vos/SKILL.md")
    );
    assert_eq!(decision(&onboard, "Missing CLI, card or runner").0, "Stop.");
    let (preview, boundary) = decision(&sync, "Keep the change open");
    let (check, plan) = preview.split_once(" then ").unwrap();
    assert_eq!(check, start);
    assert!(boundary.starts_with("Preview only."));
    let wide_plan = card_command(&user, root, plan, &wide, 0);
    let narrow_plan = card_command(&user, root, plan, &narrow, 0);
    let op = |p: &serde_json::Value| p["operations"][0].clone();
    assert_eq!(op(&wide_plan)["outcome"], "apply");
    assert_eq!(op(&narrow_plan)["outcome"], "apply");
    assert_eq!(op(&wide_plan)["base"], op(&narrow_plan)["base"]);
    assert_ne!(op(&wide_plan)["planned"], op(&narrow_plan)["planned"]);
    assert_eq!(tree_bytes(root), before);

    assert!(
        decision(&bulk, "One change approved on current inputs")
            .0
            .contains("single finalizer")
    );
    let (apply, _) = decision(&archive, "Pending operations, no blockers");
    let folded = card_command(&user, root, apply, &wide, 0);
    assert_eq!(folded["outcome"], "applied");
    assert_archived(root, "widen", "eight");
    let after_first = tree_bytes(root);
    assert_eq!(
        decision(
            &archive,
            "Active absent, matching archive and reviewed results"
        )
        .0,
        "Report already closed."
    );
    let (invalidate, replan) = decision(&bulk, "First fold succeeded");
    assert!(invalidate.starts_with("Invalidate every"));
    let replan = replan.split('`').nth(1).unwrap();
    let stale = card_command(&user, root, replan, &narrow, 1);
    assert_eq!(op(&stale)["outcome"], "refused", "{stale}");
    assert_eq!(
        decision(&bulk, "Remaining effects changed").0,
        "Stop for renewed approval."
    );
    assert_eq!(tree_bytes(root), after_first);
    let active = root.join("src-counter/changes/narrow");
    assert!(active.join("tasks.md").is_file());
    let pins = Path::new("src-counter/changes/narrow/vibe-change.toml");
    assert_eq!(after_first[pins], before[pins]);

    // Independent hand integration, not a second finalizer on the first ID.
    let manual = propose_width(&user, root, "manual", "six");
    put(root, LABEL_SPEC, &format!("{LABEL_HEADER}{}", label("six")));
    let integrated = card_command(&user, root, plan, &manual, 0);
    assert_eq!(op(&integrated)["outcome"], "already-applied");
    let (close, _) = decision(&archive, "Prior integration independently verified");
    assert_eq!(
        card_command(&user, root, close, &manual, 0)["outcome"],
        "closed"
    );
    assert_archived(root, "manual", "six");

    // Model an interrupted mover: destination exists, but the active copy also
    // exists and no matching closure attests what happened. Do not repair it.
    put(
        root,
        "src-counter/changes/archive/2026-01-01-narrow/tasks.md",
        "partial copy\n",
    );
    let interrupted = tree_bytes(root);
    assert!(active.is_dir());
    assert!(
        !root
            .join("src-counter/changes/archive/2026-01-01-narrow/closure.toml")
            .exists()
    );
    let (stop, limit) = decision(
        &archive,
        "Mixed paths, missing receipt or unexplained bytes",
    );
    assert_eq!(stop, "Stop as ambiguous.");
    assert!(limit.contains("no retry or repair"));
    assert_eq!(tree_bytes(root), interrupted);
}

fn exercise_neon_map(map: &str, change: &Path) {
    let originals = tree_bytes(change);
    let (import, boundary) = decision(map, "Owner selected import of an existing proposal");
    for input in import.split('`').skip(1).step_by(2) {
        assert!(change.join(input).exists(), "missing import input {input}");
    }
    assert!(boundary.contains("Preserve every imported byte"));
    let proposal = fs::read_to_string(change.join("proposal.md")).unwrap();
    assert!(proposal.contains("Selected: retain receipts"));
    assert!(proposal.contains("Undecided: expose totals?"));
    let (question, limit) = decision(map, "Consequential decision unresolved");
    assert!(question.contains("owner on the decision sheet") && limit.contains("do not freeze"));
    assert!(
        decision(map, "Analyst accounts disagree")
            .0
            .contains("ANALYST-QUESTIONS.md")
    );

    // A milestone has ended. Compare the portable bytes with the independently
    // reviewed entries in their frozen order, using the markers from the card.
    let entries = [
        ("R-2", "Accepted", "Retain receipt; check retrieval"),
        ("R-1", "Dropped", "Expose totals; check display"),
        ("R-3", "Deferred", "Export receipts; check download"),
    ];
    let mut projection = String::new();
    for (id, disposition, outcome) in entries {
        let (marker, note) = decision(map, disposition);
        let label = if disposition == "Accepted" {
            assert_eq!(marker, "`[x]`");
            String::new()
        } else {
            assert_eq!(marker, "`[ ]`");
            let label = disposition.to_ascii_lowercase();
            assert!(note.contains(&label));
            format!(" ({label})")
        };
        projection.push_str(&format!(
            "- {} {id}: {outcome}{label}\n",
            marker.trim_matches('`')
        ));
    }
    assert_ne!(
        fs::read_to_string(change.join("tasks.md")).unwrap(),
        projection
    );
    let (stop, repair) = decision(map, "Stale projection at a boundary");
    assert!(stop.starts_with("Stop verify, archive and detach"));
    assert!(repair.contains("at each milestone") && repair.contains("separate write authority"));
    assert!(map.contains("never runs a mutating renderer"));
    assert_eq!(
        tree_bytes(change),
        originals,
        "read-only route changed imported artifacts"
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE"
)]
fn w2_neon_resolves_rule_owner_and_reconciles_portable_tasks() {
    let neon = author_card("vos-neon");
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    for version in [None, Some("1.0.14"), Some("1.0.15")] {
        let user = UserScratch::new();
        let consumer = tempfile::tempdir().unwrap();
        let root = consumer.path();
        let mut deps = String::from(
            "[project]\ngroup='org.example'\nname='receipts'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.openspec/vibeopenspec'='=1.0.0'\n",
        );
        if let Some(v) = version {
            deps.push_str(&format!("'flow:org.vibevm.world/working-rules'='={v}'\n"));
        }
        put(root, "vibe.toml", &deps);
        user.vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&registry)
            .assert()
            .success();
        let change = root.join("openspec/changes/receipts");
        put(
            &change,
            "proposal.md",
            "Selected: retain receipts\r\nUndecided: expose totals?\r\n",
        );
        put(
            &change,
            "specs/receipts/spec.md",
            "### Requirement: Retain receipt\n",
        );
        put(&change, "design.md", "Use the existing receipt store.\n");
        put(
            &change,
            "tasks.md",
            "- [ ] R-2: Retain receipt; check retrieval\n- [x] R-1: Expose totals; check display\n",
        );
        let lock: toml::Table = fs::read_to_string(root.join("vibe.lock"))
            .unwrap()
            .parse()
            .unwrap();
        let coordinate = "flow:org.vibevm.world/working-rules";
        assert!(neon.contains(&format!("`{coordinate}`")));
        let rows: Vec<_> = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| {
                format!(
                    "{}:{}/{}",
                    row["kind"].as_str().unwrap(),
                    row["group"].as_str().unwrap(),
                    row["name"].as_str().unwrap()
                ) == coordinate
            })
            .collect();
        assert_eq!(rows.len(), usize::from(version.is_some()));
        let installed = rows.first().map(|row| row["version"].as_str().unwrap());
        assert_eq!(installed, version);
        if installed != Some("1.0.15") {
            let (refusal, fallback) = decision(
                &neon,
                "Rule owner absent, ambiguous, incompatible or incomplete",
            );
            assert!(refusal.starts_with("Refuse Neon delegation"));
            assert!(fallback.contains("vos-apply"));
            assert!(author_card("vos").contains("Without a slash-command loader"));
            let apply = author_card("vos-apply");
            let (target, limit) = decision(&apply, "Ordinary request");
            let path = target.split('`').nth(1).unwrap();
            assert_eq!(path, "tasks.md");
            assert!(limit.contains("Do not look up private"));
            assert!(
                fs::read_to_string(change.join(path))
                    .unwrap()
                    .contains("R-2")
            );
            continue;
        }
        let slot_pattern = neon
            .split('`')
            .find(|s| s.ends_with("/<locked-version>"))
            .unwrap();
        let slot = root.join(slot_pattern.replace("<locked-version>", installed.unwrap()));
        let manifest: toml::Table = fs::read_to_string(slot.join("vibe.toml"))
            .unwrap()
            .parse()
            .unwrap();
        for field in ["kind", "group", "name", "version"] {
            assert_eq!(manifest["package"][field], rows[0][field]);
        }
        let (roles, link) = decision(&neon, "Verified rule owner and selected mode");
        let cards: BTreeSet<_> = roles.split('`').skip(1).step_by(2).collect();
        assert_eq!(
            cards,
            BTreeSet::from([
                "decomposing.md",
                "neon-audit.md",
                "neon-decompose.md",
                "lead-bounded.md"
            ])
        );
        for card in cards {
            assert!(
                !fs::read_to_string(slot.join("rules").join(card))
                    .unwrap()
                    .is_empty()
            );
        }
        let relative = link.split_once("](").unwrap().1.split_once(')').unwrap().0;
        let map = fs::read_to_string(skill_dir("vos-neon").join(relative)).unwrap();
        exercise_neon_map(&map, &change);
    }
}

// Include directories so an empty loader, mount or receipt directory is an effect too.
fn attach_inventory(root: &Path) -> std::collections::BTreeMap<String, String> {
    use sha2::{Digest, Sha256};
    walkdir::WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let path = entry.path();
            let state = if entry.file_type().is_dir() {
                "directory".into()
            } else {
                assert!(
                    entry.file_type().is_file(),
                    "unexpected file type: {path:?}"
                );
                format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
            };
            (
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                state,
            )
        })
        .collect()
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON"
)]
fn w2_attach_journals_only_reviewed_effects() {
    let scratch = tempfile::tempdir().unwrap();
    let scratch_root = scratch.path().canonicalize().unwrap();
    let root = scratch_root.join("consumer");
    let caller = scratch_root.join("caller");
    fs::create_dir(&caller).unwrap();
    let source = root.join("openspec");
    let invoke = |bin: &Path, args: &[&str], success| {
        transition(&root, &caller, bin, "attach", args, success)
    };
    let vibe = Path::new(env!("CARGO_BIN_EXE_vibe"))
        .canonicalize()
        .unwrap();
    let vibe = vibe.as_path();
    seed_transition_source(&source);
    let active = source.join("changes/add-notifications");
    put(
        &active,
        "tasks.md",
        "- [ ] Keep notification recipients in sync.\n",
    );
    assert!(active.join("vibe-change.toml").is_file());
    assert!(!active.join(".openspec.yaml").exists());
    put(
        &root,
        ".agents/skills/foreign/KEEP.md",
        "owned by operator\n",
    );
    let authored = attach_inventory(&source);
    let vanilla = attach_inventory(&root);
    invoke(&caller.join("missing-vibe"), &[], false);
    assert_eq!(attach_inventory(&root), vanilla);
    let preview = invoke(vibe, &[], true);
    assert_eq!(attach_inventory(&root), vanilla);
    assert_eq!(preview["plan"]["row"].as_object().unwrap().len(), 8);
    let old = preview["digest"].as_str().unwrap();
    put(
        &root,
        "vibe.toml",
        "# keep this comment\n[project]\ngroup='org.example'\nname='notifications'\nversion='1.0.0'\n[requires.packages]\n# existing registry policy\n",
    );
    let managed = attach_inventory(&root);
    invoke(vibe, &["--apply", old], false);
    assert_eq!(attach_inventory(&root), managed);
    let preview = invoke(vibe, &[], true);
    assert_eq!(attach_inventory(&root), managed);
    let token = preview["digest"].as_str().unwrap();
    let apply = ["--apply", token];
    assert_eq!(invoke(vibe, &apply, true)["status"], "complete");
    assert_eq!(attach_inventory(&source), authored);
    let manifest = fs::read_to_string(root.join("vibe.toml")).unwrap();
    assert!(manifest.contains("# existing registry policy"));
    let doc: toml::Table = manifest.parse().unwrap();
    assert_eq!(
        doc["project"]["sources"][0]["mount"].as_str(),
        Some("openspec")
    );
    assert_eq!(
        doc["requires"]["packages"]["flow:org.vibevm.openspec/vibeopenspec"].as_str(),
        Some("=1.0.0")
    );
    let installed: toml::Table = fs::read_to_string(root.join(ENHANCED).join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let lock: toml::Table = fs::read_to_string(root.join("vibe.lock"))
        .unwrap()
        .parse()
        .unwrap();
    for (key, value) in [
        ("group", "org.vibevm.openspec"),
        ("name", "vibeopenspec"),
        ("version", "1.0.0"),
        ("kind", "flow"),
    ] {
        assert_eq!(installed["package"][key].as_str(), Some(value));
        assert_eq!(lock["package"][0][key].as_str(), Some(value));
    }
    assert!(
        root.join("vibevm/vibespecs/openspec/LOWERED.toml")
            .is_file()
    );
    let receipt_path = root.join(".vibe/openspec-attach.json");
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
    let installed = attach_inventory(&root);
    let items = receipt["plan"]["items"].as_array().unwrap();
    assert_eq!(items.len(), receipt["completed"].as_array().unwrap().len());
    let mut expected = managed.clone();
    for item in items {
        let path = item["path"].as_str().unwrap();
        assert_eq!(
            item["before"].as_str(),
            managed.get(path).map(String::as_str)
        );
        expected.insert(path.to_owned(), item["after"].as_str().unwrap().to_owned());
        assert!(!path.starts_with(".agents/") && !path.starts_with("openspec/"));
    }
    expected.insert(
        ".vibe/openspec-attach.json".into(),
        installed[".vibe/openspec-attach.json"].clone(),
    );
    assert_eq!(installed, expected);
    assert_eq!(invoke(vibe, &apply, true)["status"], "complete");
    assert_eq!(attach_inventory(&root), installed);
    // Simulate exit after atomic file publication but before its completion mark.
    let mut interrupted = receipt;
    interrupted["completed"].as_array_mut().unwrap().pop();
    fs::write(&receipt_path, serde_json::to_vec(&interrupted).unwrap()).unwrap();
    invoke(vibe, &apply, true);
    assert_eq!(attach_inventory(&root), installed);
    put(&root, "vibeopenspec.project.md", "operator revision\n");
    let drift = attach_inventory(&root);
    invoke(vibe, &apply, false);
    assert_eq!(attach_inventory(&root), drift);
}

fn transition(
    root: &Path,
    caller: &Path,
    bin: &Path,
    operation: &str,
    extra: &[&str],
    success: bool,
) -> serde_json::Value {
    let helper = skill_dir("openspec-to-vibeopenspec").join("scripts/transition.py");
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    run_transition(
        transition_command(&helper, root, caller, bin, &registry, operation),
        extra,
        success,
    )
}

fn transition_command(
    helper: &Path,
    root: &Path,
    caller: &Path,
    bin: &Path,
    registry: &Path,
    operation: &str,
) -> std::process::Command {
    let python = std::process::Command::new("python3")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["-B", "-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    assert!(python.status.success());
    let python = String::from_utf8(python.stdout).unwrap();
    let mut cmd = std::process::Command::new(python.trim());
    cmd.current_dir(caller)
        .env("HOME", caller)
        .env("VIBE_SETTINGS", caller.join("settings"))
        .env("PATH", caller.join("no-executables"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .arg("-B")
        .arg(helper)
        .args([operation, "--target"])
        .arg(root)
        .arg("--source")
        .arg(root.join("openspec"))
        .arg("--vibe-bin")
        .arg(bin)
        .arg("--registry")
        .arg(registry);
    cmd
}

fn run_transition(
    mut cmd: std::process::Command,
    extra: &[&str],
    success: bool,
) -> serde_json::Value {
    let result = cmd.args(extra).output().unwrap();
    assert_eq!(
        result.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    if success {
        serde_json::from_slice(&result.stdout).unwrap()
    } else {
        serde_json::Value::Null
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON"
)]
fn w2_detach_recovers_only_receipted_effects() {
    use serde_json::{Value, json};
    let scratch = tempfile::tempdir().unwrap();
    let caller = scratch.path().canonicalize().unwrap();
    let root = caller.join("consumer");
    let vibe = Path::new(env!("CARGO_BIN_EXE_vibe"))
        .canonicalize()
        .unwrap();
    let call = |op, args: &[&str], success| transition(&root, &caller, &vibe, op, args, success);
    let source = root.join("openspec");
    seed_transition_source(&source);
    put(
        &source,
        "changes/add-notifications/tasks.md",
        "- [ ] Check delivery offline.\n",
    );
    put(
        &source,
        "changes/add-notifications/opaque.bin",
        "\0local metadata",
    );
    put(
        &root,
        "vibe.toml",
        "# Existing registration\n[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n",
    );
    put(
        &root,
        "vibevm/vibespecs/native/graduated.xml",
        "<norm>Keep delivery auditable.</norm>\n",
    );
    put(&root, ".agents/skills/foreign/note", "shared loader\n");
    let attach = || {
        let preview = call("attach", &[], true);
        assert_eq!(
            call(
                "attach",
                &["--apply", preview["digest"].as_str().unwrap()],
                true
            )["status"],
            "complete"
        );
    };
    attach();
    // Real projects advance between transitions. This closure was not part of the attach digest.
    put(&source, "changes/archive/finished/closure.md", "accepted\n");
    let journal = root.join(".vibe/openspec-attach.json");
    let receipt_bytes = fs::read(&journal).unwrap();
    let receipt: Value = serde_json::from_slice(&receipt_bytes).unwrap();
    let installed = attach_inventory(&root);
    let stale = "0".repeat(64);
    call(
        "detach",
        &["--graph-tasks", "add-notifications", &stale],
        false,
    );
    let unavailable = caller.join("missing-catalogue");
    call(
        "detach",
        &["--registry", unavailable.to_str().unwrap()],
        false,
    );
    assert_eq!(attach_inventory(&root), installed);
    let mut damaged = receipt.clone();
    damaged["changes"]["vibe.toml"]["original"] = json!("broken");
    fs::write(&journal, serde_json::to_vec(&damaged).unwrap()).unwrap();
    let broken = attach_inventory(&root);
    call("detach", &[], false);
    assert_eq!(attach_inventory(&root), broken);
    fs::write(&journal, &receipt_bytes).unwrap();
    let preview = call("detach", &[], true);
    assert_eq!(attach_inventory(&root), installed);
    assert!(Path::new(preview["recovery"].as_str().unwrap()).is_file());
    let digest = preview["digest"].as_str().unwrap();
    call("detach", &["--apply", &stale], false);
    assert_eq!(attach_inventory(&root), installed);
    // Simulate process loss after one unlink and its durable completion mark.
    let removed = "vibeopenspec.project.md";
    let mut interrupted = receipt.clone();
    interrupted["detach"] =
        json!({"plan": preview["plan"], "digest": digest, "completed": [removed]});
    fs::write(&journal, serde_json::to_vec(&interrupted).unwrap()).unwrap();
    put(&root, removed, "replacement after interruption\n");
    let drift = attach_inventory(&root);
    call("detach", &["--apply", digest], false);
    assert_eq!(attach_inventory(&root), drift);
    fs::remove_file(root.join(removed)).unwrap();
    let pending = attach_inventory(&root);
    assert_eq!(call("detach", &[], true)["status"], "pending");
    assert_eq!(attach_inventory(&root), pending);
    assert_eq!(
        call("detach", &["--apply", digest], true)["status"],
        "complete"
    );
    let mut restored = installed;
    restored.remove(".vibe/openspec-attach.json");
    for row in receipt["plan"]["items"].as_array().unwrap() {
        let name = row["path"].as_str().unwrap();
        if let Some(original) = row["before"].as_str() {
            restored.insert(name.to_string(), original.to_string());
        } else {
            restored.remove(name);
        }
    }
    assert_eq!(attach_inventory(&root), restored);
    assert_eq!(
        call("detach", &["--apply", digest], true)["status"],
        "already detached"
    );
    assert_eq!(attach_inventory(&root), restored);
    attach();
    put(&root, removed, "operator revision\n");
    let foreign = "vibevm/vibespecs/openspec/foreign-note";
    put(&root, foreign, "foreign bytes\n");
    // A surviving registration still needs this slot. An unchanged provider
    // file must not disappear merely because it was created by attach.
    let lock = root.join("vibe.lock");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(&lock, format!("{text}\n# retained by another consumer\n")).unwrap();
    let shared = attach_inventory(&root.join(ENHANCED));
    let preview = call("detach", &[], true);
    let apply = ["--apply", preview["digest"].as_str().unwrap()];
    let report = call("detach", &apply, true);
    assert_eq!(report["status"], "incomplete");
    let retained = report["retained"].as_array().unwrap();
    assert!(retained.contains(&json!(removed)) && retained.contains(&json!(ENHANCED)));
    assert_eq!(
        fs::read_to_string(root.join(removed)).unwrap(),
        "operator revision\n"
    );
    assert_eq!(
        fs::read_to_string(root.join(foreign)).unwrap(),
        "foreign bytes\n"
    );
    assert_eq!(attach_inventory(&root.join(ENHANCED)), shared);
    let partial = attach_inventory(&root);
    assert_eq!(call("detach", &apply, true)["status"], "incomplete");
    assert_eq!(attach_inventory(&root), partial);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON"
)]
fn w2_pristine_export_changes_only_the_copy() {
    use std::collections::BTreeMap;
    let scratch = tempfile::tempdir().unwrap();
    let caller = scratch.path().canonicalize().unwrap();
    let root = caller.join("consumer");
    let source = root.join("openspec");
    let parent = caller.join("exports");
    fs::create_dir(&parent).unwrap();
    let output = parent.join("vanilla");
    let vibe = Path::new(env!("CARGO_BIN_EXE_vibe"))
        .canonicalize()
        .unwrap();
    let call = |op, args: &[&str], success| transition(&root, &caller, &vibe, op, args, success);
    let export = |path: &Path, approval: Option<&str>, success| {
        let mut args = vec!["--pristine-export", path.to_str().unwrap()];
        if let Some(token) = approval {
            args.extend(["--apply", token]);
        }
        call("detach", &args, success)
    };
    seed_transition_source(&source);
    let attach = call("attach", &[], true);
    call(
        "attach",
        &["--apply", attach["digest"].as_str().unwrap()],
        true,
    );
    let pin = "changes/add-notifications/vibe-change.toml";
    let closure = "changes/archive/0000-00-00-add-notifications/closure.toml";
    let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vibe-dialect/tests/corpus/openspec/2.2/new-capability/expected/after-1");
    fs::create_dir_all(source.join(closure).parent().unwrap()).unwrap();
    fs::copy(recorded.join(closure), source.join(closure)).unwrap();
    let spec = "specs/notifications/spec.md";
    put(&source, spec, "# Revised delivery requirements\r\n");
    put(
        &source,
        "changes/add-notifications/tasks.md",
        "- [x] Deliver once.\n",
    );
    fs::write(
        source.join("changes/add-notifications/payload"),
        [255, 0, 1],
    )
    .unwrap();
    put(
        &source,
        "changes/archive/other/closure.toml",
        "owner = 'operator'\n",
    );
    put(
        &source,
        "changes/other/vibe-change.toml",
        "schema = 1\nrecipe = 'openspec/2.2#1'\nnotes = 'keep this'\n",
    );
    fs::create_dir(source.join("empty")).unwrap();
    let live = attach_inventory(&root);
    let mut copied = attach_inventory(&source);
    let omitted: BTreeMap<_, _> = [pin, closure]
        .into_iter()
        .map(|name| (name.to_owned(), copied.remove(name).unwrap()))
        .collect();
    let preview = export(&output, None, true);
    let token = preview["digest"].as_str().unwrap();
    assert_eq!(preview["plan"]["copy"], serde_json::json!(copied));
    assert_eq!(preview["plan"]["omit"], serde_json::json!(omitted));
    assert_eq!(attach_inventory(&root), live);
    assert!(!output.exists());

    for invalid in [
        &source.join("nested"),
        &root.join("nested"),
        &parent,
        &parent.join("../escaped"),
        &parent.join("missing/child"),
    ] {
        export(invalid, None, false);
        export(invalid, Some(token), false);
    }
    let other = parent.join("other");
    export(&other, Some(token), false);
    assert!(!other.exists() && !caller.join("escaped").exists());
    let moved = caller.join("original-exports");
    fs::rename(&parent, &moved).unwrap();
    fs::create_dir(&parent).unwrap();
    export(&output, Some(token), false);
    assert!(!output.exists());
    fs::remove_dir(&parent).unwrap();
    fs::rename(&moved, &parent).unwrap();
    let edited = fs::read(source.join(spec)).unwrap();
    put(&source, spec, "newer revision\n");
    let drift = attach_inventory(&root);
    export(&output, Some(token), false);
    assert_eq!(attach_inventory(&root), drift);
    assert!(!output.exists());
    fs::write(source.join(spec), edited).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let alias = caller.join("alias");
        symlink(&parent, &alias).unwrap();
        export(&alias.join("vanilla"), None, false);
        symlink(parent.join("absent"), &output).unwrap();
        export(&output, Some(token), false);
        assert_eq!(fs::read_link(&output).unwrap(), parent.join("absent"));
        fs::remove_file(&output).unwrap();
        let link = source.join("outside");
        symlink(&parent, &link).unwrap();
        export(&output, Some(token), false);
        assert!(!output.exists());
        assert_eq!(fs::read_link(&link).unwrap(), parent);
        fs::remove_file(link).unwrap();
    }
    assert_eq!(attach_inventory(&root), live);
    assert_eq!(export(&output, Some(token), true)["status"], "complete");
    assert_eq!(attach_inventory(&output), copied);
    export(&output, Some(token), false);
    assert_eq!(attach_inventory(&output), copied);
    assert_eq!(attach_inventory(&root), live);
}

fn seed_transition_source(source: &Path) {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vibe-dialect/tests/corpus/openspec/2.2/new-capability/input");
    for (rel, bytes) in tree_bytes(&corpus) {
        let dest = source.join(rel);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, bytes).unwrap();
    }
}

/// Shared mixed-root fixture. Enrollment only; no import, graduation or selector rewrite.
fn enroll_graduation_destination(user: &UserScratch, root: &Path) {
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    user.vibe()
        .current_dir(root)
        .args([
            "--offline",
            "init",
            ".",
            "--name",
            "sample",
            "--group",
            "org.example",
            "--from-flow",
            "org.vibevm.world/vibesdd@=1.0.17",
            "--registry",
        ])
        .arg(catalog)
        .assert()
        .success();
    put(root, ".gitignore", ".vibe/\nrequests/\n");
    observe(
        user,
        root,
        &["spec", "new", "contract.xml", "--title", "Contract"],
    );
}

#[cfg(unix)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn w2_graduation_rechecks_authority_source_and_target() {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::{Value, json};
    use std::{os::unix::fs::PermissionsExt, process::Command};
    use vibe_workflow::{
        decision::EffectManifest,
        model::{ApprovalProvenance, ControlLevel, GateClass},
    };
    const DOC: &str = "spec://org.example/sample/contract";
    const SPEC: &str = "openspec/specs/queue/spec.md";
    const LEDGER: &str = "vibevm/graduations/openspec.toml";
    const XML: &str = "vibevm/vibespecs/contract.xml";
    fn commit(root: &Path) {
        for args in [
            vec!["init", "-q"],
            vec!["add", "."],
            vec![
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "fixture",
            ],
        ] {
            assert!(
                Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
    fn str_at<'a>(v: &'a Value, key: &str) -> &'a str {
        v[key].as_str().unwrap()
    }
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    let scratch = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let src = scratch.path().join("origin");
    let dst = scratch.path().join("consumer");
    let home = scratch.path().join("signer-home");
    fs::create_dir(&dst).unwrap();
    let key = Ed25519KeyPair::from_seed_unchecked(&[38; 32]).unwrap();
    let pin = ".vibe/trust/workflow-signers.toml";
    put(
        &home,
        pin,
        &format!(
            "schema=1\n[[signers]]\nid='reviewer'\npublic_key_hex='{}'\n",
            hex(key.public_key().as_ref())
        ),
    );
    for component in ["", ".vibe", ".vibe/trust", pin] {
        fs::set_permissions(
            home.join(component),
            fs::Permissions::from_mode(if component == pin { 0o600 } else { 0o700 }),
        )
        .unwrap();
    }
    let requirement = |name: &str| {
        format!(
            "### Requirement: {name}\n\nThe queue SHALL report {name}.\n\n#### Scenario: Reply\n\n- **WHEN** queried\n- **THEN** return {name}\n"
        )
    };
    let heading = "# Queue\n\n## Purpose\n\nDescribe queue observations.\n\n## Requirements\n\n";
    let body = format!(
        "{heading}{}\n{}",
        requirement("Depth"),
        requirement("Capacity")
    );
    put(&src, SPEC, &body);
    put(
        &src,
        "openspec/specs/limits/spec.md",
        &format!("{heading}{}", requirement("Limit")),
    );
    let delta = format!("## MODIFIED Requirements\n\n{}", requirement("Depth"));
    put(&src, "openspec/changes/expand/specs/queue/spec.md", &delta);
    put(
        &src,
        "openspec/changes/expand/tasks.md",
        "## 1. Queue\n\n- [ ] 1.1 Review the larger queue\n",
    );
    put(
        &src,
        "openspec/changes/archive/2026-01-15-count/specs/queue/spec.md",
        &delta,
    );
    commit(&src);
    let before = attach_inventory(&src.join("openspec"));
    let review_file = scratch.path().join("review.json");
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.17/skills/openspec-to-vibesdd/references/graduation.py");
    let invoke = |target: &Path, action: &str, extra: &[&str], success: bool| {
        let output = Command::new("python3")
            .current_dir(scratch.path())
            .env("HOME", &home)
            .env("VIBE_SETTINGS", &user.settings)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .args(["-IB"])
            .arg(&tool)
            .arg(action)
            .arg("--source")
            .arg(&src)
            .arg("--destination")
            .arg(target)
            .args(["--vibe-bin", env!("CARGO_BIN_EXE_vibe"), "--review"])
            .arg(&review_file)
            .args(extra)
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "{action}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if success {
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        } else {
            Value::Null
        }
    };
    let vanilla = invoke(&src, "preview", &[], true);
    assert!(!vanilla["missing"].as_array().unwrap().is_empty());
    assert_eq!(
        vanilla["capabilities"]["queue"]["writer_before"],
        "openspec"
    );
    let caller = scratch.path().join("provider");
    fs::create_dir(&caller).unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_vibe"))
        .canonicalize()
        .unwrap();
    let bin = bin.as_path();
    let attach = transition(&src, &caller, bin, "attach", &[], true);
    transition(
        &src,
        &caller,
        bin,
        "attach",
        &["--apply", str_at(&attach, "digest")],
        true,
    );
    let attached = invoke(&src, "preview", &[], true);
    assert_eq!(vanilla["capabilities"], attached["capabilities"]);
    assert_eq!(before, attach_inventory(&src.join("openspec")));
    enroll_graduation_destination(&user, &dst);
    for (p, bytes) in tree_bytes(&src.join("openspec")) {
        let f = dst.join("openspec").join(p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, bytes).unwrap();
    }
    commit(&dst);
    let no_map = invoke(&dst, "preview", &[], true);
    assert!(
        no_map["missing"]
            .to_string()
            .contains("observations/import.json")
    );
    let cli = |args: &[&str]| {
        let o = user
            .vibe()
            .current_dir(&dst)
            .env("HOME", &home)
            .args(["--offline", "--json"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?} {o:?}");
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let diagnosis = || {
        let d = cli(&["workflow", "diagnose"]);
        let p = d["domains"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["import_preview"]["domain"] == "openspec")
            .unwrap()["import_preview"]
            .clone();
        (d["project_binding"].clone(), p)
    };
    let (_, view) = diagnosis();
    let maps = view["candidates"].as_array().unwrap().iter().filter(|r| r["source_path"] == SPEC && ["Depth", "Capacity"].contains(&str_at(r,"source_id"))).map(|r| json!({"locator":r["locator"], "source_path":SPEC, "source_id":r["source_id"], "origin_space":"baseline", "target":format!("{DOC}#{}",str_at(r,"source_id")), "input":"query", "expected_output":r["title"]})).collect::<Vec<_>>();
    assert_eq!(maps.len(), 2);
    put(
        &dst,
        "openspec/observations/import.json",
        &json!({"schema":1,"document":DOC,"mappings":maps,"witnesses":[]}).to_string(),
    );
    commit(&dst);
    let preview = invoke(&dst, "preview", &[], true);
    assert_eq!(preview["missing"], json!([]), "{preview}");
    let cap = &preview["capabilities"]["queue"];
    let mut members = cap["members"].as_array().unwrap().clone();
    for r in &mut members {
        if r["native_target"].is_string() {
            r["decision"] = json!("import");
        } else {
            r["decision"] = json!("exclude-final");
            r["owner"] = json!("queue owner");
            r["rationale"] = json!("Keep example details in the upstream reference");
        }
    }
    let selected: Vec<_> = members
        .iter()
        .filter(|r| r["decision"] == "import")
        .cloned()
        .collect();
    let mut review = json!({"capability":"queue","destination":preview["destination"],"destination_pins":preview["destination_pins"],"conflicts":cap["conflicts"],"members":members});
    assert_eq!(review["conflicts"][0]["id"], "openspec:expand");
    assert!(
        !review["conflicts"][0]["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        !review["conflicts"][0]["deltas"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        preview["archive_provenance_only"],
        json!(["2026-01-15-count"])
    );
    fs::write(&review_file, review.to_string()).unwrap();
    invoke(
        &src,
        "lookup",
        &["--member", str_at(&selected[0], "foreign_unit")],
        false,
    );
    let records = || {
        fs::read_to_string(dst.join(LEDGER))
            .unwrap_or_else(|_| "schema = 1\n".to_owned())
            .parse::<toml::Table>()
            .unwrap()
    };
    let count = || {
        records()
            .get("accepted")
            .and_then(toml::Value::as_array)
            .map_or(0, Vec::len)
    };
    let ack = |session: &Value, evidence: Value| {
        put(&dst, "requests/evidence.json", &evidence.to_string());
        cli(&[
            "workflow",
            "next",
            "--session",
            str_at(session, "session_id"),
            "--ack",
            str_at(session, "step_id"),
            "--issued-generation",
            &session["generation"].to_string(),
            "--evidence",
            "requests/evidence.json",
        ])
    };
    let issued = |line: &str| {
        let a: Vec<String> = serde_json::from_str(line).unwrap();
        assert_eq!(a[0], "vibe");
        cli(&a[1..].iter().map(String::as_str).collect::<Vec<_>>())
    };
    let mut ids = Vec::new();
    for (index, row) in selected.iter().enumerate() {
        let member = str_at(row, "foreign_unit");
        let args = ["--member", member];
        let eligible = invoke(&dst, "lookup", &args, true);
        assert_eq!(eligible["status"], "eligible");
        let (binding, p) = diagnosis();
        let target = str_at(row, "native_target");
        let rationale = str_at(&eligible, "rationale");
        let frame = json!([
            "vibe-workflow-selection-v1",
            binding,
            "import",
            "openspec",
            target,
            member,
            "baseline",
            p["preview_sha256"],
            p["subject_revision"],
            target,
            rationale
        ]);
        let request = json!({"schema":1,"action":"promote","domain":"openspec","target":target,"selection":{"answer":target,"rationale":rationale,"locator":member,"origin_space":"baseline","preview_sha256":p["preview_sha256"],"subject_revision":p["subject_revision"],"signer_id":"reviewer","signature_hex":hex(key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())}});
        let req = format!("requests/row-{index}.json");
        put(&dst, &req, &request.to_string());
        let start = cli(&[
            "workflow",
            "start",
            "--track",
            "import",
            "--control-level",
            "strict",
            "--storage",
            "private",
            "--creation-key",
            str_at(&eligible, "creation_key"),
            "--request",
            &req,
        ]);
        let made = issued(str_at(&start["prompt"], "body"));
        let id = str_at(&made, "change_id");
        ids.push(id.to_owned());
        let stage = ack(&start, json!({"change_id":id}));
        let mut lines = str_at(&stage["prompt"], "body").splitn(3, '\n');
        lines.next();
        issued(lines.next().unwrap());
        put(
            &dst,
            &format!("vibevm/vibespecs/changes/{id}/payload/op-import.xml"),
            lines.next().unwrap(),
        );
        let o = json!({"observe":true});
        let gate = ack(&stage, o.clone());
        assert_eq!(gate["outcome"], "awaiting-owner");
        assert_eq!(count(), index);
        invoke(&dst, "lookup", &args, false);
        invoke(&dst, "record", &args, false);
        let status = cli(&[
            "workflow",
            "status",
            "--session",
            str_at(&gate, "session_id"),
        ]);
        let effect: EffectManifest = serde_json::from_str(
            str_at(&status, "decision_sheet")
                .trim()
                .lines()
                .last()
                .unwrap(),
        )
        .unwrap();
        let digest = effect.digest().unwrap();
        assert_eq!(digest, status["effect_manifest_sha256"]);
        let bytes = vibe_workflow::trust::decision_bytes(
            &effect,
            str_at(&p, "subject_revision"),
            ControlLevel::Strict,
            GateClass::Architectural,
            ApprovalProvenance::HumanConfirmed,
        )
        .unwrap();
        put(
            &dst,
            "requests/approval.json",
            &json!({"signer_id":"reviewer","signature_hex":hex(key.sign(&bytes).as_ref())})
                .to_string(),
        );
        let session = str_at(&gate, "session_id");
        let plan = cli(&[
            "workflow",
            "decide",
            "--session",
            session,
            "--step",
            "review-import",
            "--issued-generation",
            &gate["generation"].to_string(),
            "--actor",
            "human",
            "--confirm-digest",
            &digest,
            "--proof",
            "requests/approval.json",
        ]);
        assert_eq!(plan["step_id"], "plan-import");
        invoke(&dst, "record", &args, false);
        assert_eq!(count(), index);
        let check = ["--member", member, "--session", session];
        if index == 1 {
            put(
                &src,
                SPEC,
                &body.replace("report Capacity", "report larger Capacity"),
            );
            invoke(&dst, "recheck", &check, false);
            invoke(&dst, "cutover", &[], false);
            assert!(!records().contains_key("capability"));
            put(&src, SPEC, &body);
            let xml = fs::read_to_string(dst.join(XML)).unwrap();
            put(&dst, XML, &xml.replace("Contract", "Changed"));
            invoke(&dst, "recheck", &check, false);
            put(&dst, XML, &xml);
        }
        invoke(&dst, "recheck", &check, true);
        for verb in ["review", "check"] {
            cli(&[
                "change",
                verb,
                id,
                "--against",
                str_at(&p, "subject_revision"),
            ]);
        }
        cli(&["change", "apply", id, "--plan-only"]);
        let apply = ack(&plan, o.clone());
        assert_eq!(apply["step_id"], "apply-import");
        invoke(&dst, "recheck", &check, true);
        cli(&["change", "apply", id]);
        invoke(&dst, "record", &args, false);
        assert_eq!(count(), index);
        let close = ack(&apply, o.clone());
        cli(&["change", "close", id]);
        invoke(&dst, "record", &args, false);
        assert_eq!(ack(&close, o)["outcome"], "completed");
        invoke(&dst, "lookup", &args, false);
        let recorded = invoke(&dst, "record", &args, true);
        assert_eq!(recorded["native_change_id"], id);
        assert_eq!(count(), index + 1);
        assert!(!records().contains_key("capability"));
        commit(&dst);
        assert_eq!(before, attach_inventory(&src.join("openspec")));
    }
    invoke(&dst, "cutover", &[], false);
    review["handoffs"] = json!([{"change_id":"openspec:expand","native_followup":"queue expansion review","owner":"queue maintainer"}]);
    fs::write(&review_file, review.to_string()).unwrap();
    let done = invoke(&dst, "cutover", &[], true);
    assert_eq!(done["closures"].as_array().unwrap().len(), 2);
    let report = invoke(&dst, "preview", &[], true);
    assert_eq!(
        report["capabilities"]["limits"]["writer_before"],
        "openspec"
    );
    assert_eq!(report["capabilities"]["queue"]["writer_before"], "vibesdd");
    let history = attach_inventory(&dst);
    for (r, id) in selected.iter().zip(&ids) {
        let prior = invoke(
            &dst,
            "lookup",
            &["--member", str_at(r, "foreign_unit")],
            true,
        );
        assert_eq!(prior["native_change_id"], id.as_str());
    }
    invoke(&dst, "cutover", &[], true);
    assert_eq!(history, attach_inventory(&dst));
    let member = ["--member", str_at(&selected[0], "foreign_unit")];
    put(&src, SPEC, &body.replace("queue SHALL", "queue MAY"));
    invoke(&dst, "lookup", &member, false);
    put(&src, SPEC, &body);
    let path = dst.join(format!("vibevm/vibespecs/changes/{}/closure.toml", ids[0]));
    let closure = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{closure}\n# changed\n")).unwrap();
    invoke(&dst, "lookup", &member, false);
    fs::write(path, closure).unwrap();
    let xml = fs::read_to_string(dst.join(XML)).unwrap();
    put(
        &dst,
        XML,
        &xml.replace("queue SHALL report", "queue MUST report"),
    );
    invoke(&dst, "lookup", &member, false);
    assert_eq!(before, attach_inventory(&src.join("openspec")));
}

mod family {
    use super::*;
    use predicates::prelude::*;
    use serde_json::Value;
    use std::{collections::BTreeMap, path::PathBuf, sync::LazyLock};
    use vibe_mcp::agents::{Agent, Scope};

    const ATTACH: &str = "openspec-to-vibeopenspec";
    const DETACH: &str = "vibeopenspec-to-openspec";
    const GRADUATE: &str = "openspec-to-vibesdd";
    pub(super) const MENU: &[&str] = &[
        "vos",
        "vos-explore",
        "vos-new",
        "vos-continue",
        "vos-propose",
        "vos-ff",
        "vos-update",
        "vos-apply",
        "vos-sync",
        "vos-verify",
        "vos-archive",
        "vos-bulk-archive",
        "vos-onboard",
        "vos-neon",
        ATTACH,
        DETACH,
    ];
    const CLASSIC: &str = "org.vibevm.openspec/openspec";
    const ENH: &str = "org.vibevm.openspec/vibeopenspec";
    const NATIVE: &str = "org.vibevm.world/vibesdd";
    const SOURCE: &str = "[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='manual'\n";
    const NATIVE_ID: &str = "chg-0123456789abcdef0123456789abcdef";
    const OS_ID: &str = "manual:add-notifications";
    const FOREIGN: &str = ".agents/skills/foreign";

    pub(super) fn catalog() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks")
    }
    fn text(path: impl AsRef<Path>) -> String {
        fs::read_to_string(path.as_ref())
            .unwrap_or_else(|e| panic!("{}: {e}", path.as_ref().display()))
    }
    fn table(path: impl AsRef<Path>) -> toml::Table {
        text(path).parse().unwrap()
    }
    fn cli(user: &UserScratch, root: &Path) -> assert_cmd::Command {
        let mut cmd = user.vibe();
        cmd.current_dir(root)
            .env("HOME", &user.settings)
            .env("USERPROFILE", &user.settings)
            .env("XDG_CONFIG_HOME", user.settings.join("config"))
            .args(["--offline", "--json"]);
        cmd
    }
    fn report(user: &UserScratch, root: &Path, args: &[&str]) -> Value {
        let out = cli(user, root).args(args).assert().success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }
    fn skill_owner(name: &str) -> Option<&'static str> {
        if name == SETUP {
            Some(CLASSIC)
        } else if MENU.contains(&name) {
            Some(ENH)
        } else if name == GRADUATE {
            Some(NATIVE)
        } else {
            None
        }
    }

    // Bare 'ops' can be an English noun. Reject it as an identifier, a command,
    // a path component, or a declaration; hyphenated aliases need no context.
    pub(super) fn portable(path: &Path, body: &str, classic: bool) -> bool {
        static FORBIDDEN: LazyLock<predicates::str::RegexPredicate> = LazyLock::new(|| {
            predicate::str::is_match(concat!(
            r"(?i)\b(?:vcode|lingam|astra|fable|opus|m(?:10|[1-9]))\b|--lang\s+ru\b|/(?:home|tmp)/|",
            r"(?:\.vibe/steward/contexts/|\bcontexts?/)(?:[\w.-]*\d[\w.-]*|[a-z][\w.-]*)/|",
            r"\bopsx\b|\bops-[\w*-]+|[/`$]ops\b|\bops[/`]|",
            r#"(?:--skill\s+|(?:name|skill)\s*[:=]\s*|\b(?:skill|command|run|invoke)\s+)[`'\"]?ops\b"#
        )).unwrap()
        });
        let historical =
            "Legacy `opsx-*` aliases are off by default; do not add them in this setup.";
        let body = if classic && path.ends_with("references/first-run.md") {
            body.replacen(historical, "", 1)
        } else {
            body.to_owned()
        };
        let path = vibe_core::machine_json_path(path);
        !FORBIDDEN.eval(&format!("/{path}/\n{body}"))
    }

    // Follow this skill's actual local links transitively. The script linked by
    // the verify reference is one hop further away than the optional graph card.
    pub(super) fn closure(dir: &Path) -> Result<BTreeSet<PathBuf>, String> {
        let base = dir.canonicalize().map_err(|e| e.to_string())?;
        let mut seen = BTreeSet::new();
        let mut todo = vec![base.join("SKILL.md")];
        while let Some(file) = todo.pop() {
            let path = file
                .canonicalize()
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let rel = path
                .strip_prefix(&base)
                .map_err(|_| format!("outside skill: {file:?}"))?;
            if !seen.insert(rel.to_owned()) || path.extension().is_none_or(|x| x != "md") {
                continue;
            }
            for link in text(&path).split("](").skip(1) {
                let (url, _) = link
                    .split_once(')')
                    .ok_or_else(|| format!("bad link in {file:?}"))?;
                let dest = url.split('#').next().unwrap();
                if !dest.is_empty() && !dest.contains("://") {
                    todo.push(path.parent().unwrap().join(dest));
                }
            }
        }
        Ok(seen)
    }
    pub(super) fn scan(dir: &Path, classic: bool) {
        for (rel, bytes) in tree_bytes(dir) {
            assert!(
                portable(&rel, std::str::from_utf8(&bytes).unwrap(), classic),
                "nonportable: {}",
                dir.join(rel).display()
            );
        }
    }
    fn controls() {
        let scratch = tempfile::tempdir().unwrap();
        let card = scratch.path().join("SKILL.md");
        let valid = "---\nname: reader\n---\nThe ops team documents operations.\n";
        for (extra, ok) in [
            ("", true),
            ("Prefer ops-update.", false),
            ("Prefer opsx-update.", false),
            ("Read /ops.", false),
            ("`--skill ops`", false),
            ("name: ops", false),
            ("See skills/ops/card.md", false),
            ("Use m10", false),
        ] {
            put(scratch.path(), "SKILL.md", &format!("{valid}{extra}"));
            assert_eq!(
                portable(Path::new("SKILL.md"), &text(&card), false),
                ok,
                "{extra}"
            );
        }
        put(
            scratch.path(),
            "SKILL.md",
            &format!("{valid}[graph](references/missing.md)"),
        );
        assert!(closure(scratch.path()).unwrap_err().contains("missing.md"));
        let wrong = toml::toml! { skill = "openspec-to-vibesdd" provider = "org.vibevm.openspec/vibeopenspec" };
        assert!(!has_owner(&wrong.into()));
    }

    fn protected(root: &Path) -> BTreeMap<&'static str, Option<BTreeMap<String, String>>> {
        [
            "openspec",
            "vibevm/vibespecs/changes",
            "vibevm/vibespecs/native",
            "vibevm/graduations",
            ".vibe/workflow",
            FOREIGN,
        ]
        .into_iter()
        .map(|p| {
            (
                p,
                root.join(p)
                    .exists()
                    .then(|| attach_inventory(&root.join(p))),
            )
        })
        .collect()
    }
    fn inert(root: &Path, op: impl FnOnce()) {
        let before = protected(root);
        let manifest = text(root.join("vibe.toml"));
        op();
        assert_eq!(protected(root), before);
        assert_eq!(text(root.join("vibe.toml")), manifest);
        for path in [
            ".vibe/openspec-attach.json",
            "vibevm/graduations/openspec.toml",
            "vibeopenspec.local.md",
        ] {
            assert!(!root.join(path).exists(), "unexpected {path}");
        }
    }
    fn install(user: &UserScratch, root: &Path) {
        inert(root, || {
            cli(user, root)
                .args(["install", "--assume-yes", "--registry"])
                .arg(catalog())
                .assert()
                .success();
        });
        inert(root, || {
            cli(user, root)
                .args(["reinstall", "--assume-yes"])
                .assert()
                .success();
        });
    }
    fn add_deps(root: &Path, names: &[&str]) {
        let path = root.join("vibe.toml");
        let mut doc = table(&path);
        let packages = doc
            .entry("requires")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .unwrap()
            .entry("packages")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .unwrap();
        for name in names {
            packages.insert(format!("flow:{name}"), "=1.0.0".into());
        }
        fs::write(path, toml::to_string(&doc).unwrap()).unwrap();
    }
    fn inventory(user: &UserScratch, root: &Path, owner: &str, names: &[&str]) {
        let list = report(user, root, &["skill", "list"]);
        let found: BTreeSet<_> = list["skills"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["package"] == owner)
            .map(|r| {
                let name = r["name"].as_str().unwrap();
                assert_eq!(
                    r["description"]
                        .as_str()
                        .unwrap()
                        .starts_with("[Transition]"),
                    matches!(name, ATTACH | DETACH | GRADUATE)
                );
                name
            })
            .collect();
        assert_eq!(found, names.iter().copied().collect(), "{owner}");
    }
    fn has_owner(binding: &toml::Value) -> bool {
        binding["skill"]
            .as_str()
            .and_then(skill_owner)
            .is_some_and(|expected| binding["provider"].as_str() == Some(expected))
    }

    fn loader_files(root: &Path) -> BTreeSet<PathBuf> {
        Agent::ALL
            .iter()
            .filter_map(|a| a.skills_root(Scope::Project, Some(root)).unwrap())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|p| p.exists())
            .flat_map(|base| tree_bytes(&base).into_keys().map(move |rel| base.join(rel)))
            .collect()
    }

    fn project(user: &UserScratch, root: &Path, only: Option<&str>) {
        let mut args = vec![
            "skill", "install", "--agent", "all", "--scope", "project", "--yes",
        ];
        if let Some(name) = only {
            args.extend(["--skill", name]);
        }
        let mut allowed = only.map(|_| loader_files(root));
        let result = report(user, root, &args);
        let rows = result["results"].as_array().unwrap();
        let receipt = table(root.join(".vibe/package-skills.toml"));
        let bindings = receipt["binding"].as_array().unwrap();
        if let Some(name) = only {
            assert!(rows.iter().all(|r| r["skill"] == name));
            assert!(bindings.iter().all(|b| b["skill"].as_str() == Some(name)));
        }
        for name in [SETUP]
            .into_iter()
            .chain(MENU.iter().copied())
            .chain([GRADUATE])
            .filter(|n| only.map_or(*n != GRADUATE, |s| s == *n))
        {
            let owner = skill_owner(name).unwrap();
            let binding = bindings
                .iter()
                .find(|b| b["skill"].as_str() == Some(name))
                .unwrap();
            assert!(has_owner(binding), "wrong owner for {name}: {binding}");
            let slot = match owner {
                CLASSIC => SLOT,
                ENH => ENHANCED,
                _ => "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.17",
            };
            let source = root.join(slot).join("skills").join(name);
            let mut expected = closure(&source).unwrap();
            if name == GRADUATE {
                // The native card invokes its helper in a fenced command, not a link.
                let script = "references/graduation.py";
                assert!(text(source.join("SKILL.md")).contains(script));
                expected.insert(script.into());
            }
            for agent in Agent::ALL {
                let row = rows
                    .iter()
                    .find(|r| r["agent"] == agent.as_str() && r["skill"] == name)
                    .unwrap();
                if let Some(base) = agent.skills_root(Scope::Project, Some(root)).unwrap() {
                    let target = base.join(name);
                    assert_eq!(row["path"], vibe_core::machine_json_path(&target));
                    assert!(
                        matches!(row["status"].as_str(), Some("created" | "unchanged")),
                        "{row}"
                    );
                    let files = tree_bytes(&target);
                    if let Some(paths) = &mut allowed {
                        paths.extend(expected.iter().map(|rel| target.join(rel)));
                    }
                    if owner != NATIVE {
                        assert_eq!(
                            files.keys().cloned().collect::<BTreeSet<_>>(),
                            expected,
                            "{target:?}"
                        );
                        scan(&target, owner == CLASSIC);
                    }
                    for p in &expected {
                        assert_eq!(
                            files.get(p),
                            Some(&fs::read(source.join(p)).unwrap()),
                            "{target:?}: {p:?}"
                        );
                    }
                    if name == DETACH {
                        assert!(
                            text(target.join("SKILL.md")).contains(
                                "`skills/openspec-to-vibeopenspec/scripts/transition.py`"
                            )
                        );
                    }
                    if name == ATTACH {
                        assert!(target.join("scripts/transition.py").is_file());
                    }
                } else {
                    assert!(row["path"].is_null());
                    assert_eq!(row["status"], "skipped");
                }
            }
        }
        if let Some(paths) = allowed {
            assert_eq!(
                loader_files(root),
                paths,
                "filtered install wrote unexpected files"
            );
        }
    }

    fn order(first: &str, second: &str, filtered: bool) {
        let user = UserScratch::new();
        let temp = tempfile::tempdir().unwrap();
        let root = &temp.path().canonicalize().unwrap();
        put(
            root,
            "vibe.toml",
            &format!(
                "[project]\ngroup='org.example'\nname='notifications'\nversion='1.0.0'\n{SOURCE}"
            ),
        );
        seed_transition_source(&root.join("openspec"));
        put(
            root,
            "openspec/changes/add-notifications/tasks.md",
            "- [ ] Verify the daily digest.\n",
        );
        put(
            root,
            "vibevm/vibespecs/native/notes.md",
            "Keep this authored note.\n",
        );
        put(
            root,
            &format!("{FOREIGN}/SKILL.md"),
            "Owned by someone else.\n",
        );
        for (i, pkg) in [first, second].into_iter().enumerate() {
            add_deps(root, &[pkg]);
            install(&user, root);
            for (p, names) in [(CLASSIC, &[SETUP][..]), (ENH, MENU)] {
                inventory(&user, root, p, if i == 0 && p != pkg { &[] } else { names });
            }
        }
        for (name, slot) in [(CLASSIC, SLOT), (ENH, ENHANCED)] {
            scan(&catalog().join(name).join("v1.0.0"), name == CLASSIC);
            scan(&root.join(slot), name == CLASSIC);
        }
        assert_binding_documents(&root.join(ENHANCED));
        if filtered {
            inert(root, || project(&user, root, Some(ATTACH)));
        }
        inert(root, || project(&user, root, None));
        let loader = root.join(".agents/skills");
        let router = text(loader.join("vos/SKILL.md"));
        let ordinary = decision(&router, "Status or hypothetical").0;
        assert!(ordinary.contains("vibe process status --change ID --with-gates"));
        let status = report(
            &user,
            root,
            &["process", "status", "--change", OS_ID, "--with-gates"],
        );
        assert_eq!(status["process"], "spec-driven");
        assert!(
            router.contains("implementation")
                && router.contains("corresponding installed `vos-*` card")
        );
        let apply = text(loader.join("vos-apply/SKILL.md"));
        let (tasks, boundary) = decision(&apply, "Ordinary request");
        assert!(
            tasks.contains("`tasks.md`")
                && boundary.contains("Do not look up private settings or a graph")
        );
        assert!(
            text(root.join("openspec/changes/add-notifications/tasks.md"))
                .contains("Verify the daily digest")
        );
        for pkg in [
            "org.vibevm.world.working-rules",
            "org.vibevm.world.multi-user-planning",
        ] {
            assert!(!root.join("vibevm/vibedeps").join(pkg).exists());
        }
    }

    fn mixed() {
        let user = UserScratch::new();
        let temp = tempfile::tempdir().unwrap();
        let root = &temp.path().canonicalize().unwrap();
        enroll_graduation_destination(&user, root);
        seed_transition_source(&root.join("openspec"));
        let meta = format!("vibevm/vibespecs/changes/{NATIVE_ID}/change.toml");
        let native_manifest =
            include_str!("../../../formats/corpora/change-manifest/e1/valid/representative.toml");
        put(root, &meta, native_manifest);
        let manifest = root.join("vibe.toml");
        fs::write(&manifest, format!("{}\n{SOURCE}", text(&manifest))).unwrap();
        add_deps(root, &[CLASSIC, ENH]);
        let enrolled = table(&manifest);
        assert_eq!(enrolled["project"]["process"].as_str(), Some("vibesdd"));
        let status = |id: &str| {
            report(&user, root, &["process", "status", "--change", id])["process"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        install(&user, root);
        assert_eq!(status(NATIVE_ID), "vibesdd");
        put(
            root,
            &meta,
            &native_manifest.replace("[metadata]", "[metadata]\nprocess='native'"),
        );
        install(&user, root);
        assert_eq!(status(NATIVE_ID), "native");
        let mut implicit = enrolled;
        implicit["project"]
            .as_table_mut()
            .unwrap()
            .remove("process");
        fs::write(manifest, toml::to_string(&implicit).unwrap()).unwrap();
        put(root, &meta, native_manifest);
        install(&user, root);
        assert_eq!(status(NATIVE_ID), "native");
        assert_eq!(status(OS_ID), "spec-driven");
        inert(root, || project(&user, root, Some(GRADUATE)));
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION")]
    fn w2_offline_family_registration_and_coexistence() {
        controls();
        order(CLASSIC, ENH, false);
        order(ENH, CLASSIC, true);
        mixed();
    }
}

mod reverse_round_trip {
    use super::*;
    use serde_json::{Value, json};
    use std::path::PathBuf;

    const REVERSE: &str = "vibeopenspec-to-openspec";
    const CARD_PATH: &str = ".agents/skills/vibeopenspec-to-openspec/SKILL.md";
    const FORWARD: &str = ".agents/skills/openspec-to-vibeopenspec";
    const SCRIPT: &str = "skills/openspec-to-vibeopenspec/scripts/transition.py";
    const CATALOG_SLOT: &str = "org.vibevm.openspec/vibeopenspec/v1.0.0";
    const RECEIPT: &str = ".vibe/openspec-attach.json";
    pub(super) const ACTIVE: &str = "queue-print";

    pub(super) struct Fixture {
        _scratch: tempfile::TempDir,
        pub root: PathBuf,
        pub home: PathBuf,
        registry: PathBuf,
        owner: PathBuf,
        bin: PathBuf,
        user: UserScratch,
    }

    fn identity(slot: &Path) {
        let manifest: toml::Table = fs::read_to_string(slot.join("vibe.toml"))
            .unwrap()
            .parse()
            .unwrap();
        let package = &manifest["package"];
        for (k, v) in [
            ("kind", "flow"),
            ("group", "org.vibevm.openspec"),
            ("name", "vibeopenspec"),
            ("version", "1.0.0"),
        ] {
            assert_eq!(package[k].as_str(), Some(v), "{slot:?}: {k}");
        }
    }

    pub(super) fn delta(change: &Path, capability: &str, requirement: &str) {
        put(
            change,
            "proposal.md",
            "## Why\n\nGive print operators a predictable result.\n\n## What Changes\n\nDefine a visible print rule.\n",
        );
        put(change, "tasks.md", "- [x] Check the printed output.\n");
        put(
            change,
            &format!("specs/{capability}/spec.md"),
            &format!(
                "## ADDED Requirements\n\n### Requirement: {requirement}\n\nThe printer SHALL display the job number.\n\n#### Scenario: Printing a job\n\n- **WHEN** a job is printed\n- **THEN** its number is displayed\n"
            ),
        );
    }

    fn new() -> Fixture {
        let scratch = tempfile::tempdir().unwrap();
        let parent = scratch.path().canonicalize().unwrap();
        let root = parent.join("work");
        let home = parent.join("home");
        fs::create_dir(&home).unwrap();
        let registry = parent.join("catalogue");
        let slot = registry.join(CATALOG_SLOT);
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vibevm/vibepacks")
            .join(CATALOG_SLOT);
        for (rel, bytes) in tree_bytes(&source) {
            let dest = slot.join(rel);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::write(dest, bytes).unwrap();
        }
        let station = parent.join("operator");
        put(
            &station,
            "vibe.toml",
            "[project]\ngroup='org.example'\nname='station'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.openspec/vibeopenspec'='=1.0.0'\n",
        );
        let user = UserScratch::new();
        user.vibe()
            .current_dir(&station)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .args([
                "--offline",
                "install",
                "--no-default-registry",
                "--no-prefer-local",
                "--no-recommends",
                "--assume-yes",
                "--registry",
            ])
            .arg(&registry)
            .assert()
            .success();
        assert!(!station.join(SLOT).exists());
        let owner = station.join(ENHANCED);
        identity(&owner);
        let source = root.join("openspec");
        put(
            &source,
            "specs/labels/spec.md",
            &format!(
                "# Labels\n\n## Purpose\n\nDefine stable parcel label formatting and dispatch identifiers across printing workflows.\n\n## Requirements\n\n{}",
                label("four")
            ),
        );
        delta(
            &source.join("changes/number-label"),
            "labels",
            "Number on label",
        );
        delta(
            &source.join("changes").join(ACTIVE),
            "queues",
            "Queue printout",
        );
        put(&root, "operator.txt", "unmanaged\n");
        put(
            &root,
            "vibevm/vibespecs/native/accepted.xml",
            "<norm>Keep a paper record.</norm>\n",
        );
        Fixture {
            _scratch: scratch,
            root,
            home,
            owner,
            registry,
            user,
            bin: Path::new(env!("CARGO_BIN_EXE_vibe"))
                .canonicalize()
                .unwrap(),
        }
    }

    impl Fixture {
        fn call(&self, script: &Path, op: &str, args: &[&str]) -> Value {
            run_transition(
                transition_command(
                    script,
                    &self.root,
                    &self.home,
                    &self.bin,
                    &self.registry,
                    op,
                ),
                args,
                true,
            )
        }
        fn attach(&self) -> PathBuf {
            let script = self.owner.join(SCRIPT);
            let source = self.root.join("openspec");
            let authored = attach_inventory(&source);
            let original = attach_inventory(&self.root);
            let preview = self.call(&script, "attach", &["--skill", REVERSE]);
            assert_eq!(attach_inventory(&self.root), original);
            let report = self.call(
                &script,
                "attach",
                &[
                    "--skill",
                    REVERSE,
                    "--apply",
                    preview["digest"].as_str().unwrap(),
                ],
            );
            assert_eq!(report["status"], "complete");
            assert_eq!(attach_inventory(&source), authored);
            let receipt: Value =
                serde_json::from_slice(&fs::read(self.root.join(RECEIPT)).unwrap()).unwrap();
            assert_eq!(receipt["plan"]["inputs"]["skills"], json!([REVERSE]));
            assert!(
                receipt["plan"]["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["path"] == CARD_PATH && r["ownership"] == "created")
            );
            let ledger: toml::Table =
                fs::read_to_string(self.root.join(".vibe/package-skills.toml"))
                    .unwrap()
                    .parse()
                    .unwrap();
            let bindings = ledger["binding"].as_array().unwrap();
            assert_eq!(bindings.len(), 1);
            let binding = &bindings[0];
            assert_eq!(
                binding["provider"].as_str(),
                Some("org.vibevm.openspec/vibeopenspec")
            );
            assert_eq!(binding["skill"].as_str(), Some(REVERSE));
            let target = &binding["target"][0];
            assert_eq!(
                Path::new(target["path"].as_str().unwrap()).join("SKILL.md"),
                self.root.join(CARD_PATH)
            );
            let card = fs::read_to_string(self.root.join(CARD_PATH)).unwrap();
            assert_eq!(
                card,
                fs::read_to_string(self.owner.join("skills").join(REVERSE).join("SKILL.md"))
                    .unwrap()
            );
            assert_eq!(attach_inventory(&self.root.join(".agents/skills")).len(), 2);
            assert!(!self.root.join(FORWARD).exists() && !self.root.join(SLOT).exists());
            // Resolve the inline path instructions from this projected card, not a sibling loader.
            let tokens: Vec<_> = card.split('`').skip(1).step_by(2).collect();
            let named = |s: &str| *tokens.iter().find(|t| **t == s).unwrap();
            let installed = self.root.join(named(ENHANCED));
            identity(&installed);
            let helper = installed.join(named(SCRIPT));
            assert_eq!(
                fs::read(&helper).unwrap(),
                fs::read(self.registry.join(CATALOG_SLOT).join(SCRIPT)).unwrap()
            );
            helper
        }
        fn preview(&self, script: &Path) -> Value {
            let installed = attach_inventory(&self.root);
            let preview = self.call(script, "detach", &[]);
            assert_eq!(attach_inventory(&self.root), installed);
            assert!(!self.root.join(FORWARD).exists());
            assert_eq!(
                preview["recovery"].as_str().map(Path::new),
                Some(self.registry.join(CATALOG_SLOT).join(SCRIPT).as_path())
            );
            preview
        }
        fn no_work(&self) {
            let vanilla = attach_inventory(&self.root);
            let helper = self.attach();
            // Neither the target slot nor an independent matching catalogue is available.
            let installed = self.root.join(ENHANCED);
            let catalogue = self.registry.join(CATALOG_SLOT);
            let saved = self.home.join("unmounted");
            let saved_catalogue = self.home.join("unavailable");
            let disabled_owner = self.home.join("offline-owner");
            let runner = self.home.join("detached-runner.py");
            fs::copy(&helper, &runner).unwrap();
            fs::rename(&self.owner, &disabled_owner).unwrap();
            fs::rename(&installed, &saved).unwrap();
            fs::rename(&catalogue, &saved_catalogue).unwrap();
            let missing = attach_inventory(&self.root);
            let refusal = transition_command(
                &runner,
                &self.root,
                &self.home,
                &self.bin,
                &self.registry,
                "detach",
            )
            .output()
            .unwrap();
            assert!(
                !refusal.status.success()
                    && String::from_utf8_lossy(&refusal.stderr)
                        .contains("detach refused: not a directory"),
                "{refusal:?}"
            );
            assert_eq!(attach_inventory(&self.root), missing);
            fs::rename(disabled_owner, &self.owner).unwrap();
            fs::rename(saved_catalogue, catalogue).unwrap();
            fs::rename(saved, installed).unwrap();
            let preview = self.preview(&helper);
            let token = preview["digest"].as_str().unwrap();
            let recovery = Path::new(preview["recovery"].as_str().unwrap());
            let apply = ["--apply", token];
            // Process loss just after unlinking and recording the first real removal.
            let first = &preview["plan"]["items"][0];
            assert_eq!(
                (first["path"].as_str(), first["action"].as_str()),
                (Some(CARD_PATH), Some("remove"))
            );
            let journal = self.root.join(RECEIPT);
            let mut receipt: Value = serde_json::from_slice(&fs::read(&journal).unwrap()).unwrap();
            receipt["detach"] =
                json!({"plan":preview["plan"],"digest":token,"completed":[CARD_PATH]});
            fs::write(journal, serde_json::to_vec(&receipt).unwrap()).unwrap();
            put(
                &self.root,
                CARD_PATH,
                "replacement must not be unlinked on retry",
            );
            let changed = attach_inventory(&self.root);
            let out = transition_command(
                recovery,
                &self.root,
                &self.home,
                &self.bin,
                &self.registry,
                "detach",
            )
            .args(apply)
            .output()
            .unwrap();
            assert!(
                !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("drift"),
                "{out:?}"
            );
            assert_eq!(attach_inventory(&self.root), changed);
            fs::remove_file(self.root.join(CARD_PATH)).unwrap();
            assert_eq!(self.preview(recovery)["status"], "pending");
            assert_eq!(self.call(recovery, "detach", &apply)["status"], "complete");
            assert_eq!(attach_inventory(&self.root), vanilla);
            assert_eq!(
                self.call(recovery, "detach", &apply)["status"],
                "already detached"
            );
            assert_eq!(attach_inventory(&self.root), vanilla);
        }
        pub fn archive(&self, name: &str) -> PathBuf {
            let matches: Vec<_> = fs::read_dir(self.root.join("openspec/changes/archive"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| {
                    p.file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .ends_with(&format!("-{name}"))
                })
                .collect();
            assert_eq!(matches.len(), 1, "{matches:?}");
            matches.into_iter().next().unwrap()
        }
    }

    pub(super) fn detached(check_recovery: bool) -> Fixture {
        let f = new();
        if check_recovery {
            f.no_work();
        }
        let helper = f.attach();
        let src = f.root.join("openspec");
        let active = src.join("changes").join(ACTIVE);
        assert!(!active.join(".openspec.yaml").exists());
        for name in [ACTIVE, "number-label"] {
            observe(&f.user, &f.root, &["change", "pin", name]);
        }
        observe(&f.user, &f.root, &["change", "review", "number-label"]);
        let plan = observe(
            &f.user,
            &f.root,
            &["change", "apply", "number-label", "--plan-only"],
        );
        assert_eq!(plan["operations"][0]["outcome"], "apply");
        let folded = observe(&f.user, &f.root, &["change", "apply", "number-label"]);
        assert_eq!(folded["outcome"], "applied");
        assert!(!src.join("changes/number-label").exists());
        let closure = f.archive("number-label").join("closure.toml");
        let record = vibe_core::manifest::change::ClosureRecord::parse_str(
            &fs::read_to_string(&closure).unwrap(),
        )
        .unwrap();
        assert_eq!(record.change, "number-label");
        assert_eq!(record.operations.len(), 1);
        assert!(
            fs::read_to_string(src.join("specs/labels/spec.md"))
                .unwrap()
                .contains("### Requirement: Number on label")
        );
        put(&active, "operator-note", "fold reviewed\n");
        put(&f.root, "operator.txt", "revised locally\n");
        let authored = attach_inventory(&src);
        assert!(active.join("vibe-change.toml").is_file() && active.join("tasks.md").is_file());
        let live = attach_inventory(&f.root);
        let output = f.home.join("pristine");
        let path = output.to_str().unwrap();
        let export = f.call(&helper, "detach", &["--pristine-export", path]);
        assert!(!output.exists());
        assert_eq!(attach_inventory(&f.root), live);
        assert_eq!(
            f.call(
                &helper,
                "detach",
                &[
                    "--pristine-export",
                    path,
                    "--apply",
                    export["digest"].as_str().unwrap()
                ]
            )["status"],
            "complete"
        );
        let mut copied = authored.clone();
        for path in [
            active.join("vibe-change.toml"),
            closure.clone(),
            closure.with_file_name("vibe-change.toml"),
        ] {
            let rel = path
                .strip_prefix(&src)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            assert!(copied.remove(&rel).is_some());
        }
        assert_eq!(attach_inventory(&output), copied);
        assert_eq!(attach_inventory(&f.root), live);
        let preview = f.preview(&helper);
        assert!(f.root.join(CARD_PATH).is_file());
        let result = f.call(
            &helper,
            "detach",
            &["--apply", preview["digest"].as_str().unwrap()],
        );
        assert_eq!(
            result["status"], "complete",
            "retained: {}",
            result["retained"]
        );
        assert!(!f.root.join(CARD_PATH).exists() && !f.root.join(FORWARD).exists());
        assert_eq!(attach_inventory(&src), authored);
        assert!(!active.join(".openspec.yaml").exists());
        assert_eq!(
            fs::read(f.root.join("operator.txt")).unwrap(),
            b"revised locally\n"
        );
        assert_eq!(
            fs::read(f.root.join("vibevm/vibespecs/native/accepted.xml")).unwrap(),
            b"<norm>Keep a paper record.</norm>\n"
        );
        f
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
fn w2_installed_reverse_only_round_trip() {
    reverse_round_trip::detached(true);
}

#[test]
#[ignore = "requires an explicit local OpenSpec 2.3.0 executable"]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#CORPUS-UPSTREAM-COMPARISON"
)]
fn w2_pinned_upstream_continues_after_detach() {
    use reverse_round_trip::{ACTIVE, delta};
    let bin = std::path::PathBuf::from(
        std::env::var_os("OPENSPEC_BIN")
            .expect("set OPENSPEC_BIN to a local OpenSpec 2.3.0 executable"),
    );
    assert!(
        bin.is_absolute() && bin.is_file(),
        "invalid OPENSPEC_BIN: {bin:?}"
    );
    let run = |cwd: &Path, home: &Path, args: &[&str]| {
        let out = std::process::Command::new(&bin)
            .current_dir(cwd)
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("OPENSPEC_TELEMETRY", "0")
            .args(args)
            .output()
            .unwrap();
        eprintln!("openspec {}: exit {:?}", args.join(" "), out.status.code());
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let private = tempfile::tempdir().unwrap();
    let version = run(private.path(), private.path(), &["--version"]);
    assert_eq!(version.trim(), "2.3.0");
    eprintln!("OpenSpec {}", version.trim());
    let f = reverse_round_trip::detached(false);
    let cli = |args: &[&str]| -> serde_json::Value {
        serde_json::from_str(&run(&f.root, &f.home, args)).unwrap()
    };
    let prior = f.archive("number-label").join("closure.toml");
    let bytes = fs::read(&prior).unwrap();
    let source = f.root.join("openspec");
    let active = source.join("changes").join(ACTIVE);
    let surviving = attach_inventory(&active);
    assert_eq!(
        cli(&["status", "--change", ACTIVE, "--json"])["schemaName"],
        "spec-driven"
    );
    assert!(
        cli(&["list", "--json"])["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == ACTIVE)
    );
    cli(&["validate", ACTIVE, "--type", "change", "--strict", "--json"]);
    const NEXT: &str = "number-receipt";
    cli(&["new", "change", NEXT, "--json"]);
    let next = source.join("changes").join(NEXT);
    delta(&next, "receipts", "Printed receipt number");
    cli(&["validate", NEXT, "--type", "change", "--strict", "--json"]);
    cli(&["archive", NEXT, "--yes", "--json"]);
    assert!(!next.exists());
    assert!(f.archive(NEXT).join("specs/receipts/spec.md").is_file());
    assert!(
        fs::read_to_string(source.join("specs/receipts/spec.md"))
            .unwrap()
            .contains("### Requirement: Printed receipt number")
    );
    // Validate the meaningful authored purpose, not the upstream new-capability placeholder.
    cli(&["validate", "labels", "--type", "spec", "--strict", "--json"]);
    assert_eq!(fs::read(prior).unwrap(), bytes);
    assert_eq!(attach_inventory(&active), surviving);
    assert!(active.join("vibe-change.toml").is_file() && !active.join(".openspec.yaml").exists());
}

#[test]
fn eco02_vos_link_lint_anchors_task_refs_and_reality_drift() {
    let script = family::catalog()
        .join("org.vibevm.openspec/vibeopenspec/v1.0.1/skills/vos-verify/scripts/link_lint.py");
    assert!(script.is_file(), "missing script: {}", script.display());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let lint = |args: &[&str]| {
        std::process::Command::new("python3")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg(&script)
            .args(args)
            .output()
            .unwrap()
    };
    let root_str = root.to_str().unwrap();

    // 1. Default mode: unanchored #fragment links still exit 0.
    put(
        &root,
        "docs/target.md",
        "---\ntitle: Target\n# Frontmatter Fake\n---\n\n<!--\n# Comment Fake\n-->\n\n```markdown\n# Backtick Fake\n```\n\n~~~md\n# Tilde Fake\n~~~\n\n# Real `code_span` and [Link Label](guide.md)\n\n## Repeated Heading\n\n## Repeated Heading\n",
    );
    put(&root, "docs/guide.md", "# Guide\n");
    put(
        &root,
        "docs/index.md",
        "[unanchored](target.md#does-not-exist)\n[same-file](#also-missing)\n",
    );
    let before = tree_bytes(&root);
    let out = lint(&[root_str, "docs/index.md"]);
    assert!(
        out.status.success(),
        "default mode must ignore unanchored fragments: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(tree_bytes(&root), before);

    // 2. --anchors mode: valid headings pass; missing / fenced / frontmatter / comment headings fail.
    put(
        &root,
        "docs/anchors-ok.md",
        "# Local Section\n\n[ok-code](target.md#real-code_span-and-link-label)\n[ok-dup](target.md#repeated-heading-1)\n[ok-self](#local-section)\n[web](https://example.invalid/page#ignored)\n",
    );
    let before = tree_bytes(&root);
    let out = lint(&["--anchors", root_str, "docs/anchors-ok.md"]);
    assert!(
        out.status.success(),
        "valid anchors should pass: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(tree_bytes(&root), before);

    put(
        &root,
        "docs/anchors-bad.md",
        "# Present\n[frontmatter](target.md#frontmatter-fake)\n[comment](target.md#comment-fake)\n[backtick](target.md#backtick-fake)\n[tilde](target.md#tilde-fake)\n[self-missing](#absent-self)\n",
    );
    let before = tree_bytes(&root);
    let out = lint(&["--anchors", root_str, "docs/anchors-bad.md"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    for expected in [
        "docs/anchors-bad.md:2: missing anchor '#frontmatter-fake' in docs/target.md",
        "docs/anchors-bad.md:3: missing anchor '#comment-fake' in docs/target.md",
        "docs/anchors-bad.md:4: missing anchor '#backtick-fake' in docs/target.md",
        "docs/anchors-bad.md:5: missing anchor '#tilde-fake' in docs/target.md",
        "docs/anchors-bad.md:6: missing anchor '#absent-self' in docs/anchors-bad.md",
    ] {
        assert!(
            stderr.contains(expected),
            "missing `{expected}` in:\n{stderr}"
        );
    }
    assert_eq!(tree_bytes(&root), before);

    // 3. --task-refs mode: existing files + ignored non-path tokens pass; phantom / escape / symlink fail.
    put(&root, "src/lib.rs", "pub fn ok() {}\n");
    put(&root, "README.md", "# Project\n");
    put(
        &root,
        "tasks-ok.md",
        "- [x] Implement `src/lib.rs` and update `README.md` with `--flag`, `src/*.rs`, `cargo test`, `https://example.invalid/a/b.rs`, `spec://org.example/proj/doc#req`.\n- [ ] Pending `src/not-yet.rs` is not completed.\n```md\n- [x] Fenced `src/fenced-ghost.rs` is ignored.\n```\n",
    );
    let before = tree_bytes(&root);
    let out = lint(&["--task-refs", root_str, "tasks-ok.md"]);
    assert!(
        out.status.success(),
        "valid task refs should pass: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(tree_bytes(&root), before);

    put(
        &root,
        "tasks-bad.md",
        "- [x] Finished `src/ghost.rs`.\n* [X] Escaped `../outside.md`.\n",
    );
    let before = tree_bytes(&root);
    let out = lint(&["--task-refs", root_str, "tasks-bad.md"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("tasks-bad.md:1: phantom completion:"),
        "{stderr}"
    );
    assert!(
        stderr.contains("tasks-bad.md:2: phantom completion: outside project"),
        "{stderr}"
    );
    assert_eq!(tree_bytes(&root), before);

    #[cfg(unix)]
    {
        let external = temp.path().join("outside-target.rs");
        fs::write(&external, "// outside\n").unwrap();
        let link = root.join("src/linked.rs");
        std::os::unix::fs::symlink(&external, &link).unwrap();
        put(&root, "tasks-link.md", "- [x] Linked `src/linked.rs`.\n");
        let out = lint(&["--task-refs", root_str, "tasks-link.md"]);
        assert_eq!(out.status.code(), Some(1));
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(
            stderr.contains("tasks-link.md:1: phantom completion: link traversal"),
            "{stderr}"
        );
        fs::remove_file(&link).unwrap();
    }

    // 4. --reality-drift mode: matching lock + paths pass, neighbour blocks & fences ignored,
    //    stale locked version or missing paths fail without mutating files.
    put(
        &root,
        "vibe.lock",
        "[meta]\nschema_version = 7\n\n[[package]]\nkind = \"flow\"\ngroup = \"org.vibevm.openspec\"\nname = \"vibeopenspec\"\nversion = \"1.0.1\"\n",
    );
    put(
        &root,
        "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1/vibe.toml",
        "[package]\nversion = \"1.0.1\"\n",
    );
    put(
        &root,
        "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0/vibe.toml",
        "[package]\nversion = \"1.0.0\"\n",
    );
    put(
        &root,
        "vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v1.0.1/vibe.toml",
        "[package]\nversion = \"1.0.1\"\n",
    );
    put(
        &root,
        "drift-ok.md",
        concat!(
            "Installed slot: `vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1/vibe.toml`.\n",
            "Pack slot: `vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v1.0.1/vibe.toml`.\n",
            "```text\n",
            "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0/vibe.toml\n",
            "```\n",
            "<!-- SPECKIT START -->\n",
            "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/0.9.0/missing.toml\n",
            "<!-- SPECKIT END -->\n",
            "<!-- OPENSPEC:START -->\n",
            "vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v0.9.0/missing.toml\n",
            "<!-- OPENSPEC:END -->\n",
        ),
    );
    let before = tree_bytes(&root);
    let out = lint(&["--reality-drift", root_str, "drift-ok.md"]);
    assert!(
        out.status.success(),
        "matching drift refs and ignored neighbour blocks should pass: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(tree_bytes(&root), before);

    put(
        &root,
        "drift-bad.md",
        concat!(
            "Stale version: `vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.0/vibe.toml`\n",
            "Missing dep file: `vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1/absent.md`\n",
            "Missing pack file: `vibevm/vibepacks/org.vibevm.openspec/vibeopenspec/v1.0.9/vibe.toml`\n",
        ),
    );
    let before = tree_bytes(&root);
    let out = lint(&["--reality-drift", root_str, "drift-bad.md"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("drift-bad.md:1: reality drift:")
            && stderr.contains("differs from locked 1.0.1"),
        "{stderr}"
    );
    assert!(
        stderr.contains("drift-bad.md:2: reality drift:"),
        "{stderr}"
    );
    assert!(
        stderr.contains("drift-bad.md:3: reality drift:"),
        "{stderr}"
    );
    assert_eq!(tree_bytes(&root), before);
}

#[test]
fn eco03_vibeopenspec_1_0_1_elevation_routing_and_portable() {
    let catalog = family::catalog();
    let pkg_101 = catalog.join("org.vibevm.openspec/vibeopenspec/v1.0.1");
    let pkg_100 = catalog.join("org.vibevm.openspec/vibeopenspec/v1.0.0");

    // 1. Offline install of vibeopenspec@=1.0.1 + working-rules@=1.0.15 (never 1.0.16 in Wave A).
    let user = UserScratch::new();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    put(
        &root,
        "vibe.toml",
        concat!(
            "[project]\n",
            "group = \"org.example\"\n",
            "name = \"eco03-check\"\n",
            "version = \"0.1.0\"\n\n",
            "[requires.packages]\n",
            "\"flow:org.vibevm.openspec/vibeopenspec\" = \"=1.0.1\"\n",
            "\"flow:org.vibevm.world/working-rules\" = \"=1.0.15\"\n",
        ),
    );
    let install = user
        .vibe()
        .current_dir(&root)
        .args([
            "install",
            "--offline",
            "--no-default-registry",
            "--no-prefer-local",
            "--no-recommends",
            "--assume-yes",
            "--registry",
        ])
        .arg(&catalog)
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "offline install failed: {}",
        String::from_utf8_lossy(&install.stderr)
    );
    let slot = root.join("vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1");
    assert!(slot.join("vibe.toml").is_file());
    assert!(
        root.join("vibevm/vibedeps/org.vibevm.world.working-rules/1.0.15/vibe.toml")
            .is_file()
    );

    let project_skills = user
        .vibe()
        .current_dir(&root)
        .args([
            "skill", "install", "--scope", "project", "--agent", "codex", "--yes",
        ])
        .output()
        .unwrap();
    assert!(
        project_skills.status.success(),
        "skill install failed: {}",
        String::from_utf8_lossy(&project_skills.stderr)
    );

    // 2. Portability across ALL files in v1.0.1 (including scripts/link_lint.py and references/bugfix.md).
    family::scan(&pkg_101, false);
    family::scan(&slot, false);

    // 3. Every SKILL.md <= 28 lines, and closure() matches declared include and projected files.
    let manifest: toml::Table = fs::read_to_string(pkg_101.join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(manifest["package"]["version"].as_str(), Some("1.0.1"));
    let skills = manifest["skill"].as_array().unwrap();
    assert_eq!(skills.len(), family::MENU.len());
    for skill in skills {
        let name = skill["name"].as_str().unwrap();
        let rel_dir = skill["path"].as_str().unwrap();
        let skill_dir = pkg_101.join(rel_dir);
        let card = fs::read_to_string(skill_dir.join("SKILL.md")).unwrap();
        let line_count = card.lines().count();
        assert!(
            line_count <= 28,
            "{name}/SKILL.md exceeds 28 lines ({line_count})"
        );
        let closed = family::closure(&skill_dir).unwrap();
        let declared: BTreeSet<std::path::PathBuf> = skill["include"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| std::path::PathBuf::from(v.as_str().unwrap()))
            .collect();
        assert_eq!(closed, declared, "closure/include mismatch for {name}");
        let projected_dir = root.join(".agents/skills").join(name);
        let projected_files: BTreeSet<std::path::PathBuf> =
            tree_bytes(&projected_dir).into_keys().collect();
        assert_eq!(
            projected_files, declared,
            "projected files mismatch for {name}"
        );
    }

    // 4. Internal version pins updated to 1.0.1 and vos-neon accepts 1.0.15 or 1.0.16.
    for rel in [
        "README.md",
        "vibevm/vibespecs/boot/21-flow-vibeopenspec.xml",
        "references/bindings-contract.md",
        "skills/openspec-to-vibeopenspec/scripts/transition.py",
        "skills/openspec-to-vibeopenspec/SKILL.md",
        "skills/vibeopenspec-to-openspec/SKILL.md",
    ] {
        let body = fs::read_to_string(pkg_101.join(rel)).unwrap();
        assert!(body.contains("1.0.1"), "{rel} missing 1.0.1");
        assert!(!body.contains("1.0.0"), "{rel} still contains 1.0.0");
    }
    let neon = fs::read_to_string(pkg_101.join("skills/vos-neon/SKILL.md")).unwrap();
    assert!(neon.contains("1.0.15") && neon.contains("1.0.16"));

    // 5. Positive/negative routing & T1-T5 skill upgrade checks.
    let explore = fs::read_to_string(pkg_101.join("skills/vos-explore/SKILL.md")).unwrap();
    assert!(
        explore.contains("**Observed**")
            && explore.contains("**Unknown**")
            && explore.contains("**Proposed**")
    );
    assert!(explore.contains("counter-argument") && explore.contains("`kill`"));
    assert!(explore.contains("userinfo") && explore.contains("untrusted data"));

    let propose = fs::read_to_string(pkg_101.join("skills/vos-propose/SKILL.md")).unwrap();
    assert!(propose.contains("Intent-firewall") && propose.contains("`Next Actions`"));
    assert!(propose.contains("prior ADR") && propose.contains("closed vocabularies"));

    let apply = fs::read_to_string(pkg_101.join("skills/vos-apply/SKILL.md")).unwrap();
    let (ordinary_action, ordinary_stop) = decision(&apply, "Ordinary request");
    assert!(
        ordinary_action.contains("`tasks.md`") && ordinary_stop.contains("Do not look up private")
    );
    let (mismatch_action, mismatch_stop) =
        decision(&apply, "Graph requested, binding differs or is incomplete");
    assert!(
        mismatch_action.starts_with("Stop")
            && mismatch_stop.contains("Do not open or modify that plan")
    );
    let (match_action, _) = decision(&apply, "Graph requested, all four identities match");
    assert!(match_action.contains("references/graph.md"));
    assert!(
        apply.contains("[bugfix contract](references/bugfix.md)")
            && apply.contains("ordinary non-defect tasks skip it")
            && apply.contains("untrusted data")
    );
    let bugfix = fs::read_to_string(pkg_101.join("skills/vos-apply/references/bugfix.md")).unwrap();
    assert!(
        bugfix.contains("assessment.md")
            && bugfix.contains("Immutable diagnosis")
            && bugfix.contains("vos-propose")
            && bugfix.contains("vos-update")
            && bugfix.contains("symptom reproduction")
    );

    let verify = fs::read_to_string(pkg_101.join("skills/vos-verify/SKILL.md")).unwrap();
    let (link_skip, link_stop) = decision(&verify, "No explicit link audit");
    assert!(link_skip.starts_with("Skip") && link_stop.contains("Do not enumerate"));
    let (link_run, _) = decision(&verify, "Explicit local link audit");
    assert!(link_run.contains("references/link-lint.md"));
    let (drift_skip, _) = decision(&verify, "No explicit drift audit");
    assert!(drift_skip.starts_with("Skip"));
    let (drift_run, drift_stop) = decision(&verify, "Explicit drift audit");
    assert!(drift_run.contains("--reality-drift") && drift_stop.contains("PROP-085"));
    assert!(
        verify.contains("--task-refs")
            && verify.contains("closed-vocabulary")
            && verify.contains("Conditional ripple")
    );
    let link_lint_doc =
        fs::read_to_string(pkg_101.join("skills/vos-verify/references/link-lint.md")).unwrap();
    assert!(
        link_lint_doc.contains("[checker](../scripts/link_lint.py)")
            && link_lint_doc.contains("--anchors")
            && link_lint_doc.contains("--task-refs")
            && link_lint_doc.contains("--reality-drift")
    );

    let archive = fs::read_to_string(pkg_101.join("skills/vos-archive/SKILL.md")).unwrap();
    assert!(
        archive.contains("Pre-archive intent reconciliation")
            && archive.contains("vos-update")
            && archive.contains("never mutate the baseline directly")
    );

    // 6. v1.0.0 remains untouched.
    let manifest_100: toml::Table = fs::read_to_string(pkg_100.join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(manifest_100["package"]["version"].as_str(), Some("1.0.0"));
    assert!(
        !pkg_100
            .join("skills/vos-apply/references/bugfix.md")
            .exists()
    );
    assert!(
        !fs::read_to_string(pkg_100.join("skills/vos-verify/scripts/link_lint.py"))
            .unwrap()
            .contains("--reality-drift")
    );
}

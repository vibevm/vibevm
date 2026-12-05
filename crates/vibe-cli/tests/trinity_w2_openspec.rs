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

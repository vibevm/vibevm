//! Install the classic provider in one project and follow its discovery card for another.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_test_support::UserScratch;

const SLOT: &str = "vibevm/vibedeps/org.vibevm.speckit.speckit/1.0.0";
const CARD: &str = "skills/speckit-classic-setup/SKILL.md";

#[derive(Debug, PartialEq, Eq)]
enum Node {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}

// Record directory entries too: an empty directory or dangling link is user data.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (u32, Node)> {
    let mut result = BTreeMap::new();
    let mut paths = vec![root.to_owned()];
    while let Some(path) = paths.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        #[cfg(unix)]
        let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions());
        #[cfg(not(unix))]
        let mode = u32::from(meta.permissions().readonly());
        let node = if meta.is_symlink() {
            Node::Link(fs::read_link(&path).unwrap())
        } else if meta.is_dir() {
            paths.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            Node::Dir
        } else {
            assert!(meta.is_file());
            Node::File(fs::read(&path).unwrap())
        };
        result.insert(path.strip_prefix(root).unwrap().to_owned(), (mode, node));
    }
    result
}

fn document(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn make_checkout(root: &Path) {
    for (name, bytes) in [
        ("specs/001-export/spec.md", b"# Export\r\n".as_slice()),
        (
            ".specify/feature.json",
            br#"{"feature_directory":"specs/001-export"}"#,
        ),
        (".specify/init-options.json", br#"{"integration":"codex"}"#),
        (".agents/skills/speckit-plan/SKILL.md", b"# local card"),
        (".specify/templates/spec-template.md", b"local template"),
        (".specify/presets/local/opaque", b"\x00\xff"),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::create_dir_all(root.join(".specify/extensions/empty")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing", root.join(".unresolved")).unwrap();
}

// The supplied stand-in answers only the card's version query; no upstream runtime is tested here.
fn version_fixture(bin: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = bin.join("specify");
        fs::write(
            &path,
            "#!/bin/sh\n[ \"$#:$1\" = 1:version ] || exit 2\nprintf 'CLI Version: 1.4.8\\n'\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let path = bin.join("specify.cmd");
        fs::write(
            &path,
            "@if not \"%*\"==\"version\" exit /b 2\r\n@echo CLI Version: 1.4.8\r\n",
        )
        .unwrap();
        path
    }
}

#[test]
fn w3_classic_preflight_preserves_upstream() {
    let scratch = UserScratch::new();
    let consumer = tempfile::tempdir().unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let (root, target) = (consumer.path(), checkout.path());
    make_checkout(target);
    let before = snapshot(target);
    fs::write(root.join("vibe.toml"), "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.speckit/speckit'='=1.0.0'\n").unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let install = scratch
        .vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "install classic: {} {}",
        String::from_utf8_lossy(&install.stdout),
        String::from_utf8_lossy(&install.stderr)
    );
    assert_eq!(
        snapshot(target),
        before,
        "installation touched vanilla checkout"
    );
    let lock: toml::Table = toml::from_str(&document(&root.join("vibe.lock"))).unwrap();
    let packages = lock["package"].as_array().unwrap();
    assert_eq!(packages.len(), 1);
    for (field, value) in [
        ("group", "org.vibevm.speckit"),
        ("name", "speckit"),
        ("version", "1.0.0"),
    ] {
        assert_eq!(packages[0][field].as_str(), Some(value));
    }
    let slot = root.join(SLOT);
    let manifest: toml::Table = toml::from_str(&document(&slot.join("vibe.toml"))).unwrap();
    for key in manifest.keys() {
        assert!(
            ["package", "compatibility", "boot_snippet", "skill"].contains(&key.as_str()),
            "unexpected classic capability: {key}"
        );
    }
    let skills = manifest["skill"].as_array().unwrap();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["name"].as_str(), Some("speckit-classic-setup"));
    let index: toml::Table =
        toml::from_str(&document(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
    let snippet = format!(
        "{SLOT}/{}",
        manifest["boot_snippet"]["source"].as_str().unwrap()
    );
    assert!(
        index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"].as_str() == Some(&snippet))
    );
    assert!(document(&root.join(snippet)).contains(&format!("{SLOT}/{CARD}")));
    let card = slot
        .join(skills[0]["path"].as_str().unwrap())
        .join("SKILL.md");
    assert_eq!(card, slot.join(CARD));
    let text = document(&card);
    let (_, link) = text
        .split_once("[First run](")
        .expect("first-run card link");
    let (reference, _) = link.split_once(')').unwrap();
    let guide = document(&card.parent().unwrap().join(reference));
    for term in [
        "1.4.8",
        "missing-tool",
        "pin-mismatch",
        "unknown-integration",
        "destination-conflict",
        ".specify/feature.json",
        ".specify/init-options.json",
        "specs/",
        "speckit/1.4",
        "1.4.5",
    ] {
        assert!(guide.contains(term), "first run omits {term}");
    }
    // Follow the documented probe with an absolute tool path; never search PATH or invoke init.
    let query = guide
        .split('`')
        .skip(1)
        .step_by(2)
        .find_map(|code| code.strip_prefix("<specify-executable> "))
        .expect("version probe");
    assert_eq!(query, "version");
    let probe = |exe: &Path| Command::new(exe).current_dir(root).arg(query).output();
    assert_eq!(
        probe(&root.join("absent-executable")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        snapshot(target),
        before,
        "missing-tool discovery changed checkout"
    );
    let found = probe(&version_fixture(root)).unwrap();
    assert!(found.status.success());
    assert_eq!(
        String::from_utf8(found.stdout).unwrap().trim(),
        "CLI Version: 1.4.8"
    );
    // Inspect existing upstream choices in place; do not activate the integration.
    let options: serde_json::Value =
        serde_json::from_str(&document(&target.join(".specify/init-options.json"))).unwrap();
    assert_eq!(options["integration"], "codex");
    assert!(
        target
            .join(".agents/skills/speckit-plan/SKILL.md")
            .is_file()
    );
    assert!(target.join("specs/001-export/spec.md").is_file());
    assert_eq!(
        snapshot(target),
        before,
        "pinned discovery changed checkout"
    );
}

const ENHANCED: &str = "vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.0";
const BOOT: &str = "vibevm/vibespecs/boot";

// Follow the owner#page reference found in the fragment, never a path in the registry.
fn role_page(root: &Path, lock: &toml::Table, fragment: &str, owner: &str) -> io::Result<String> {
    let text = fs::read_to_string(root.join(fragment))?;
    let link = text
        .split_once("<code>flow:")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    let (coordinate, page) = link.split_once('#').unwrap();
    assert_eq!(coordinate, owner);
    assert!(
        Path::new(page)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    );
    let (group, name) = coordinate.split_once('/').unwrap();
    let mut matching = lock["package"].as_array().unwrap().iter().filter(|p| {
        p["kind"].as_str() == Some("flow")
            && p["group"].as_str() == Some(group)
            && p["name"].as_str() == Some(name)
    });
    let version = matching.next().expect("provider missing from lock")["version"]
        .as_str()
        .unwrap();
    assert!(matching.next().is_none(), "ambiguous owner {owner}");
    fs::read_to_string(
        root.join(format!("vibevm/vibedeps/{group}.{name}/{version}"))
            .join(page),
    )
}

#[test]
fn w3_enhanced_boot_keeps_bindings_inert() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    for (wr, mup) in [(false, false), (true, false), (false, true), (true, true)] {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let roles = [
            (
                wr,
                "org.vibevm.world/working-rules",
                "1.0.15",
                "23a-working-rules.xml",
                "# Working arrangements",
            ),
            (
                mup,
                "org.vibevm.world/multi-user-planning",
                "1.0.14",
                "23b-multi-user-planning.xml",
                "# Steward parallel {#root}",
            ),
        ];
        let mut manifest = String::from(
            "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.speckit/vibespeckit'='=1.0.0'\n",
        );
        for (installed, owner, version, _, _) in roles {
            if installed {
                manifest.push_str(&format!("'flow:{owner}'='={version}'\n"));
            }
        }
        fs::write(root.join("vibe.toml"), &manifest).unwrap();
        let sentinel = format!("{BOOT}/90-user.md");
        fs::create_dir_all(root.join(BOOT)).unwrap();
        fs::write(root.join(&sentinel), "# Keep these instructions\n").unwrap();
        make_checkout(root);
        let protected = ["specs", ".specify", ".agents/skills/speckit-plan"];
        let before = protected.map(|dir| snapshot(&root.join(dir)));
        let install = user
            .vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(install.status.success(), "{install:?}");
        assert_eq!(before, protected.map(|dir| snapshot(&root.join(dir))));
        assert_eq!(
            document(&root.join("vibe.toml")),
            manifest,
            "install selected a process or altered source policy"
        );
        let lock: toml::Table = toml::from_str(&document(&root.join("vibe.lock"))).unwrap();
        assert!(!root.join(SLOT).exists(), "enhanced flow pulled classic");
        let provider: toml::Table =
            toml::from_str(&document(&root.join(ENHANCED).join("vibe.toml"))).unwrap();
        assert!(!provider.contains_key("bootstrap") && !provider.contains_key("process"));
        for binding in ["project-binding", "local-binding"] {
            assert!(
                root.join(ENHANCED)
                    .join(format!("templates/{binding}.template.md"))
                    .is_file()
            );
            for base in [root, &user.settings] {
                for entry in walkdir::WalkDir::new(base).into_iter().filter_entry(|e| {
                    ![
                        root.join("vibevm/vibedeps"),
                        root.join(".vibe/cache"),
                        user.settings.join("cache"),
                    ]
                    .contains(&e.path().to_owned())
                }) {
                    let entry = entry.unwrap();
                    assert!(
                        !entry.file_name().to_string_lossy().starts_with(binding),
                        "activated binding at {}",
                        entry.path().display()
                    );
                }
            }
        }
        let index_path = root.join(BOOT).join("INDEX.md");
        let index_bytes = document(&index_path);
        let index: toml::Table = toml::from_str(&index_bytes).unwrap();
        let paths: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap())
            .collect();
        assert!(paths.contains(&sentinel.as_str()));
        assert_eq!(
            document(&root.join(sentinel)),
            "# Keep these instructions\n"
        );
        let main = format!("{ENHANCED}/{BOOT}/23-flow-vibespeckit.xml");
        let ordinary = document(&root.join(&main));
        assert!(ordinary.contains(&format!("{ENHANCED}/README.md")));
        assert!(
            document(&root.join(ENHANCED).join("README.md"))
                .contains("references/feature-evidence-contract.md")
        );
        assert!(
            root.join(ENHANCED)
                .join("references/feature-evidence-contract.md")
                .is_file()
        );
        let mut expected = vec![main];
        for (installed, owner, _, file, heading) in roles {
            let fragment = format!("{ENHANCED}/{BOOT}/{file}");
            if installed {
                let page = role_page(root, &lock, &fragment, owner).unwrap();
                assert!(
                    page.lines().any(|line| line == heading),
                    "wrong role page for {owner}"
                );
                expected.push(fragment);
            } else {
                assert!(!ordinary.contains(owner));
                assert!(!lock["package"].as_array().unwrap().iter().any(|p| owner
                    == format!(
                        "{}/{}",
                        p["group"].as_str().unwrap(),
                        p["name"].as_str().unwrap()
                    )));
            }
        }
        assert_eq!(
            paths
                .iter()
                .filter(|p| p.starts_with(&format!("{ENHANCED}/")))
                .copied()
                .collect::<Vec<_>>(),
            expected
        );
        if wr && mup {
            // Replace only the disposable consumer's fragment, even if its file was hard-linked.
            let fragment = &expected[1];
            let path = root.join(fragment);
            let broken = document(&path)
                .replace("#rules/protocol.md</code>", "#rules/no-such-page.md</code>");
            fs::remove_file(&path).unwrap();
            fs::write(&path, broken).unwrap();
            assert_eq!(
                role_page(root, &lock, fragment, roles[0].1)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound
            );
            assert_eq!(document(&index_path), index_bytes);
        }
    }
}

// Read authored cards directly: installation and loader registration are separate gates.
fn authored_card(name: &str) -> String {
    let skills = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks/org.vibevm.speckit/vibespeckit/v1.0.0/skills");
    let card = document(&skills.join(name).join("SKILL.md"));
    let (meta, body) = card
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---\n")
        .unwrap();
    assert!(meta.lines().any(|line| line == format!("name: {name}")));
    assert!(!body.trim().is_empty());
    body.to_owned()
}

// Exercise the examples users actually see, rather than a second copy of the inputs.
fn example(card: &str) -> &str {
    card.split_once("```markdown\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}

const PICKUP: &str = "specs/pickup/spec.md";
const CHARTER: &str = ".specify/memory/constitution.md";
const PREFIX: &str = "spec://org.example/counter/desk/pickup/";

fn fixture_file(root: &Path, path: &str, body: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn pickup_report(user: &UserScratch, root: &Path, args: &[&str]) -> serde_json::Value {
    let out = user
        .vibe()
        .current_dir(root)
        .args(["--offline", "--json"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

// The CLI unit inventory is not a question or work-item inventory. Read those
// via the same public edition recipe over the authored bytes of this feature.
fn feature_change(root: &Path, feature: &str) -> vibe_dialect::LoweredChange {
    let files = ["spec.md", "tasks.md"]
        .into_iter()
        .map(|file| format!("specs/{feature}/{file}"))
        .filter(|p| root.join(p).is_file())
        .map(|p| vibe_dialect::SourceFile {
            bytes: fs::read(root.join(&p)).unwrap(),
            path: p,
        })
        .collect();
    vibe_dialect::recipe("speckit", "1.4")
        .unwrap()
        .lower(&vibe_dialect::SourceTree { files })
        .changes
        .into_iter()
        .find(|c| c.name == feature)
        .unwrap()
}

fn pickup_change(root: &Path) -> vibe_dialect::LoweredChange {
    feature_change(root, "pickup")
}

#[test]
fn w3_authoring_exposes_lowering_and_readiness_gaps() {
    let [router, constitution, specify, clarify, plan, tasks] = [
        "vsk",
        "vsk-constitution",
        "vsk-specify",
        "vsk-clarify",
        "vsk-plan",
        "vsk-tasks",
    ]
    .map(authored_card);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let user = UserScratch::new();
    let report = |args: &[&str]| pickup_report(&user, root, args);
    fixture_file(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='counter'\nversion='1.0.0'\n[[project.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='desk'\n",
    );
    let spec = example(&specify);
    fixture_file(root, PICKUP, spec);
    fixture_file(
        root,
        "specs/pickup-notes/spec.md",
        "### Functional Requirements\n- **FR-001**: Notes MUST retain the counter number.\n",
    );
    fixture_file(root, CHARTER, example(&constitution));
    fixture_file(
        root,
        ".specify/feature.json",
        r#"{"feature_directory":"specs/pickup-notes"}"#,
    );
    let before = snapshot(root);
    let listed = report(&["change", "list"]);
    let candidates: Vec<_> = listed["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "{}:{}",
                r["mount"].as_str().unwrap(),
                r["id"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(candidates, ["desk:pickup", "desk:pickup-notes"]);
    assert!(candidates.iter().all(|c| router.contains(c)));
    assert_eq!(
        snapshot(root),
        before,
        "ambiguous discovery wrote to checkout"
    );
    let status = || {
        report(&[
            "process",
            "status",
            "--change",
            "desk:pickup",
            "--with-gates",
        ])
    };
    let process = status();
    for (field, expected) in [("process", "core"), ("edition", "1.4"), ("mount", "desk")] {
        assert_eq!(process[field], expected);
        assert!(router.contains(expected));
    }
    let states = |s: &serde_json::Value| {
        s["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                format!(
                    "{} {}",
                    a["id"].as_str().unwrap(),
                    a["state"].as_str().unwrap()
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        states(&process),
        ["spec done", "plan ready", "tasks waiting"]
    );
    assert!(states(&process).iter().all(|s| router.contains(s)));
    assert_eq!(
        snapshot(root),
        before,
        "qualified discovery wrote to checkout"
    );

    let principles = || report(&["units", "--space", "baseline", "--kind", "principle"]);
    let old = "spec://org.example/counter/desk/constitution#Keep_slips_private";
    let new = "spec://org.example/counter/desk/constitution#Hide_slip_codes";
    let baseline = principles();
    assert_eq!(baseline["units"].as_array().unwrap().len(), 1);
    let principle = &baseline["units"][0];
    assert_eq!(principle["address"], old);
    assert_eq!(principle["origin"]["file"], CHARTER);
    assert_eq!(
        (
            principle["origin"]["start_line"].as_u64(),
            principle["origin"]["end_line"].as_u64()
        ),
        (Some(3), Some(4))
    );
    assert!(constitution.contains(old) && constitution.contains(new));
    assert_eq!(
        snapshot(root),
        before,
        "unapproved charter preview changed bytes"
    );

    let units = || report(&["units", "--space", "change", "--address-prefix", PREFIX]);
    let scan = units();
    let rows = scan["units"].as_array().unwrap();
    assert_eq!(rows.len(), 4, "missing, extra or sibling unit: {rows:?}");
    for (id, label, first, last) in [
        ("FR-001", "speckit:functional-requirement", 7, 7),
        ("SC-001", "speckit:success-criterion", 10, 10),
        ("US1", "speckit:user-story", 2, 5),
        ("US1-AC1", "", 5, 5),
    ] {
        let address = format!("{PREFIX}spec#{id}");
        let unit = rows.iter().find(|u| u["address"] == address).unwrap();
        assert_eq!(
            unit["origin"],
            serde_json::json!({"file":PICKUP,"dialect":"speckit","edition":"1.4","start_line":first,"end_line":last})
        );
        assert!(specify.contains(&format!("| `{address}` | {first}–{last} |")));
        if label.is_empty() {
            assert_eq!(unit["kind"], "scenario");
            assert_eq!(unit["parent"], format!("{PREFIX}spec#US1"));
        } else {
            assert_eq!(unit["label"], label);
            assert_eq!(unit["kind"], "req");
        }
        if id == "FR-001" {
            assert_eq!(unit["relations"][0]["target"], old);
            assert_eq!(unit["relations"][0]["state"], "resolved");
        }
    }
    let diagnostics = report(&["dialect", "check"]);
    assert!(
        diagnostics["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["file"] == PICKUP
                && d["code"] == "unsupported-construct"
                && d["start_line"] == 12
                && d["end_line"] == 12)
    );
    for (line, excerpt) in [(8, "NFR-001"), (11, "Critères de réussite"), (12, "SC-002")] {
        assert!(spec.lines().nth(line - 1).unwrap().contains(excerpt));
    }
    assert!(
        specify.contains("1 / 1 / 2 / 1 intended") && specify.contains("1 / 1 / 1 / 1 observed")
    );
    assert_eq!(snapshot(root), before);
    // Model the two approved amendments separately and observe the actual title-derived identity.
    let charter = example(&constitution);
    fixture_file(root, CHARTER, &charter.replace("### I.", "### II."));
    assert_eq!(principles()["units"][0]["address"], old);
    fixture_file(
        root,
        CHARTER,
        &charter
            .replace("Keep slips private", "Hide slip codes")
            .replace(
                "Never display a full slip code.",
                "Display only the final two characters.",
            ),
    );
    assert_eq!(principles()["units"][0]["address"], new);
    assert_eq!(units()["units"][0]["relations"][0]["target"], old);
    fixture_file(root, CHARTER, charter);

    let decision = "Display Scan a slip without a lookup.";
    let question = "What should an empty scan display?";
    let appended = format!("{spec}\n{}", example(&clarify));
    let integrated = appended.replace(&format!("[NEEDS CLARIFICATION: {question}]"), decision);
    use vibe_dialect::QuestionState::{Answered, Open};
    for (body, expected) in [
        (appended, vec![Open, Answered]),
        (integrated, vec![Answered]),
    ] {
        fixture_file(root, PICKUP, &body);
        let observed = pickup_change(root).questions;
        assert!(
            observed
                .iter()
                .all(|q| q.text == question && q.source == PICKUP)
        );
        assert_eq!(observed.last().unwrap().answer.as_deref(), Some(decision));
        assert_eq!(
            observed.into_iter().map(|q| q.state).collect::<Vec<_>>(),
            expected
        );
    }
    fixture_file(root, "specs/pickup/plan.md", example(&plan));
    assert_eq!(states(&status()), ["spec done", "plan done", "tasks ready"]);
    fixture_file(root, "specs/pickup/tasks.md", example(&tasks));
    assert_eq!(states(&status()), ["spec done", "plan done", "tasks done"]);
    let work = pickup_change(root).work_items;
    assert_eq!(work.len(), 2);
    for (task, (id, parallel)) in work.iter().zip([("work-t001", false), ("work-t002", true)]) {
        assert_eq!(task.id, id);
        assert_eq!(task.parallel, parallel);
        assert!(!task.checked);
        assert_eq!(task.serves.len(), 1);
        let story = &task.serves[0];
        let address = format!(
            "spec://org.example/counter/desk/{}#{}",
            story.document,
            story.id.as_ref().unwrap()
        );
        assert!(tasks.contains(&address) && rows.iter().any(|u| u["address"] == address));
    }
    // A card must give an alternative the caller can exercise, even though
    // both work items lower without dependency edges and tasks.md is 'done'.
    assert!(tasks.lines().any(|l| l.starts_with("| T002 | 0 |")
        && l.contains("No approved scanner sample")
        && l.contains("hold")));
    assert!(tasks.lines().any(|l| l.starts_with("| T001 | 0 |")
        && l.contains("recording directory available")
        && l.contains("Offer the empty-scan slice")));
}

// Replay the card, not the skill loader. The only substitution in its examples
// is the prefix computed from the selected subject; limits are test inputs.
fn analysis_commands(card: &str, prefix: &str) -> Vec<Vec<String>> {
    card.lines()
        .filter(|line| line.starts_with("vibe "))
        .map(|line| {
            vibe_doc::examples::command::parse(&line.replace("$PREFIX", prefix))
                .unwrap()
                .args
        })
        .collect()
}

fn analysis_query(
    user: &UserScratch,
    root: &Path,
    args: &[String],
    limit: bool,
) -> serde_json::Value {
    let mut cmd = user.vibe();
    cmd.current_dir(root).arg("--offline").args(args);
    if limit {
        cmd.args(["--limit", "1"]);
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn unchanged<T>(user: &UserScratch, root: &Path, analyze: impl FnOnce() -> T) -> T {
    let trees = || [snapshot(root), snapshot(user.settings.parent().unwrap())];
    let before = trees();
    let value = analyze();
    assert!(
        before == trees(),
        "analysis changed the project or isolated user tree"
    );
    value
}

const CART: &str = "spec://org.demo/shop/speckit/001-cart/";
const COUNT: &str = "spec://org.demo/shop/speckit/001-cart/spec#FR-001";
const CLEAR: &str = "spec://org.demo/shop/speckit/001-cart/spec#FR-002";
const SIBLING: &str = "spec://org.demo/shop/speckit/001-cart-v2/spec#FR-001";
const LANG: &str = "org.vibevm.ai-native/rust-ai-native-lang";

fn addresses<'a>(report: &'a serde_json::Value, rows: &str, field: &str) -> Vec<&'a str> {
    report[rows]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[field].as_str().unwrap())
        .collect()
}

// Interpret only the actual inventory and complete graph evidence. In
// particular, a marker with a dangling target is not a verified requirement.
fn trace_finding(reports: &[serde_json::Value; 3], address: &str) -> &'static str {
    let [units, graph, lacks] = reports;
    if reports.iter().any(|r| r["truncated"].as_bool().unwrap()) {
        return "truncated";
    }
    let units = addresses(units, "units", "address");
    if units.is_empty() {
        "zero-typed-units"
    } else if !units.contains(&address) {
        "missing-unit"
    } else if !addresses(graph, "results", "uri").contains(&address) {
        "missing-graph-node"
    } else if addresses(lacks, "results", "uri").contains(&address) {
        "unverified"
    } else {
        "linked"
    }
}

// This replay accepts just the one bound provider/argv the fixture supplies.
fn cart_verifier(root: &Path, langs: &serde_json::Value, runner: &Path) -> &'static str {
    let config = root.join("verify-bindings.toml");
    if !config.exists() {
        return "not-configured";
    }
    let config: toml::Table = document(&config).parse().unwrap();
    assert_eq!(config["schema"].as_integer(), Some(1));
    let bindings: Vec<_> = config["binding"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["provider"].as_str() == Some(LANG))
        .collect();
    let row = match bindings.as_slice() {
        [] => return "not-configured",
        [row] => row,
        _ => return "blocked",
    };
    if row["enabled"].as_bool() == Some(false) {
        return "skipped";
    }
    let lock: toml::Table = document(&root.join("vibe.lock")).parse().unwrap();
    let (group, name) = LANG.split_once('/').unwrap();
    let matching: Vec<_> = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["kind"].as_str() == Some("lang")
                && p["group"].as_str() == Some(group)
                && p["name"].as_str() == Some(name)
        })
        .collect();
    let [package] = matching.as_slice() else {
        return "blocked";
    };
    let version = package["version"].as_str().unwrap();
    let slot = root.join(format!("vibevm/vibedeps/{group}.{name}/{version}"));
    let installed: toml::Table = document(&slot.join("vibe.toml")).parse().unwrap();
    let descriptor: toml::Table = document(&slot.join("verify-capability.toml"))
        .parse()
        .unwrap();
    let verify = &descriptor["verify"];
    if ["kind", "group", "name", "version"]
        .into_iter()
        .all(|k| installed["package"][k] == package[k])
        && langs["packages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                p["kind"] == "lang"
                    && p["name"] == name
                    && p["version"] == version
                    && p["content_hash"] == package["content_hash"].as_str().unwrap()
            })
            .count()
            == 1
        && descriptor["schema"].as_integer() == Some(1)
        && descriptor["provider"].as_str() == Some(LANG)
        && descriptor["version"].as_str() == Some(version)
        && descriptor["marker_syntax"].as_str() == Some("specmark")
        && verify["read_only"].as_bool() == Some(true)
        && verify["working_dir"].as_str() == Some(".")
        && verify["evidence_kind"].as_str() == Some("nonzero-test-run")
        && verify["command"]
            == toml::Value::try_from([
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "{package}",
                "{test}",
            ])
            .unwrap()
        && row["target_args"] == toml::Value::try_from(["cart", "cart_count"]).unwrap()
        && runner.is_file()
    {
        "selected"
    } else {
        "blocked"
    }
}

#[test]
fn w3_analysis_distinguishes_unverified_from_unobserved() {
    let card = authored_card("vsk-analyze");
    let checklist = authored_card("vsk-checklist");
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fixture_file(
        root,
        "vibe.toml",
        &format!(
            "[project]\ngroup='org.demo'\nname='shop'\nversion='1.0.0'\n[[project.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='speckit'\n[requires.packages]\n'lang:{LANG}'='=1.0.14'\n"
        ),
    );
    fixture_file(
        root,
        "specmap.toml",
        "namespace = \"org.demo/shop\"\nscan_roots = [\"crates/*\"]\nspec_roots = [\"vibevm/vibespecs\"]\n",
    );
    let first = "### Functional Requirements\n- **FR-001**: `req r1` An empty cart MUST display a zero item count.\n";
    fixture_file(
        root,
        "specs/001-cart/spec.md",
        &format!("{first}- **FR-002**: Clear MUST remove all items.\n"),
    );
    fixture_file(root, "specs/001-cart-v2/spec.md", first);
    fixture_file(
        root,
        "specs/notes/spec.md",
        "# Notes\nNo typed claims here.\n",
    );
    fixture_file(
        root,
        "crates/x/src/cart.rs",
        "pub fn count(items: &[u8]) -> usize { items.len() }\n",
    );
    fixture_file(
        root,
        "crates/x/src/lib.rs",
        &format!(
            "mod cart;\n#[specmark::spec(verifies = \"{COUNT}\")]\n#[test]\nfn cart_count() {{ assert_eq!(cart::count(&[]), 0); }}\n"
        ),
    );
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let install = user
        .vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(install.status.success(), "{install:?}");
    pickup_report(&user, root, &["dialect", "sync"]);
    let args = analysis_commands(&card, CART);
    assert_eq!(args.len(), 6);
    let graphs = |limits: [bool; 3]| {
        std::array::from_fn(|i| analysis_query(&user, root, &args[i], limits[i]))
    };
    let decision = |reports: &[serde_json::Value; 3], addr: &str, expected: &str| {
        assert_eq!(trace_finding(reports, addr), expected);
        assert!(card.contains(&format!("`{expected}`")));
    };
    unchanged(&user, root, || {
        let all = pickup_report(&user, root, &["select", "--where", "kind:req"]);
        let all = addresses(&all, "results", "uri");
        assert!(all.contains(&COUNT) && all.contains(&SIBLING));
        let reports = graphs([false; 3]);
        assert_eq!(addresses(&reports[0], "units", "address"), [COUNT, CLEAR]);
        for r in &reports[1..] {
            assert!(
                addresses(r, "results", "uri")
                    .iter()
                    .all(|uri| uri.starts_with(CART))
            );
        }
        assert!(addresses(&reports[1], "results", "uri").contains(&CLEAR));
        assert_eq!(
            addresses(&reports[2], "results", "uri")
                .iter()
                .filter(|addr| [COUNT, CLEAR].contains(addr))
                .copied()
                .collect::<Vec<_>>(),
            [CLEAR]
        );
        decision(&reports, COUNT, "linked");
        decision(&reports, CLEAR, "unverified");
    });
    for i in [0, 1] {
        unchanged(&user, root, || {
            let mut limits = [false; 3];
            limits[i] = true;
            let reports = graphs(limits);
            assert_eq!(
                reports[i][if i == 0 { "units" } else { "results" }]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            decision(&reports, COUNT, "truncated");
        });
    }
    let mirror = root.join("vibevm/vibespecs/speckit/001-cart/spec.xml");
    let parked = root.join("hidden-mirror");
    fs::rename(&mirror, &parked).unwrap();
    unchanged(&user, root, || {
        decision(&graphs([false; 3]), COUNT, "missing-graph-node");
    });
    fs::rename(parked, mirror).unwrap();
    for feature in ["absent", "notes"] {
        unchanged(&user, root, || {
            if !root.join("specs").join(feature).is_dir() {
                assert_eq!(feature, "absent");
                assert!(card.contains("`missing-feature`"));
                return;
            }
            assert_eq!(feature, "notes");
            let prefix = format!("spec://org.demo/shop/speckit/{feature}/");
            let args = analysis_commands(&card, &prefix);
            let reports = std::array::from_fn(|i| analysis_query(&user, root, &args[i], false));
            decision(
                &reports,
                &format!("{prefix}spec#FR-001"),
                "zero-typed-units",
            );
        });
    }

    let binding = "verify-bindings.toml";
    for (enabled, available, expected) in [
        (None, true, "not-configured"),
        (Some(false), true, "skipped"),
        (Some(true), true, "selected"),
        (Some(true), false, "blocked"),
    ] {
        if let Some(enabled) = enabled {
            fixture_file(
                root,
                binding,
                &format!(
                    "schema=1\n[[binding]]\nprovider='{LANG}'\nenabled={enabled}\ntarget_args=['cart','cart_count']\n"
                ),
            );
        }
        unchanged(&user, root, || {
            let inv: Vec<_> = args[3..]
                .iter()
                .map(|a| analysis_query(&user, root, a, false))
                .collect();
            assert!(inv[0]["packages"].is_array() && inv[2]["declarations"].is_array());
            let absent = root.join("unavailable-runner");
            let runner = if available {
                Path::new(env!("CARGO"))
            } else {
                &absent
            };
            assert_eq!(cart_verifier(root, &inv[1], runner), expected);
            assert!(card.contains(&format!("`{expected}`")));
            if expected == "blocked" {
                decision(&graphs([false; 3]), COUNT, "linked");
            }
        });
    }
    // Observe the actual implementation through an independent behavioral case.
    // Compile during setup; neither analysis nor the witness writes to the subject.
    let bin = tempfile::tempdir().unwrap();
    let exe = bin
        .path()
        .join(format!("witness{}", std::env::consts::EXE_SUFFIX));
    let src = bin.path().join("cart.rs");
    fs::write(&src,format!("mod subject {{ include!({:?}); }}\n#[test] fn empty_cart() {{ let observed=subject::count(&[]); println!(\"observed={{observed}}\"); assert_eq!(observed,0); }}",root.join("crates/x/src/cart.rs"))).unwrap();
    let compiled = Command::new("rustc")
        .arg("--test")
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");
    for (case, expected_tests) in [("empty_cart", 1), ("not_a_case", 0)] {
        unchanged(&user, root, || {
            let run = Command::new(&exe)
                .current_dir(root)
                .args(["--exact", case, "--nocapture"])
                .output()
                .unwrap();
            assert!(run.status.success());
            let out = String::from_utf8(run.stdout).unwrap();
            assert!(out.contains(&format!("test result: ok. {expected_tests} passed;")));
            assert_eq!(out.lines().any(|l| l == "observed=0"), expected_tests == 1);
            if expected_tests == 0 {
                assert!(card.contains("`unwitnessed`"));
            }
        });
    }
    let plan = "specs/001-cart/plan.md";
    for existing in [false, true] {
        if existing {
            fixture_file(
                root,
                plan,
                "Exercise the empty cart and compare its displayed count with zero.",
            );
        }
        unchanged(&user, root, || {
            let source = document(&root.join("specs/001-cart/spec.md"));
            assert!(source.contains("FR-001") && source.contains("zero item count"));
            let covered = fs::read_to_string(root.join(plan))
                .is_ok_and(|text| text.contains("compare its displayed count with zero"));
            let action = if covered {
                "skip-redundant"
            } else {
                "propose-check"
            };
            let row = checklist
                .lines()
                .find(|line| line.contains(&format!("`{action}`")))
                .unwrap();
            if existing {
                assert!(row.contains("point to that evidence or check"));
            } else {
                assert!(
                    row.contains("question, source, observation needed and stopping condition")
                );
            }
        });
    }
}

// A fresh inventory joins to the same locked slot each time. This fixture has
// one approved executable and two literal arguments, never a shell command.
#[test]
fn w3_bound_slice_converges_only_approved_gaps() {
    let implement = authored_card("vsk-implement");
    let converge = authored_card("vsk-converge");
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let runner = Path::new(env!("CARGO"));
    fixture_file(
        root,
        "vibe.toml",
        &format!(
            "[project]\ngroup='org.demo'\nname='shop'\nversion='1.0.0'\n[requires.packages]\n'lang:{LANG}'='=1.0.14'\n"
        ),
    );
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let install = user
        .vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(install.status.success(), "{install:?}");
    let queries = analysis_commands(&implement, CART);
    assert_eq!(
        queries,
        [
            vec!["list", "--kind", "stack", "--json"],
            vec!["list", "--kind", "lang", "--json"],
            vec!["extensions", "--json"]
        ]
    );
    let inv: Vec<_> = queries
        .iter()
        .map(|q| analysis_query(&user, root, q, false))
        .collect();
    assert!(inv[0]["packages"].is_array() && inv[2]["declarations"].is_array());
    let configure = |provider, enabled| {
        fixture_file(
            root,
            "verify-bindings.toml",
            &format!(
                "schema=1\n[[binding]]\nprovider='{provider}'\nenabled={enabled}\ntarget_args=['cart','cart_count']\n"
            ),
        )
    };
    for (provider, enabled, exe, expected) in [
        (None, true, runner, "not-configured"),
        (
            Some("org.other/rust-ai-native-lang"),
            true,
            runner,
            "not-configured",
        ),
        (Some(LANG), false, runner, "skipped"),
        (
            Some(LANG),
            true,
            &root.join("missing-executable"),
            "blocked",
        ),
        (Some(LANG), true, runner, "selected"),
    ] {
        if let Some(p) = provider {
            configure(p, enabled);
        }
        assert_eq!(cart_verifier(root, &inv[1], exe), expected);
        assert!(implement.contains(&format!("`{expected}`")));
    }
    let binding: toml::Table = document(&root.join("verify-bindings.toml"))
        .parse()
        .unwrap();
    let targets = binding["binding"][0]["target_args"].as_array().unwrap();
    let slot = format!("vibevm/vibedeps/{}/1.0.14", LANG.replace('/', "."));
    let sidecar: toml::Table = document(&root.join(slot).join("verify-capability.toml"))
        .parse()
        .unwrap();
    let verify = &sidecar["verify"];
    let argv: Vec<_> = verify["command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| match v.as_str().unwrap() {
            "{package}" => targets[0].as_str().unwrap(),
            "{test}" => targets[1].as_str().unwrap(),
            literal => literal,
        })
        .collect();
    assert_eq!(argv[0], "cargo");
    let build = tempfile::tempdir().unwrap();
    let run = || {
        Command::new(runner)
            .current_dir(root.join(verify["working_dir"].as_str().unwrap()))
            .args(&argv[1..])
            .env("CARGO_TARGET_DIR", build.path())
            .env("CARGO_BUILD_JOBS", "4")
            .env("CARGO_NET_OFFLINE", "true")
            .output()
            .unwrap()
    };
    let setup = run();
    assert!(
        !setup.status.success() && String::from_utf8_lossy(&setup.stderr).contains("Cargo.toml")
    );
    fixture_file(
        root,
        "Cargo.toml",
        "[package]\nname='cart'\nversion='0.1.0'\nedition='2021'\n[workspace]\n",
    );
    fixture_file(
        root,
        "Cargo.lock",
        "version = 3\n[[package]]\nname='cart'\nversion='0.1.0'\n",
    );
    fixture_file(
        root,
        "src/lib.rs",
        "pub fn count(_: &[u8]) -> usize { 1 }\n",
    );
    let zero = run();
    assert!(
        zero.status.success() && String::from_utf8_lossy(&zero.stdout).contains("running 0 tests")
    );
    assert!(implement.contains("`unwitnessed`"));
    let feature = "specs/001-cart";
    fixture_file(
        root,
        &format!("{feature}/spec.md"),
        "### User Story 1 - Read the count (Priority: P1)\nRead the count before checkout.\n### Functional Requirements\n- **FR-001**: Show the number of items, including zero for an empty cart.\n",
    );
    // The oracle is independent of the subject. Only the empty input is the
    // approved implementation slice; adjacent failures remain convergence candidates.
    let witness =
        "#[test] fn cart_count() { assert_eq!(cart::count(&[]), 0, \"empty cart count\"); }\n";
    fixture_file(root, "tests/count.rs", witness);
    let old = run();
    let red = String::from_utf8_lossy(&old.stdout);
    assert!(
        !old.status.success()
            && red.contains("empty cart count")
            && red.contains("left: 1")
            && red.contains("right: 0")
            && red.contains("0 passed; 1 failed"),
        "{old:?}"
    );
    fixture_file(
        root,
        "src/lib.rs",
        "pub fn count(items: &[u8]) -> usize { usize::from(!items.is_empty()) }\n",
    );
    let green = run();
    assert!(
        green.status.success()
            && String::from_utf8_lossy(&green.stdout).contains("test cart_count ... ok")
            && String::from_utf8_lossy(&green.stdout).contains("1 passed; 0 failed"),
        "{green:?}"
    );
    // Trace is independently absent: no marker in either the source or case.
    assert!(
        ["src/lib.rs", "tests/count.rs"]
            .iter()
            .all(|p| !document(&root.join(p)).contains(COUNT))
    );
    let mut keys = Vec::new();
    for (n, input) in [(2, "two items"), (3, "three items"), (4, "four items")] {
        fixture_file(
            root,
            "tests/count.rs",
            &format!(
                "#[test] fn cart_count() {{ let seen=cart::count(&[0;{n}]); assert_eq!(seen,{n},\"input: {input} | expected: {n} | observed: {{seen}}\"); }}\n"
            ),
        );
        let evidence = run();
        assert!(!evidence.status.success());
        let stdout = String::from_utf8(evidence.stdout).unwrap();
        let mismatch = stdout
            .lines()
            .find_map(|l| l.split_once("failed: input: "))
            .unwrap()
            .1;
        assert_eq!(mismatch, format!("{input} | expected: {n} | observed: 1"));
        keys.push(format!("{COUNT} | input: {mismatch}"));
    }
    let tasks = format!("{feature}/tasks.md");
    let original = format!(
        "# Counts\r\n- [ ] T001 [US1] Test the empty count\r\n- [ ] T002 [US1] {COUNT} | input: four items | expected: 4 | check every displayed value"
    );
    fixture_file(root, &tasks, &original);
    fixture_file(
        root,
        "specs/001-cart-v2/tasks.md",
        &format!("- [ ] T003 [US1] {}\n", keys[0].replace(COUNT, SIBLING)),
    );
    let sibling = snapshot(&root.join("specs/001-cart-v2"));
    let proposed = example(&converge).trim_end();
    assert!(proposed.ends_with(&keys[0]));
    let other = proposed.replace("T003", "T004").replace(&keys[0], &keys[1]);
    let preview = || {
        let lines = document(&root.join(&tasks));
        let work = feature_change(root, "001-cart").work_items;
        keys.iter()
            .map(|key| {
                let expectation = key.split_once(" | observed:").unwrap().0;
                let entries: Vec<_> = work
                    .iter()
                    .map(|w| lines.lines().nth((w.line - 1) as usize).unwrap())
                    .collect();
                if entries.iter().any(|l| l.ends_with(key)) {
                    "duplicate"
                } else if entries
                    .iter()
                    .any(|l| l.contains(&format!("{expectation} |")))
                {
                    "covered"
                } else {
                    "new"
                }
            })
            .collect::<Vec<_>>()
    };
    let apply = |approved: &[&str]| {
        use std::io::Write;
        let classes = preview();
        for (i, line) in [proposed, other.as_str()].into_iter().enumerate() {
            if approved.contains(&line) && classes[i] == "new" {
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .open(root.join(&tasks))
                    .unwrap();
                write!(file, "\r\n{line}\r\n").unwrap();
            }
        }
    };
    unchanged(&user, root, || {
        assert_eq!(preview(), ["new", "new", "covered"]);
        apply(&[]);
    });
    apply(&[proposed]);
    assert_eq!(
        document(&root.join(&tasks)),
        format!("{original}\r\n{proposed}\r\n")
    );
    assert_eq!(snapshot(&root.join("specs/001-cart-v2")), sibling);
    let items = feature_change(root, "001-cart").work_items;
    assert_eq!(items.len(), 3);
    let added = &items[2];
    assert!(added.id == "work-t003" && !added.checked && added.serves.len() == 1);
    assert_eq!(added.serves[0].document, "001-cart/spec");
    assert_eq!(added.serves[0].id.as_deref(), Some("US1"));
    unchanged(&user, root, || {
        let again = preview();
        assert_eq!(again, ["duplicate", "new", "covered"]);
        assert!(again.iter().all(|s| converge.contains(&format!("`{s}`"))));
        apply(&[]);
    });
}

fn replay_node_sync(card: &str) {
    let cmd = card
        .split_once("```text\n")
        .unwrap()
        .1
        .split_once("\n```")
        .unwrap()
        .0;
    assert_eq!(cmd, "vibe dialect sync --path ROOT --json");
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture_file(
        root,
        "vibe.toml",
        "[project]\ngroup='org.example'\nname='market'\nversion='1.0.0'\n[workspace]\nmembers=['east','west']\n",
    );
    let run = |node: &Path| {
        let mut cli = user.vibe();
        cli.current_dir(root);
        for arg in cmd.split_ascii_whitespace().skip(1) {
            if arg == "ROOT" {
                cli.arg(node);
            } else {
                cli.arg(arg);
            }
        }
        cli.output().unwrap()
    };
    let mirror = "vibevm/vibespecs/orders";
    let generated = format!("{mirror}/pickup/spec.xml");
    for name in ["east", "west"] {
        let node = root.join(name);
        fixture_file(
            &node,
            "vibe.toml",
            &format!(
                "[package]\ngroup='org.example'\nname='{name}'\nversion='1.0.0'\nkind='flow'\n[[package.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='orders'\n"
            ),
        );
        fixture_file(
            &node,
            PICKUP,
            &format!(
                "# Feature: Pickup at {name}\n\n## Requirements\n\n- **FR-001**: Show the pickup time.\n"
            ),
        );
    }
    for name in ["east", "west"] {
        let node = root.join(name);
        let setup = run(&node);
        assert!(setup.status.success(), "{setup:?}");
        assert!(node.join(&generated).is_file());
        fixture_file(&node, "vibevm/vibedeps/opaque/keep", "dependency");
        fixture_file(&node, ".agents/skills/opaque/SKILL.md", "projection");
    }
    let selected = root.join("east");
    let expected_xml = document(&selected.join(&generated));
    for name in ["east", "west"] {
        fixture_file(&root.join(name), &generated, "stale owned bytes");
        fixture_file(
            &root.join(name),
            &format!("{mirror}/obsolete"),
            "stale entry",
        );
    }
    let outside = || {
        let mut tree = snapshot(root);
        tree.retain(|p, _| !p.starts_with(Path::new("east").join(mirror)));
        tree
    };
    let protected = outside();
    for (status, count) in [("synced", 1), ("unchanged", 0)] {
        let before = snapshot(root);
        let result = run(&selected);
        assert!(result.status.success(), "{result:?}");
        let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            json["mounts"],
            serde_json::json!([{"mount":"orders", "status":status,"written":count,"removed":count}])
        );
        assert_eq!(document(&selected.join(&generated)), expected_xml);
        assert!(!selected.join(mirror).join("obsolete").exists());
        assert_eq!(outside(), protected);
        if count == 0 {
            assert_eq!(snapshot(root), before);
        }
    }
    let unowned = tempfile::tempdir().unwrap();
    fixture_file(
        unowned.path(),
        "vibe.toml",
        &document(&selected.join("vibe.toml")),
    );
    fixture_file(unowned.path(), PICKUP, &document(&selected.join(PICKUP)));
    fs::create_dir_all(unowned.path().join(mirror)).unwrap();
    let before = snapshot(unowned.path());
    let refusal = run(unowned.path());
    assert!(!refusal.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&refusal.stdout),
            String::from_utf8_lossy(&refusal.stderr)
        )
        .contains("LOWERED.toml")
    );
    assert_eq!(snapshot(unowned.path()), before);
}

fn neon_row<'a>(card: &'a str, label: &str) -> &'a str {
    card.lines()
        .filter_map(|line| line.strip_prefix("| ")?.split_once(" | "))
        .find(|(key, _)| *key == label)
        .unwrap_or_else(|| panic!("missing route: {label}"))
        .1
        .strip_suffix(" |")
        .unwrap()
        .trim_matches('`')
}

// Resolve the card's owner coordinates through the consumer, not the source registry.
fn neon_slot(card: &str, root: &Path, lock: &toml::Table, owner: &str) -> Option<PathBuf> {
    let coord = card
        .split('`')
        .find(|s| *s == format!("flow:org.vibevm.world/{owner}"))?;
    let (group, name) = coord.strip_prefix("flow:")?.split_once('/')?;
    let mut rows = lock.get("package")?.as_array()?.iter().filter(|r| {
        r["kind"].as_str() == Some("flow")
            && r["group"].as_str() == Some(group)
            && r["name"].as_str() == Some(name)
    });
    let row = rows.next()?;
    assert!(rows.next().is_none());
    let slot = root.join(format!(
        "vibevm/vibedeps/{group}.{name}/{}",
        row["version"].as_str()?
    ));
    let manifest: toml::Table = document(&slot.join("vibe.toml")).parse().unwrap();
    for key in ["kind", "group", "name", "version"] {
        assert_eq!(manifest["package"][key], row[key]);
    }
    Some(slot)
}

fn replay_coordinator(card: &str, planning: &Path, user: &UserScratch, root: &Path) {
    use sha2::{Digest, Sha256};
    let page = card
        .split('`')
        .find(|s| s.ends_with("/steward-parallel/SKILL.md"))
        .unwrap();
    let entry = planning.join(page);
    assert!(document(&entry).contains("# Steward parallel"));
    let script = entry.parent().unwrap().join("scripts/parallel_frontier.py");
    let plan = "schema=1\nplan_id='counter'\nrevision=7\nroot_node='root'\ncurrent_node='pickup'\nmandate=[]\n";
    let mut plan = plan.to_owned();
    for (id, parent, kind) in [("root", "", "campaign"), ("pickup", "root", "atom")] {
        plan.push_str(&format!("[[node]]\nid='{id}'\nparent='{parent}'\nkind='{kind}'\nstate='planned'\ntitle='private title sentinel'\norder=1\nmandates=[]\nacceptance=['test']\nevidence=[]\ndepends_on=[]\n"));
    }
    let key = ["org.example/counter@1.0.0", "orders", "pickup"];
    let reads = [PICKUP];
    let writes = ["src/pickup.rs"];
    fixture_file(root, PICKUP, "# Feature: Pickup\n");
    fixture_file(root, writes[0], "// selected feature\n");
    let private = user.settings.join("private-fixture");
    fixture_file(&private, "plan.toml", &plan);
    let pin = serde_json::json!({"schema":1,"plan_id":"counter","plan_revision":7,"plan_sha256":format!("{:x}", Sha256::digest(plan.as_bytes())),"tasks":[{"id":"pickup","read_paths":reads,"write_paths":writes,"resources":[]}]});
    let scope =
        serde_json::json!({"tasks":[{"id":"pickup","read_paths":reads,"write_paths":writes}]});
    for case in [
        "missing",
        "other-feature",
        "stale",
        "unknown",
        "match",
        "worker",
    ] {
        let bound = match case {
            "missing" => None,
            "other-feature" => Some([key[0], key[1], "pickup-v2"]),
            _ => Some(key),
        };
        let mut binding = pin.clone();
        if case == "stale" {
            binding["plan_revision"] = 6.into();
        }
        fixture_file(&private, "bindings.json", &binding.to_string());
        let paths = if case == "unknown" {
            serde_json::json!({"tasks":[{"id":"pickup","read_paths":reads}]})
        } else {
            scope.clone()
        };
        fixture_file(&private, "scope.json", &paths.to_string());
        // Only a matching coordinator route receives the private input paths.
        let (route, emitted) = unchanged(user, root, || {
            if case == "worker" {
                return (neon_row(card, "Packet worker"), None);
            }
            if bound != Some(key) {
                return (
                    neon_row(card, "Planning provider or feature/graph binding missing"),
                    None,
                );
            }
            let result = Command::new(if cfg!(windows) { "python" } else { "python3" })
                .arg("-B")
                .arg(&script)
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .current_dir(root)
                .arg("--repo")
                .arg(root)
                .arg("--plan")
                .arg(private.join("plan.toml"))
                .arg("--task-file")
                .arg(private.join("scope.json"))
                .arg("--bindings")
                .arg(private.join("bindings.json"))
                .output()
                .unwrap();
            let report: serde_json::Value =
                serde_json::from_slice(&result.stdout).unwrap_or_else(|_| panic!("{result:?}"));
            assert_eq!(report["dispatch_authorized"], false);
            if !result.status.success() {
                assert!(matches!(case, "unknown" | "stale"), "{report}");
                assert!(report.get("proposed_batches").is_none());
                return (neon_row(card, "Pin or path check failed"), None);
            }
            assert_eq!(report["plan_sha256"], pin["plan_sha256"]);
            assert_eq!(report["proposed_batches"], serde_json::json!([["pickup"]]));
            let leaf = &report["ready"][0];
            (
                neon_row(card, "All coordinator checks passed"),
                Some((leaf["read_paths"].clone(), leaf["write_paths"].clone())),
            )
        });
        match case {
            "match" => {
                assert_eq!(route, "read-only assessment");
                assert_eq!(
                    emitted,
                    Some((serde_json::json!(reads), serde_json::json!(writes)))
                );
            }
            "worker" => {
                assert_eq!(route, "role page and packet only");
                assert_eq!(emitted, None);
            }
            _ => {
                assert_eq!(route, "no unattended parallel route");
                assert_eq!(emitted, None);
            }
        }
    }
}

#[test]
fn w3_sync_and_neon_respect_node_and_role() {
    replay_node_sync(&authored_card("vsk-sync"));
    let card = authored_card("vsk-neon");
    for (wr, mup) in [(false, false), (true, false), (true, true)] {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let mut manifest = String::from(
            "[project]\ngroup='org.example'\nname='counter'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.speckit/vibespeckit'='=1.0.0'\n",
        );
        for (enabled, package, version) in [
            (wr, "working-rules", "1.0.15"),
            (mup, "multi-user-planning", "1.0.14"),
        ] {
            if enabled {
                manifest.push_str(&format!("'flow:org.vibevm.world/{package}'='={version}'\n"));
            }
        }
        fixture_file(root, "vibe.toml", &manifest);
        let install = user
            .vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks"))
            .output()
            .unwrap();
        assert!(install.status.success(), "{install:?}");
        fixture_file(
            root,
            "specs/pickup/tasks.md",
            "- [ ] T001 [P] Display pickup time\n",
        );
        let lock = document(&root.join("vibe.lock")).parse().unwrap();
        assert_eq!(
            neon_row(&card, "No explicit Neon request"),
            "ordinary tasks"
        );
        let Some(slot) = neon_slot(&card, root, &lock, "working-rules") else {
            assert!(!wr);
            assert_eq!(neon_row(&card, "Working-rules unavailable"), "unavailable");
            continue;
        };
        unchanged(&user, root, || {
            for (role, heading) in [
                ("Audit", "# Mode 1: Audit"),
                ("Decompose", "# Mode 2: Decompose"),
                ("Worker", "# Rules for an executor"),
                ("Bounded lead", "# Rules for a bounded lead"),
            ] {
                let page = slot.join(neon_row(&card, role));
                assert_eq!(document(&page).lines().next(), Some(heading));
            }
            assert_eq!(
                neon_row(&card, "No coordinator parallel request"),
                "role page only"
            );
        });
        if let Some(planning) = neon_slot(&card, root, &lock, "multi-user-planning") {
            replay_coordinator(&card, &planning, &user, root);
        } else {
            assert!(!mup);
            assert_eq!(
                neon_row(&card, "Planning provider or feature/graph binding missing"),
                "no unattended parallel route"
            );
        }
    }
}

// Read executable examples from the pinned cards. Python runs isolated, outside the
// checkout; only literal fixture arguments and the approved plan cross the boundary.
fn transition_python(
    card: &str,
    blocks: &[usize],
    invoke: &str,
    args: &[&Path],
    input: &[u8],
) -> Vec<u8> {
    use std::{io::Write, process::Stdio};
    let examples: Vec<_> = card
        .split("```python\n")
        .skip(1)
        .map(|s| s.split_once("\n```").unwrap().0)
        .collect();
    let mut program = blocks
        .iter()
        .map(|&i| examples[i])
        .collect::<Vec<_>>()
        .join("\n");
    program.push('\n');
    program.push_str(invoke);
    let mut child = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-I", "-B", "-c", &program])
        .args(args)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

fn transition_cli(user: &UserScratch, card: &str, prefix: &str, last: &str, node: &Path) {
    let line = card
        .lines()
        .find(|line| line.starts_with(prefix) && line.ends_with(last))
        .unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let mut cli = user.vibe();
    for arg in line.split_ascii_whitespace().skip(1) {
        cli.arg(match arg {
            "NODE" => node,
            "AGENT" => Path::new("codex"),
            "NAME" => Path::new("vibespeckit-to-speckit"),
            "REGISTRY" => &registry,
            literal => Path::new(literal),
        });
    }
    let out = cli.current_dir(node).output().unwrap();
    assert!(out.status.success(), "{line}: {out:?}");
}

fn transition_digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn transition_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut acc, b| {
        write!(acc, "{b:02x}").unwrap();
        acc
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TransitionCase {
    Interrupted,
    Untouched,
    Edited,
}

#[test]
fn w3_detach_restores_only_owned_registration() {
    for case in [TransitionCase::Interrupted, TransitionCase::Edited] {
        let checkout = tempfile::tempdir().unwrap();
        let root = checkout.path();
        make_checkout(root);
        fs::write(
            root.join("specs/001-export/spec.md"),
            b"\xef\xbb\xbf# Export\r\n",
        )
        .unwrap();
        fixture_file(
            root,
            "specs/001-export/contracts/opaque.yml",
            "---\r\nunknown: true\r\n",
        );
        fixture_file(root, ".specify/scripts/spare", "unknown script\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                root.join(".specify/scripts/spare"),
                fs::Permissions::from_mode(0o751),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                checkout.path().parent().unwrap(),
                root.join("specs/external"),
            )
            .unwrap();
        }
        exercise_scratch_transition(root, case);
    }
}

// The caller owns a disposable upstream checkout and can inspect it after detach.
fn exercise_scratch_transition(checkout: &Path, case: TransitionCase) {
    use serde_json::{Value, json};
    let root = checkout.canonicalize().unwrap();
    let interrupt = case == TransitionCase::Interrupted;
    const NAME: &str = "vibespeckit-to-speckit";
    const OWNER: &str = "flow:org.vibevm.speckit/vibespeckit";
    const REG: &str = "[project]\r\ngroup='org.example'\r\nname='counter'\r\nversion='1.0.0'\r\n[requires.packages]\r\n'flow:org.vibevm.speckit/vibespeckit'='=1.0.0'\r\n";
    const INSTALL: &str = "vibe --offline skill install ";
    const REMOVE: &str = "vibe --offline skill uninstall ";
    const RECEIPT: &str = ".vibe/package-skills.toml";
    const BODY: &str = ".agents/skills/vibespeckit-to-speckit/SKILL.md";
    let user = UserScratch::new();
    let outside = tempfile::tempdir().unwrap();
    let ext = outside.path().canonicalize().unwrap();
    let provider = ext.join("provider");
    fixture_file(&provider, "vibe.toml", REG);
    transition_cli(
        &user,
        &authored_card("speckit-to-vibespeckit"),
        "vibe --offline install ",
        "--assume-yes",
        &provider,
    );
    let slot = provider.join(ENHANCED);
    let card = |name| document(&slot.join("skills").join(name).join("SKILL.md"));
    let attach = card("speckit-to-vibespeckit");
    let detach = card(NAME);
    let manifest: toml::Table = document(&slot.join("vibe.toml")).parse().unwrap();
    let rows = manifest["skill"].as_array().unwrap();
    let mut names = std::collections::BTreeSet::new();
    for r in rows {
        let n = r["name"].as_str().unwrap();
        assert!(names.insert(n));
        assert_eq!(r["path"].as_str().unwrap(), format!("skills/{n}"));
        assert!(card(n).contains(&format!("name: {n}\n")));
        assert_eq!(
            r["description"]
                .as_str()
                .unwrap()
                .starts_with("[Transition]"),
            n == NAME || n == "speckit-to-vibespeckit"
        );
    }
    assert_eq!(names.len(), 14);
    let schema = |s: &str| {
        s.split_once("## Attachment journal (schema 1)\n\n")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(schema(&attach), schema(&detach));
    let source = attach
        .split_once("```toml\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
        .replace('\n', "\r\n");
    let manifest_after = format!("{REG}{source}");
    let json_output = |bytes: Vec<u8>| serde_json::from_slice::<Value>(&bytes).unwrap();
    {
        let upstream = || ["specs", ".specify"].map(|p| snapshot(&root.join(p)));
        let vanilla_trees = upstream();
        let before = snapshot(&root);
        let inventory = |p: &Path| json_output(transition_python(&attach, &[0], "", &[p, p], &[]));
        let vanilla = inventory(&root);
        for (path, (_, node)) in &before {
            if let Node::File(bytes) = node {
                let key = path.to_str().unwrap().replace('\\', "/");
                assert_eq!(vanilla[key][2], transition_digest(bytes));
            }
        }
        assert!(!root.join("vibe.toml").exists());
        assert_eq!(snapshot(&root), before);
        // Independent, established Vibe consumer and rehearsal node: package requirement,
        // slot and upstream projection are borrowed; the source registration is not.
        fixture_file(&root, "vibe.toml", REG);
        transition_cli(
            &user,
            &attach,
            "vibe --offline install ",
            "--assume-yes",
            &root,
        );
        let shadow = tempfile::tempdir().unwrap();
        let rehearsal = shadow.path();
        fixture_file(rehearsal, "vibe.toml", REG);
        transition_cli(
            &user,
            &attach,
            "vibe --offline install ",
            "--assume-yes",
            rehearsal,
        );
        for p in [&root as &Path, rehearsal] {
            transition_cli(&user, &attach, INSTALL, "--yes", p);
            transition_cli(&user, &detach, REMOVE, "--yes", p);
            assert!(!p.join(BODY).exists());
            fs::create_dir_all(p.join(".agents/skills")).unwrap();
        }
        let initial = snapshot(&root);
        fs::write(rehearsal.join("vibe.toml"), &manifest_after).unwrap();
        transition_cli(&user, &attach, INSTALL, "--dry-run", rehearsal);
        transition_cli(&user, &attach, INSTALL, "--yes", rehearsal);
        let expected = inventory(rehearsal);
        let observed = inventory(&root);
        let evidence = ext.join(if interrupt {
            "interrupted.toml"
        } else {
            "roundtrip.toml"
        });
        let journal = root.join(".vibe/attachments/vibespeckit.toml");
        let mut entries = Vec::new();
        let mut parents = Vec::new();
        for dir in [".vibe", ".vibe/attachments"] {
            if !root.join(dir).exists() {
                fs::create_dir_all(rehearsal.join(dir)).unwrap();
                let m = inventory(rehearsal)[dir][1].clone();
                entries.push(json!({"path":dir,"kind":"directory","mode":m,"class":"owned","operation":"mkdir","pre":"absent","post":transition_digest(b"")}));
                parents.push(root.join(dir));
            }
        }
        let anchor = REG.lines().last().unwrap().to_owned() + "\r\n";
        let file = root.join("vibe.toml");
        entries.push(json!({"path":"vibe.toml","kind":"file","mode":observed["vibe.toml"][1],"class":"borrowed","operation":"keep","pre":transition_digest(REG.as_bytes()),"post":transition_digest(manifest_after.as_bytes())}));
        entries.push(json!({"path":"vibe.toml","kind":"file","mode":observed["vibe.toml"][1],"class":"owned","operation":"splice","pre":transition_digest(REG.as_bytes()),"post":transition_digest(manifest_after.as_bytes()),"before_hex":"","after_hex":transition_hex(source.as_bytes()),"left_hex":transition_hex(anchor.as_bytes()),"right_hex":""}));
        // The CLI stores absolute physical targets. Only rebase path fields in the
        // rehearsed receipt; do not normalize or replace unrelated receipt bytes.
        let old_receipt = fs::read(root.join(RECEIPT)).unwrap();
        let rehearsal_receipt = document(&rehearsal.join(RECEIPT));
        let target_path = |dir: &Path| dir.to_string_lossy().replace('\\', "/");
        let rebase = |line: &str| match line
            .strip_prefix("path = \"")
            .and_then(|s| s.strip_prefix(&target_path(rehearsal)))
        {
            Some(path) if path.starts_with('/') => format!("path = \"{}{path}", target_path(&root)),
            _ => line.to_string(),
        };
        let bound_receipt = rehearsal_receipt
            .split_inclusive('\n')
            .map(rebase)
            .collect::<String>();
        let receipt_hash = transition_digest(bound_receipt.as_bytes());
        let projection = [".agents/skills/vibespeckit-to-speckit",BODY,RECEIPT].map(|p| {
            let item=expected.get(p).unwrap();
            let (class,pre,post) = if p == RECEIPT {
                ("shared",transition_digest(&old_receipt),receipt_hash.clone())
            } else {
                assert!(!root.join(p).exists());
                ("owned","absent".into(),item[2].as_str().map_or_else(||transition_digest(b""),str::to_owned))
            };
            json!({"path":p,"kind":item[0],"mode":item[1],"class":class,"operation":"project","pre":pre,"post":post,"receipt":RECEIPT,"receipt_sha256":receipt_hash,"agent":"codex"})
        });
        entries.extend(projection.clone());
        let plan = |state| {
            toml::to_string(&json!({"schema":1,"provider":OWNER,"version":"1.0.0","target":root,"state":state,"entry":entries})).unwrap()
        };
        let pending = plan("incomplete");
        let complete = plan("complete");
        assert_eq!(snapshot(&root), initial);
        let preflight = || {
            json_output(transition_python(
                &card(NAME),
                &[0],
                "",
                &[&root, &evidence],
                &[],
            ))
        };
        assert!(preflight().get("unchanged").is_some());
        let mut publish_args = vec![evidence.as_path(), journal.as_path()];
        publish_args.extend(parents.iter().map(PathBuf::as_path));
        transition_python(
            &attach,
            &[1, 2],
            "import sys\ne,j,*ps=map(Path,sys.argv[1:]); publish(e,j,sys.stdin.buffer.read(),ps)",
            &publish_args,
            pending.as_bytes(),
        );
        let replace = |path: &Path, old: &[u8], new: &[u8]| {
            transition_python(
                &attach,
                &[1],
                "import sys,json\na,b=json.load(sys.stdin); replace_owned(Path(sys.argv[1]),bytes.fromhex(a),bytes.fromhex(b))",
                &[path],
                &serde_json::to_vec(&[transition_hex(old), transition_hex(new)]).unwrap(),
            );
        };
        replace(&file, REG.as_bytes(), manifest_after.as_bytes());
        if interrupt {
            // No local reverse projection exists yet. Open the external card fresh after
            // the first actual registration write, not a fabricated incomplete journal.
            let stopped = snapshot(&root);
            let result = preflight();
            assert!(
                result["incomplete"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("vibe.toml"))
            );
            assert_eq!(document(&evidence), pending);
            assert_eq!(document(&journal), pending);
            assert_eq!(document(&file), manifest_after);
            assert_eq!(snapshot(&root), stopped);
            for (p, n) in &before {
                assert_eq!(stopped.get(p), Some(n));
            }
            return;
        }
        transition_cli(&user, &attach, INSTALL, "--yes", &root);
        let verify = || {
            let current = inventory(&root);
            for row in &entries {
                let item = &current[row["path"].as_str().unwrap()];
                assert_eq!(row["mode"], item[1]);
                assert_eq!(row["kind"], item[0]);
                assert_eq!(
                    row["post"],
                    item[2]
                        .as_str()
                        .map_or_else(|| transition_digest(b""), str::to_owned)
                );
            }
        };
        verify();
        for p in [&journal, &evidence] {
            replace(p, pending.as_bytes(), complete.as_bytes());
        }
        let attached = snapshot(&root);
        assert!(preflight().get("review").is_some());
        verify(); // approved repeat attach is unchanged
        assert_eq!(snapshot(&root), attached);
        assert_eq!(upstream(), vanilla_trees, "attach modified upstream");
        let later = if case == TransitionCase::Edited {
            fixture_file(&root, "specs/001-export/spec.md", "\u{feff}# User edit\r\n");
            "# later review comment\r\n"
        } else {
            ""
        };
        if !later.is_empty() {
            fs::write(&file, format!("{manifest_after}{later}")).unwrap();
        }
        let protected = upstream();
        let projected = document(&root.join(BODY));
        assert_eq!(projected, detach);
        let matches = || {
            json_output(transition_python(
                &projected,
                &[1],
                "import sys,json\nfrom pathlib import Path\nprint(json.dumps(projection_matches(Path(sys.argv[1]),json.load(sys.stdin),sys.argv[2])))",
                &[&root, Path::new(NAME)],
                &serde_json::to_vec(&projection).unwrap(),
            ))
        };
        let receipt = root.join(RECEIPT);
        let saved = fs::read(&receipt).unwrap();
        fs::remove_file(&receipt).unwrap();
        assert_eq!(matches(), false);
        assert!(root.join(BODY).exists());
        fs::write(receipt, saved).unwrap();
        assert_eq!(matches(), true);
        let restore = |bytes: &[u8]| {
            transition_python(
                &projected,
                &[2],
                "import sys,json\nr,s=json.load(sys.stdin); value=restore_span(bytes.fromhex(s),r); sys.stdout.buffer.write(value if value is not None else b'retain')",
                &[],
                &serde_json::to_vec(&json!([
                    entries.iter().find(|r| r["operation"] == "splice").unwrap(),
                    transition_hex(bytes)
                ]))
                .unwrap(),
            )
        };
        assert_eq!(restore(source.as_bytes()), b"retain");
        assert_eq!(restore(manifest_after.repeat(2).as_bytes()), b"retain");
        let edited = fs::read(&file).unwrap();
        let restored = restore(&edited);
        assert_eq!(restored, format!("{REG}{later}").as_bytes());
        assert!(preflight().get("review").is_some());
        fs::write(ext.join("approved-complete.toml"), &complete).unwrap();
        for p in [&evidence, &journal] {
            replace(p, complete.as_bytes(), pending.as_bytes());
        }
        transition_cli(&user, &projected, REMOVE, "--dry-run", &root);
        transition_cli(&user, &projected, REMOVE, "--yes", &root);
        assert!(!root.join(BODY).exists());
        assert_eq!(fs::read(root.join(RECEIPT)).unwrap(), old_receipt);
        replace(&file, &edited, &restored);
        assert_eq!(upstream(), protected);
        assert_eq!(document(&journal), pending);
        fs::rename(evidence.clone(), ext.join("detached.toml")).unwrap();
        fs::remove_file(journal).unwrap();
        for p in parents.iter().rev() {
            fs::remove_dir(p).unwrap();
        }
        let mut end = initial;
        if case == TransitionCase::Edited {
            end.get_mut(Path::new("vibe.toml")).unwrap().1 =
                Node::File(format!("{REG}{later}").into_bytes());
            end.get_mut(Path::new("specs/001-export/spec.md"))
                .unwrap()
                .1 = Node::File("\u{feff}# User edit\r\n".as_bytes().to_vec());
        }
        assert_eq!(snapshot(&root), end);
        assert!(preflight().get("unchanged").is_some());
        assert_eq!(snapshot(&root), end);
    }
}

// External release evidence. No default bundle, generated pin, or simulated upstream tool.
#[test]
#[ignore = "requires the owner-supplied offline Spec Kit qualification bundle"]
fn w3_pinned_codex_bash_continues_after_detach() {
    pinned_codex_bash::qualify();
}

mod pinned_codex_bash {
    use super::*;
    use serde::Deserialize;
    use std::collections::BTreeSet;

    const CREATE: &str = ".specify/scripts/bash/create-new-feature.sh";
    const COMMON: &str = ".specify/scripts/bash/common.sh";
    const POINTER: &str = ".specify/feature.json";
    const MANIFEST: &str = "VIBE_SPECKIT_QUALIFICATION_MANIFEST";

    #[derive(Deserialize)]
    struct Pin {
        path: PathBuf,
        sha256: String,
    }

    #[derive(Deserialize)]
    struct Bundle {
        schema: u32,
        release: String,
        integration: String,
        script_variant: String,
        specify: Pin,
        distribution: Pin,
        fixture_root: PathBuf,
        assets: Vec<Pin>,
        create_argv: Vec<String>,
        resolve_argv: Vec<String>,
        initial_feature: PathBuf,
        expected_feature: PathBuf,
    }

    fn relative(field: &str, path: &Path) {
        let name = path.to_str().expect("UTF-8 manifest path");
        assert!(
            !path.is_absolute()
                && !name.contains(['\\', ':'])
                && name.split('/').all(|c| !matches!(c, "" | "." | "..")),
            "{field}: not a normalized relative path: {path:?}"
        );
    }

    fn verify(field: &str, file: &Path, pin: &Pin) {
        use sha2::{Digest, Sha256};
        assert!(
            file.is_absolute() && file.is_file(),
            "{field}: expected absolute regular file {file:?}"
        );
        let mut digest = Sha256::new();
        let mut f = fs::File::open(file).unwrap_or_else(|e| panic!("{field} {file:?}: {e}"));
        io::copy(&mut f, &mut digest).unwrap();
        let actual = format!("{:x}", digest.finalize());
        assert_eq!(
            actual,
            pin.sha256.to_ascii_lowercase(),
            "{field} SHA-256: {file:?}"
        );
        eprintln!("{field} {file:?} sha256={actual}");
    }

    // Copy regular files, never links (including directory links and linked Git worktrees).
    // Close the asset inventory over the installed runtime rather than trusting that all
    // helpers sourced by today's scripts happen to appear in the manifest.
    fn copy_fixture(b: &Bundle, root: &Path) {
        let src = &b.fixture_root;
        assert!(src.is_absolute() && src.is_dir(), "fixture_root: {src:?}");
        let mut assets = BTreeSet::new();
        for pin in &b.assets {
            relative("assets.path", &pin.path);
            assert!(
                assets.insert(pin.path.as_path()),
                "duplicate assets.path: {:?}",
                pin.path
            );
        }
        for required in [
            CREATE,
            COMMON,
            ".specify/init-options.json",
            ".specify/templates/spec-template.md",
        ] {
            assert!(
                assets.contains(Path::new(required)),
                "assets missing {required}"
            );
        }
        let card = [
            ".agents/skills/speckit-specify/SKILL.md",
            ".codex/skills/speckit-specify/SKILL.md",
            ".codex/prompts/speckit.specify.md",
        ]
        .into_iter()
        .find(|p| assets.contains(Path::new(p)))
        .expect("assets missing installed Codex speckit.specify card");
        let mut directories = Vec::new();
        for entry in walkdir::WalkDir::new(src).follow_root_links(false) {
            let entry = entry.unwrap_or_else(|e| panic!("fixture_root {src:?}: {e}"));
            let p = entry.path();
            let rel = p.strip_prefix(src).unwrap();
            let dest = root.join(rel);
            if entry.file_type().is_dir() {
                fs::create_dir_all(&dest).unwrap();
                directories.push((dest, entry.metadata().unwrap().permissions()));
            } else {
                assert!(
                    entry.file_type().is_file() && rel != Path::new(".git"),
                    "fixture_root link, gitfile or special file: {p:?}"
                );
                // Project prose and feature sources are not installed runtime inputs.
                if [".specify", ".agents", ".codex"]
                    .iter()
                    .any(|d| rel.starts_with(d))
                    && rel != Path::new(POINTER)
                {
                    assert!(assets.contains(rel), "unlisted fixture asset {rel:?}");
                }
                fs::copy(p, &dest).unwrap_or_else(|e| panic!("fixture_root copy {p:?}: {e}"));
            }
        }
        for (dir, mode) in directories.into_iter().rev() {
            fs::set_permissions(dir, mode).unwrap();
        }
        for pin in &b.assets {
            verify("assets", &root.join(&pin.path), pin);
        }
        assert!(
            !document(&root.join(card)).trim().is_empty(),
            "empty Codex card: {card}"
        );
    }

    // Schema 1 resolver argv: bash -c 'source .specify/scripts/bash/common.sh && get_feature_paths'.
    // Accept the literal procedure, not arbitrary shell code or a cached path supplied by CI.
    fn procedure(b: &Bundle) {
        let bash = |s: &str| matches!(s, "bash" | "/bin/bash" | "/usr/bin/bash");
        let [shell, script, args @ ..] = b.create_argv.as_slice() else {
            panic!("create_argv: missing Bash or create script")
        };
        assert!(
            bash(shell) && script.strip_prefix("./").unwrap_or(script) == CREATE,
            "create_argv must run Bash and {CREATE}: {:?}",
            b.create_argv
        );
        let mut args = args.iter();
        let mut request = false;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--json" | "--timestamp" => (),
                "--number" => assert!(
                    args.next()
                        .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())),
                    "create_argv: invalid --number"
                ),
                "--short-name" => assert!(
                    args.next().is_some_and(|s| !s.is_empty()
                        && !s.starts_with('-')
                        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')),
                    "create_argv: invalid --short-name"
                ),
                s if !s.starts_with('-') && !s.trim().is_empty() && !s.contains('\0') => {
                    request = true
                }
                _ => panic!("create_argv: unsupported argument {arg:?}"),
            }
        }
        assert!(request, "create_argv: missing feature request");
        let [shell, flag, code] = b.resolve_argv.as_slice() else {
            panic!("resolve_argv: expected Bash -c and the literal resolver procedure")
        };
        assert!(
            bash(shell)
                && flag == "-c"
                && ["source", "."].into_iter().any(|source| [" && ", "; "]
                    .into_iter()
                    .any(|op| code == &format!("{source} {COMMON}{op}get_feature_paths"))),
            "resolve_argv: expected {COMMON} get_feature_paths, got {:?}",
            b.resolve_argv
        );
    }

    // No inherited feature selection, Git configuration, Bash startup or user hooks.
    // Fail closed on systems without a working offline network namespace.
    fn run(root: &Path, home: &Path, argv: &[String]) -> String {
        let out = Command::new("/usr/bin/bwrap")
            .env_clear()
            .args([
                "--unshare-all",
                "--new-session",
                "--die-with-parent",
                "--ro-bind",
                "/",
                "/",
                "--proc",
                "/proc",
                "--dev",
                "/dev",
            ])
            .arg("--bind")
            .arg(root)
            .arg(root)
            .arg("--bind")
            .arg(home)
            .arg(home)
            .arg("--chdir")
            .arg(root)
            .arg("--")
            .args(argv)
            .env("HOME", home)
            .env("TMPDIR", home)
            .env(
                "PATH",
                std::env::join_paths([
                    home.join("bin"),
                    PathBuf::from("/usr/bin"),
                    PathBuf::from("/bin"),
                ])
                .unwrap(),
            )
            .env("LC_ALL", "C.UTF-8")
            .env("NO_COLOR", "1")
            .env("COLUMNS", "120")
            .env("PYTHONSAFEPATH", "1")
            .env("PYTHONNOUSERSITE", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("UV_OFFLINE", "1")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.hooksPath")
            .env("GIT_CONFIG_VALUE_0", "/dev/null")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_CEILING_DIRECTORIES", root.parent().unwrap())
            .output()
            .unwrap_or_else(|e| panic!("offline Bash prerequisite (bwrap), argv={argv:?}: {e}"));
        eprintln!("argv={argv:?} exit={}", out.status);
        assert!(out.status.success(), "argv={argv:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn resolve(b: &Bundle, root: &Path, home: &Path, expected: &Path) {
        let output = run(root, home, &b.resolve_argv);
        let dirs: Vec<_> = output
            .lines()
            .filter_map(|s| s.strip_prefix("FEATURE_DIR="))
            .collect();
        let [value] = dirs.as_slice() else {
            panic!("resolve_argv: no unique FEATURE_DIR in {output:?}")
        };
        let unquoted = value
            .strip_prefix('\'')
            .and_then(|v| v.strip_suffix('\''))
            .or_else(|| value.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
            .unwrap_or(value);
        assert_eq!(
            root.join(unquoted),
            root.join(expected),
            "get_feature_paths FEATURE_DIR"
        );
        let pointer: serde_json::Value =
            serde_json::from_str(&document(&root.join(POINTER))).expect(".specify/feature.json");
        assert_eq!(
            pointer["feature_directory"].as_str().map(Path::new),
            Some(expected),
            "{POINTER}: {pointer}"
        );
        eprintln!("get_feature_paths={unquoted:?} pointer={expected:?}");
    }

    pub(super) fn qualify() {
        let path = PathBuf::from(std::env::var_os(MANIFEST).unwrap_or_else(|| {
            panic!("missing {MANIFEST}: owner/CI must supply the pinned offline bundle")
        }));
        assert!(path.is_absolute(), "{MANIFEST} must be absolute: {path:?}");
        let b: Bundle = serde_json::from_str(&document(&path))
            .unwrap_or_else(|e| panic!("{MANIFEST} {path:?}: {e}"));
        assert_eq!(b.schema, 1, "schema");
        assert_eq!(b.release, "1.4.8", "release");
        assert_eq!(b.integration, "codex", "integration");
        assert_eq!(b.script_variant, "bash", "script_variant");
        for (field, feature) in [
            ("initial_feature", &b.initial_feature),
            ("expected_feature", &b.expected_feature),
        ] {
            relative(field, feature);
            assert_eq!(
                feature.parent(),
                Some(Path::new("specs")),
                "{field}: {feature:?}"
            );
        }
        assert_ne!(
            b.initial_feature, b.expected_feature,
            "expected_feature must be fresh"
        );
        procedure(&b);
        let runtime = || {
            verify("distribution", &b.distribution.path, &b.distribution);
            verify("specify", &b.specify.path, &b.specify);
        };
        runtime();
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        copy_fixture(&b, &root);
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        fs::create_dir(&bin).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&b.specify.path, bin.join("specify")).unwrap();
        let version = run(
            &root,
            home.path(),
            &[
                b.specify
                    .path
                    .to_str()
                    .expect("specify.path UTF-8")
                    .to_owned(),
                "version".into(),
            ],
        );
        let releases: Vec<_> = version
            .lines()
            .map(|s| s.trim_matches(|c: char| c.is_whitespace() || c == '│'))
            .filter_map(|s| s.strip_prefix("CLI Version"))
            .map(|s| s.trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '│')))
            .collect();
        assert_eq!(releases, [b.release.as_str()], "specify version: {version}");
        eprintln!("Spec Kit CLI release={}", b.release);
        let first = root.join(&b.initial_feature);
        let second = root.join(&b.expected_feature);
        assert!(
            first.join("spec.md").is_file(),
            "initial_feature missing spec.md: {first:?}"
        );
        assert!(
            !second.try_exists().unwrap(),
            "expected_feature already present: {second:?}"
        );
        let before = snapshot(&first);
        let hashes = |tree: &BTreeMap<PathBuf, (u32, Node)>| {
            tree.iter()
                .filter_map(|(p, (_, n))| match n {
                    Node::File(bytes) => Some((p.clone(), transition_digest(bytes))),
                    _ => None,
                })
                .collect::<BTreeMap<_, _>>()
        };
        eprintln!("initial_feature before: {:?}", hashes(&before));
        let protected = || {
            [".specify", ".agents", ".codex"]
                .map(|p| root.join(p))
                .map(|p| p.exists().then(|| snapshot(&p)))
        };
        let upstream = protected();
        resolve(&b, &root, home.path(), &b.initial_feature);
        exercise_scratch_transition(&root, TransitionCase::Untouched);
        assert_eq!(
            snapshot(&first),
            before,
            "initial_feature changed on detach"
        );
        // The helper may create an empty .agents/skills hierarchy for its own projection.
        for (old, new) in upstream.iter().zip(protected()) {
            if old.is_some() {
                assert_eq!(old, &new, "upstream installation changed on detach");
            }
        }
        runtime();
        for pin in &b.assets {
            verify("assets", &root.join(&pin.path), pin);
        }
        resolve(&b, &root, home.path(), &b.initial_feature);
        assert!(
            !second.try_exists().unwrap(),
            "expected_feature exists before create_argv"
        );
        run(&root, home.path(), &b.create_argv);
        assert!(
            second
                .join("spec.md")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
                && second.symlink_metadata().is_ok_and(|m| m.is_dir()),
            "create_argv did not create {second:?}/spec.md"
        );
        resolve(&b, &root, home.path(), &b.expected_feature);
        let after = snapshot(&first);
        eprintln!("initial_feature after: {:?}", hashes(&after));
        assert_eq!(
            after, before,
            "continuation changed the initial_feature tree"
        );
    }
}

const ATTACH: &str = "speckit-to-vibespeckit";
const DETACH: &str = "vibespeckit-to-speckit";
const SETUP: &str = "speckit-classic-setup";
const ENHANCED_MENU: &[&str] = &[
    ATTACH,
    DETACH,
    "vsk",
    "vsk-analyze",
    "vsk-checklist",
    "vsk-clarify",
    "vsk-constitution",
    "vsk-converge",
    "vsk-implement",
    "vsk-neon",
    "vsk-plan",
    "vsk-specify",
    "vsk-sync",
    "vsk-tasks",
];

// Check the paths from the page the reader opens, not from a source fallback.
fn audit_menu_tree(root: &Path) -> Vec<String> {
    let mut faults = vec![];
    for (path, (_, node)) in snapshot(root) {
        let Node::File(bytes) = node else { continue };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            faults.push(format!("unexpected binary: {}", path.display()));
            continue;
        };
        let lower = text.to_ascii_lowercase();
        for forbidden in [
            "vcode",
            "lingam",
            "astra",
            "fable",
            "opus",
            "--lang ru",
            "/home/",
            "/tmp/",
        ] {
            if lower.contains(forbidden) {
                faults.push(format!("{} contains {forbidden}", path.display()));
            }
        }
        if lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| (1..=10).any(|n| word == format!("m{n}")))
        {
            faults.push(format!("{} contains a machine label", path.display()));
        }
        for rest in text.split("](").skip(1) {
            let dest = rest.split([')', '#', ' ', '\n']).next().unwrap();
            if dest.split('/').any(|c| c == "references") && !dest.contains("://") {
                let target = root.join(path.parent().unwrap()).join(dest);
                if !target
                    .canonicalize()
                    .is_ok_and(|p| p.starts_with(root) && p.is_file())
                {
                    faults.push(format!("{}: unresolved {dest}", path.display()));
                }
            }
        }
    }
    faults
}

fn assert_menu_rows(root: &Path, rows: &[serde_json::Value], skill: &str, present: &str) {
    use vibe_mcp::agents::{Agent, Scope};
    for agent in Agent::ALL {
        let found: Vec<_> = rows
            .iter()
            .filter(|r| r["skill"] == skill && r["agent"] == agent.as_str())
            .collect();
        let [row] = found.as_slice() else {
            panic!("expected one {agent:?}/{skill} result: {found:?}")
        };
        assert_eq!(row["scope"], "project");
        if let Some(base) = agent.skills_root(Scope::Project, Some(root)).unwrap() {
            assert_eq!(row["path"], vibe_core::machine_json_path(&base.join(skill)));
            assert_eq!(row["status"], present, "{row}");
        } else {
            assert!(row["path"].is_null());
            assert_eq!(row["status"], "skipped");
        }
    }
}

fn menu_install_order(first: &str, second: &str, faults: &mut std::collections::BTreeSet<String>) {
    use std::collections::BTreeSet;
    let user = UserScratch::new();
    let consumer = tempfile::tempdir().unwrap();
    let root = consumer.path().canonicalize().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home_before = snapshot(home.path());
    let command = || {
        let mut c = user.vibe();
        c.current_dir(&root)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .arg("--offline");
        c
    };
    make_checkout(&root);
    let preserved =
        || ["specs", ".specify", ".agents/skills/speckit-plan"].map(|p| snapshot(&root.join(p)));
    let upstream = preserved();
    let manifest = root.join("vibe.toml");
    let mut declaration =
        "[project]\ngroup='org.example'\nname='menu'\nversion='1.0.0'\n[requires.packages]\n"
            .to_owned();
    let check_inert = |decl: &str| {
        assert_eq!(document(&manifest), decl);
        assert_eq!(preserved(), upstream);
        assert!(!root.join(".vibe/attachments").exists());
        for path in snapshot(&root).keys() {
            assert!(
                !matches!(
                    path.file_name().and_then(|n| n.to_str()),
                    Some("vibe-change.toml" | "closure.toml")
                ),
                "{}",
                path.display()
            );
        }
    };
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    for addition in [Some(first), Some(second), None] {
        if let Some(name) = addition {
            declaration.push_str(&format!("'flow:org.vibevm.speckit/{name}'='=1.0.0'\n"));
            fs::write(&manifest, &declaration).unwrap();
        }
        let before = preserved();
        let out = command()
            .args(["install", "--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(preserved(), before);
        check_inert(&declaration);
        let lock: toml::Table = document(&root.join("vibe.lock")).parse().unwrap();
        let installed: Vec<_> = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["group"].as_str() == Some("org.vibevm.speckit"))
            .map(|p| {
                assert_eq!(p["kind"].as_str(), Some("flow"));
                assert_eq!(p["version"].as_str(), Some("1.0.0"));
                p["name"].as_str().unwrap()
            })
            .collect();
        let expected = if addition == Some(first) {
            vec![first]
        } else {
            vec!["speckit", "vibespeckit"]
        };
        assert_eq!(installed.len(), expected.len());
        assert_eq!(
            installed.into_iter().collect::<BTreeSet<_>>(),
            expected.into_iter().collect()
        );
    }
    let list = pickup_report(&user, &root, &["skill", "list"]);
    for (owner, slot, names) in [
        ("speckit", SLOT, &[SETUP][..]),
        ("vibespeckit", ENHANCED, ENHANCED_MENU),
    ] {
        faults.extend(audit_menu_tree(&root.join(slot)));
        let provider = format!("org.vibevm.speckit/{owner}");
        let actual: Vec<_> = list["skills"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["package"] == provider)
            .map(|r| {
                let name = r["name"].as_str().unwrap();
                assert_eq!(
                    r["description"]
                        .as_str()
                        .unwrap()
                        .starts_with("[Transition]"),
                    matches!(name, ATTACH | DETACH)
                );
                name
            })
            .collect();
        assert_eq!(actual.len(), names.len());
        assert_eq!(
            actual.into_iter().collect::<BTreeSet<_>>(),
            names.iter().copied().collect()
        );
    }
    let skill = |verb: &str, agent: &str, selection: &[&str], flag: &str| {
        let mut c = command();
        c.args([
            "--json", "skill", verb, "--agent", agent, "--scope", "project", flag,
        ]);
        for name in selection {
            c.args(["--skill", name]);
        }
        c.output().unwrap()
    };
    let apply = |verb: &str, agent: &str, names: &[&str], flag: &str| {
        let out = skill(verb, agent, names, flag);
        assert!(out.status.success(), "{out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        report["results"].as_array().unwrap().clone()
    };
    let clean = snapshot(&root);
    let default = apply("install", "all", &[], "--dry-run");
    let selected = apply("install", "all", &[ATTACH], "--dry-run");
    assert_eq!(
        selected,
        default
            .iter()
            .filter(|r| r["skill"] == ATTACH)
            .cloned()
            .collect::<Vec<_>>()
    );
    for name in [ATTACH, DETACH] {
        assert_menu_rows(&root, &default, name, "would-create");
    }
    for (alias, canonical) in [
        ("claude-code", "claude"),
        ("qwen", "qwen-code"),
        ("claude-code-desktop", "claude-desktop"),
    ] {
        assert_eq!(
            apply("install", alias, &[ATTACH], "--dry-run"),
            selected
                .iter()
                .filter(|r| r["agent"] == canonical)
                .cloned()
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(snapshot(&root), clean);
    let created = apply("install", "all", &[ATTACH], "--yes");
    assert!(created.iter().all(|r| r["skill"] == ATTACH));
    assert_menu_rows(&root, &created, ATTACH, "created");
    for row in &default {
        if let Some(p) = row["path"].as_str() {
            assert_eq!(
                Path::new(p).join("SKILL.md").is_file(),
                row["skill"] == ATTACH,
                "{row}"
            );
        }
    }
    check_inert(&declaration);
    let all = apply("install", "all", &[], "--yes");
    for (slot, names) in [(SLOT, &[SETUP][..]), (ENHANCED, ENHANCED_MENU)] {
        for &name in names {
            assert_menu_rows(
                &root,
                &all,
                name,
                if name == ATTACH {
                    "unchanged"
                } else {
                    "created"
                },
            );
            for path in all
                .iter()
                .filter(|r| r["skill"] == name)
                .filter_map(|r| r["path"].as_str())
                .collect::<BTreeSet<_>>()
            {
                let target = Path::new(path);
                assert_eq!(
                    document(&target.join("SKILL.md")),
                    document(&root.join(slot).join("skills").join(name).join("SKILL.md"))
                );
                faults.extend(
                    audit_menu_tree(target)
                        .into_iter()
                        .map(|message| format!("projected {name}: {message}")),
                );
            }
        }
    }
    let router = document(&root.join(".agents/skills/vsk/SKILL.md"));
    assert!(router.contains("`vibe change list`"));
    let before = snapshot(&root);
    pickup_report(&user, &root, &["change", "list"]);
    assert_eq!(snapshot(&root), before);
    check_inert(&declaration);
    let (remove, keep) = if first == "speckit" {
        (&[SETUP][..], ENHANCED_MENU)
    } else {
        (ENHANCED_MENU, &[SETUP][..])
    };
    let survivors: BTreeMap<_, _> = all
        .iter()
        .filter(|r| keep.contains(&r["skill"].as_str().unwrap()))
        .filter_map(|r| r["path"].as_str())
        .map(|p| (p, snapshot(Path::new(p))))
        .collect();
    apply("uninstall", "all", remove, "--yes");
    for (path, contents) in survivors {
        assert_eq!(snapshot(Path::new(path)), contents);
    }
    for row in all
        .iter()
        .filter(|r| remove.contains(&r["skill"].as_str().unwrap()))
    {
        if let Some(p) = row["path"].as_str() {
            assert!(!Path::new(p).exists());
        }
    }
    let target = root.join(".agents/skills").join(remove[0]);
    let foreign =
        |target: &Path| fixture_file(target, "SKILL.md", "handwritten local projection\n");
    foreign(&target);
    let before = snapshot(&target);
    let conflict = || skill("install", "codex", &remove[..1], "--yes");
    assert!(!conflict().status.success());
    assert_eq!(snapshot(&target), before);
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let path = outside.path().join("foreign");
        fs::rename(&target, &path).unwrap();
        std::os::unix::fs::symlink(&path, &target).unwrap();
        assert!(!conflict().status.success());
        assert_eq!(fs::read_link(&target).unwrap(), path);
        assert_eq!(snapshot(&path), before);
    }
    check_inert(&declaration);
    assert_eq!(snapshot(home.path()), home_before);
}

#[test]
fn w3_speckit_menu_roundtrip() {
    let control = tempfile::tempdir().unwrap();
    fixture_file(
        control.path(),
        "SKILL.md",
        "[missing](references/absent.md)",
    );
    assert_eq!(audit_menu_tree(control.path()).len(), 1);
    fixture_file(control.path(), "SKILL.md", "unrelated m11\n");
    assert!(audit_menu_tree(control.path()).is_empty());
    fixture_file(control.path(), "SKILL.md", "unrelated (m10)\n");
    assert_eq!(audit_menu_tree(control.path()).len(), 1);
    let mut faults = std::collections::BTreeSet::new();
    for (first, second, case) in [
        ("speckit", "vibespeckit", TransitionCase::Untouched),
        ("vibespeckit", "speckit", TransitionCase::Edited),
    ] {
        menu_install_order(first, second, &mut faults);
        let dir = tempfile::tempdir().unwrap();
        make_checkout(dir.path());
        exercise_scratch_transition(dir.path(), case);
    }
    assert!(
        faults.is_empty(),
        "Spec Kit package/skill closure:\n{}",
        faults.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[cfg(unix)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn w3_graduation_preserves_source_identity_and_blocks_loss() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let package = registry.join("org.vibevm.world/vibesdd");
    let seed = snapshot(&package.join("v1.0.17"));
    let slot = package.join("v1.0.18");
    let card_path = "skills/speckit-to-vibesdd/SKILL.md";
    let new = snapshot(&slot);
    for (p, bytes) in &seed {
        if p != Path::new("vibe.toml") && p != Path::new("README.md") {
            assert_eq!(new.get(p), Some(bytes), "{}", p.display());
        }
    }
    assert_eq!(new.len(), seed.len() + 2);
    assert!(document(&slot.join("README.md")).contains(card_path));
    let manifest = document(&slot.join("vibe.toml"))
        .parse::<toml::Table>()
        .unwrap();
    let skills = manifest["skill"].as_array().unwrap();
    assert_eq!(skills.len(), 8);
    for name in ["openspec-to-vibesdd", "speckit-to-vibesdd"] {
        let entry = skills
            .iter()
            .find(|r| r["name"].as_str() == Some(name))
            .unwrap();
        assert!(
            entry["description"]
                .as_str()
                .unwrap()
                .starts_with("[Transition]")
        );
        assert_eq!(entry["path"].as_str().unwrap(), format!("skills/{name}"));
    }
    graduation::exercise(&registry, &slot, card_path);
    assert_eq!(seed, snapshot(&package.join("v1.0.17")));
}

#[cfg(unix)]
mod graduation {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::{Value, json};
    use std::os::unix::fs::PermissionsExt;
    use vibe_workflow::{
        decision::EffectManifest,
        model::{ApprovalProvenance, ControlLevel, GateClass},
    };

    const MOUNT: &str = "[[project.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='briefs'\n";
    const PROJECT: &str = "[project]\ngroup='org.example'\nname='depot'\nversion='1.0.0'\n";
    const FEATURE: &str = "specs/001-crates/spec.md";
    const ROOT_URI: &str = "spec://org.example/depot/";
    const MAP: &str = "observations/import.json";
    fn text<'a>(row: &'a Value, k: &str) -> &'a str {
        row[k]
            .as_str()
            .unwrap_or_else(|| panic!("missing {k}: {row}"))
    }
    fn seed(root: &Path) {
        fixture_file(
            root,
            CHARTER,
            "# Constitution\n\n## Core Principles\n\n### I. Count twice\n\nVerify each tally twice.\n",
        );
        for (dir, item) in [
            ("001-crates", "crates"),
            ("002-boxes", "boxes"),
            ("003-pallets", "pallets"),
            ("004-bundles", "bundles"),
        ] {
            fixture_file(
                root,
                &format!("specs/{dir}/spec.md"),
                &format!(
                    "# Feature Specification: {item}\n### User Story 1 - Check the tally (Priority: P1)\nThe operator sees a tally.\n- **NFR-001**: Show results within a second.\nKeep a paper backup.\n\n### Functional Requirements\n- **FR-001**: Count all {item}.\n\n## Success Criteria\n- **SC-001**: Count accuracy exceeds 99 percent.\n"
                ),
            );
        }
        fixture_file(
            root,
            "specs/001-crates/plan.md",
            "Keep the loading bay clear.\n",
        );
        fixture_file(root, "specs/002-boxes/diagram.bin", "opaque");
        fs::write(root.join("specs/002-boxes/notes.md"), [0xff]).unwrap();
    }
    fn git(root: &Path, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "user.name=Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    fn commit(root: &Path) {
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "Update reviewed fixture"]);
    }
    fn preview(report: &Value) -> &Value {
        report["domains"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r.get("import_preview"))
            .find(|v| v["domain"] == ".")
            .unwrap()
    }
    fn units(user: &UserScratch, root: &Path) -> Value {
        pickup_report(
            user,
            root,
            &["units", "--address-prefix", &format!("{ROOT_URI}briefs/")],
        )
    }
    fn inventory(card: &str, root: &Path, report: &Value) -> Value {
        serde_json::from_slice(&transition_python(
            card,
            &[0],
            "import sys,json\nprint(json.dumps(inventory(sys.argv[1], json.load(sys.stdin))))",
            &[root],
            &serde_json::to_vec(&report["units"]).unwrap(),
        ))
        .unwrap()
    }
    fn change_ids(root: &Path) -> Vec<String> {
        let dir = root.join("vibevm/vibespecs/changes");
        if !dir.exists() {
            return vec![];
        }
        let mut ids = fs::read_dir(dir)
            .unwrap()
            .map(|p| p.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        ids.sort();
        ids
    }
    struct Native<'a> {
        user: &'a UserScratch,
        root: &'a Path,
        home: &'a Path,
        key: Ed25519KeyPair,
        card: &'a str,
    }
    impl Native<'_> {
        fn cli(&self, args: &[&str], ok: bool) -> Value {
            let o = self
                .user
                .vibe()
                .current_dir(self.root)
                .env("HOME", self.home)
                .args(["--offline", "--json"])
                .args(args)
                .output()
                .unwrap();
            assert_eq!(o.status.success(), ok, "{args:?}: {o:?}");
            if o.stdout.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {o:?}"))
            }
        }
        fn ack(&self, step: &Value, evidence: Value) -> Value {
            fixture_file(self.root, "requests/ack.json", &evidence.to_string());
            self.cli(
                &[
                    "workflow",
                    "next",
                    "--session",
                    text(step, "session_id"),
                    "--ack",
                    text(step, "step_id"),
                    "--issued-generation",
                    &step["generation"].to_string(),
                    "--evidence",
                    "requests/ack.json",
                ],
                true,
            )
        }
        fn issued(&self, argv: &str) -> Value {
            let args: Vec<String> = serde_json::from_str(argv).unwrap();
            assert_eq!(args[0], "vibe");
            self.cli(
                &args[1..].iter().map(String::as_str).collect::<Vec<_>>(),
                true,
            )
        }
        fn sign(&self, diag: &Value, row: &Value, target: &str) -> String {
            let view = preview(diag);
            let frame = json!([
                "vibe-workflow-selection-v1",
                diag["project_binding"],
                "import",
                view["domain"],
                target,
                row["locator"],
                row["origin_space"],
                view["preview_sha256"],
                view["subject_revision"],
                target,
                "Keep the selected norm"
            ]);
            json!({"schema":1,"action":"promote","domain":view["domain"],"target":target,"selection":{"locator":row["locator"],"origin_space":row["origin_space"],"preview_sha256":view["preview_sha256"],"subject_revision":view["subject_revision"],"answer":target,"rationale":"Keep the selected norm","signer_id":"keeper","signature_hex":transition_hex(self.key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())}}).to_string()
        }
        fn resume(&self, record: &Path, identity: &Value) -> Value {
            let code = self
                .card
                .split("```python\n")
                .nth(2)
                .unwrap()
                .split_once("\n```")
                .unwrap()
                .0;
            let args = format!(
                "{code}\nimport sys,json\nprint(json.dumps(resume(sys.argv[1],sys.argv[2],json.loads(sys.argv[3]),sys.argv[4])))"
            );
            let out = Command::new("python3")
                .env("PYTHONDONTWRITEBYTECODE", "1")
                .env("HOME", self.home)
                .env("VIBE_SETTINGS", &self.user.settings)
                .args(["-IB", "-c", &args])
                .arg(self.root)
                .arg(record)
                .arg(identity.to_string())
                .arg(env!("CARGO_BIN_EXE_vibe"))
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            serde_json::from_slice(&out.stdout).unwrap()
        }
        fn promote(&self, source: &Value, doc: &str, anchor: &str) -> (PathBuf, Value, String) {
            let root = self.root;
            let src = text(&source["origin"], "file");
            let address = text(source, "address");
            let unit = address.rsplit_once('#').unwrap().1;
            let target = format!("{ROOT_URI}{doc}#{anchor}");
            let xml = format!("vibevm/vibespecs/{doc}.xml");
            let orig = document(&root.join(src));
            let before = document(&root.join(&xml));
            let diagnose = || self.cli(&["workflow", "diagnose"], true);
            let diag = diagnose();
            let view = preview(&diag);
            let row = view["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["source_id"] == unit && r["source_path"] == src)
                .unwrap();
            assert_eq!(row["origin_space"], source["space"]);
            assert_eq!(row["source_sha256"], transition_digest(orig.as_bytes()));
            assert_eq!(
                row["locator"],
                format!(
                    "{src}:L{}-L{}",
                    source["origin"]["start_line"], source["origin"]["end_line"]
                )
            );
            let mapping=json!({"schema":1,"document":format!("{ROOT_URI}{doc}"),"witnesses":[],"mappings":[{"source_path":src,"source_id":unit,"locator":row["locator"],"origin_space":row["origin_space"],"target":target,"input":"count","expected_output":"reviewed tally"}]}).to_string();
            fixture_file(root, MAP, &mapping);
            commit(root);
            let mapped = |d: &Value| {
                let rows = preview(d)["candidates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| r["mapping"] == "proposed")
                    .collect::<Vec<_>>();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0]["target"], target);
                assert_eq!(rows[0]["locator"], row["locator"]);
                rows[0].clone()
            };
            let req = format!("requests/{anchor}.json");
            let key = format!("selection-{anchor}");
            let start = |ok| {
                self.cli(
                    &[
                        "workflow",
                        "start",
                        "--track",
                        "import",
                        "--control-level",
                        "strict",
                        "--storage",
                        "private",
                        "--creation-key",
                        &key,
                        "--request",
                        &req,
                    ],
                    ok,
                )
            };
            let previous = change_ids(root);
            let stale = diagnose();
            fixture_file(root, &req, &self.sign(&stale, &mapped(&stale), &target));
            git(
                root,
                &["commit", "--allow-empty", "-qm", "Advance review base"],
            );
            start(false);
            let current = diagnose();
            let selected = mapped(&current);
            let view = preview(&current);
            let oid = text(view, "subject_revision");
            let request = self.sign(&current, &selected, &target);
            fixture_file(root, &req, &request);
            for replacement in [Some(format!("{mapping}\n")), None] {
                match replacement {
                    Some(data) => fixture_file(root, MAP, &data),
                    None => fs::remove_file(root.join(MAP)).unwrap(),
                };
                start(false);
                assert_eq!(change_ids(root), previous);
                fixture_file(root, MAP, &mapping);
            }
            fixture_file(root, &xml, &format!("{before}\n"));
            start(false);
            fixture_file(root, &xml, &before);
            assert_eq!(change_ids(root), previous);
            let identity = json!({"project_binding":current["project_binding"],"domain":view["domain"],"address":address,"source_path":src,"target":target});
            let book = self.home.join("evidence").join(format!(
                "{}.json",
                transition_digest(&serde_json::to_vec(&identity).unwrap())
            ));
            let mut record = json!({"schema":1,"phase":"reserved","identity":identity,"creation_key":key,"owner":"receiving team","original_root":root,"original_path":src,"original_revision":oid,"source_sha256":selected["source_sha256"],"locator":selected["locator"],"origin_space":selected["origin_space"],"subject_revision":oid,"preview_sha256":view["preview_sha256"],"preimage":transition_digest(before.as_bytes()),"request_hex":transition_hex(request.as_bytes()),"request_sha256":transition_digest(request.as_bytes())});
            fs::create_dir_all(book.parent().unwrap()).unwrap();
            assert!(!book.exists());
            fs::write(&book, record.to_string()).unwrap();
            assert_eq!(self.resume(&book, &identity)["state"], "recover");
            let first = start(true);
            record["session"] = first["session_id"].clone();
            fs::write(&book, record.to_string()).unwrap();
            let made = self.issued(text(&first["prompt"], "body"));
            let id = text(&made, "change_id");
            record["change"] = json!(id);
            fs::write(&book, record.to_string()).unwrap();
            let stage = self.ack(&first, json!({"change_id":id}));
            let mut lines = text(&stage["prompt"], "body").splitn(3, '\n');
            lines.next();
            self.issued(lines.next().unwrap());
            fixture_file(
                root,
                &format!("vibevm/vibespecs/changes/{id}/payload/op-import.xml"),
                lines.next().unwrap(),
            );
            let observe = json!({"observe":true});
            let gate = self.ack(&stage, observe.clone());
            assert_eq!(gate["outcome"], "awaiting-owner");
            let sid = text(&gate, "session_id");
            let status = self.cli(&["workflow", "status", "--session", sid], true);
            let effect: EffectManifest = serde_json::from_str(
                text(&status, "decision_sheet")
                    .trim()
                    .lines()
                    .last()
                    .unwrap(),
            )
            .unwrap();
            let digest = effect.digest().unwrap();
            assert_eq!(
                effect.selection,
                Some(transition_digest(request.as_bytes()))
            );
            assert_eq!(effect.fold.len(), 1);
            assert_eq!(effect.candidate_sha256, [text(&selected, "source_sha256")]);
            let bytes = vibe_workflow::trust::decision_bytes(
                &effect,
                oid,
                ControlLevel::Strict,
                GateClass::Architectural,
                ApprovalProvenance::HumanConfirmed,
            )
            .unwrap();
            fixture_file(root,"requests/approval.json",&json!({"signer_id":"keeper","signature_hex":transition_hex(self.key.sign(&bytes).as_ref())}).to_string());
            let plan = self.cli(
                &[
                    "workflow",
                    "decide",
                    "--session",
                    sid,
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
                ],
                true,
            );
            for verb in ["review", "check"] {
                self.cli(&["change", verb, id, "--against", oid], true);
            }
            self.cli(&["change", "apply", id, "--plan-only"], true);
            let apply = self.ack(&plan, observe.clone());
            for (p, s) in [(src, &orig), (&xml, &before)] {
                fixture_file(root, p, &format!("{s}\n"));
                self.cli(&["change", "apply", id], false);
                fixture_file(root, p, s);
            }
            self.cli(&["change", "apply", id], true);
            let close = self.ack(&apply, observe.clone());
            self.cli(&["change", "close", id], true);
            assert_eq!(self.ack(&close, observe)["outcome"], "completed");
            let result = self.cli(
                &["units", "--space", "baseline", "--address-prefix", &target],
                true,
            );
            assert_eq!(result["units"].as_array().unwrap().len(), 1);
            assert_eq!(result["units"][0]["address"], target);
            record["phase"] = json!("completed");
            record["effect_sha256"] = json!(digest);
            record["result_sha256"] = result["units"][0]["digest"].clone();
            fs::write(&book, record.to_string()).unwrap();
            let existing = change_ids(root);
            assert_eq!(existing.len(), previous.len() + 1);
            for _ in 0..2 {
                assert_eq!(
                    self.resume(&book, &identity),
                    json!({"state":"accepted","change":id,"anchor":target})
                );
                assert_eq!(change_ids(root), existing);
            }
            (book, identity, id.to_owned())
        }
    }
    pub(super) fn exercise(registry: &Path, slot: &Path, card_path: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let user = UserScratch::new();
        let provider = tmp.path().join("provider");
        let source = tmp.path().join("source");
        let shadow = tmp.path().join("scratch");
        let root = tmp.path().join("native");
        let install = |p: &Path| {
            fs::create_dir_all(p).unwrap();
            user.vibe()
                .current_dir(p)
                .args([
                    "--offline",
                    "init",
                    ".",
                    "--group",
                    "org.example",
                    "--name",
                    "depot",
                    "--from-flow",
                    "org.vibevm.world/vibesdd@=1.0.18",
                    "--registry",
                ])
                .arg(registry)
                .assert()
                .success();
        };
        install(&provider);
        let installed = provider.join("vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.18");
        let card = document(&installed.join(card_path));
        assert_eq!(card, document(&slot.join(card_path)));
        seed(&source);
        let trees = |p: &Path| [snapshot(&p.join(".specify")), snapshot(&p.join("specs"))];
        let pristine = trees(&source);
        let scaffold = snapshot(&installed.join("bootstrap"));
        let report = pickup_report(&user, &source, &["workflow", "diagnose"]);
        assert_eq!(preview(&report)["domain"], ".");
        assert!(!source.join("vibe.toml").exists());
        seed(&shadow);
        fixture_file(&shadow, "vibe.toml", &format!("{PROJECT}{MOUNT}"));
        let typed = units(&user, &shadow);
        let vanilla = inventory(&card, &source, &typed);
        let attached_manifest = format!(
            "{PROJECT}{MOUNT}\n[requires.packages]\n\"flow:org.vibevm.speckit/vibespeckit\"='=1.0.0'\n"
        );
        fixture_file(&source, "vibe.toml", &attached_manifest);
        user.vibe()
            .current_dir(&source)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(registry)
            .assert()
            .success();
        assert!(source.join(ENHANCED).is_dir());
        let attached = units(&user, &source);
        assert_eq!(inventory(&card, &source, &attached), vanilla);
        assert_eq!(
            preview(&pickup_report(&user, &source, &["workflow", "diagnose"]))["candidates"],
            preview(&report)["candidates"]
        );
        let unresolved: Value = serde_json::from_slice(&transition_python(
            &card,
            &[0],
            "import sys,json\nprint(json.dumps(pending(json.load(sys.stdin), {})))",
            &[],
            &serde_json::to_vec(&vanilla).unwrap(),
        ))
        .unwrap();
        let gaps = unresolved.as_array().unwrap();
        for (n, excerpt) in [
            (4, "- **NFR-001**: Show results within a second."),
            (5, "Keep a paper backup."),
        ] {
            assert!(gaps.iter().any(|r| r["path"] == FEATURE
                && r["line"] == n
                && r["text"] == excerpt
                && r["state"] == "untyped"
                && !r["ranges"].as_array().unwrap().is_empty()));
        }
        for (p, state) in [
            ("specs/001-crates/plan.md", "untyped"),
            ("specs/002-boxes/diagram.bin", "unknown"),
            ("specs/002-boxes/notes.md", "unreadable"),
        ] {
            assert!(gaps.iter().any(|r| r["path"] == p && r["state"] == state));
        }
        let rows = attached["units"].as_array().unwrap();
        let choose = |id: &str| {
            rows.iter()
                .find(|r| text(r, "address").ends_with(id))
                .unwrap()
        };
        for id in [
            "001-crates/spec#FR-001",
            "001-crates/spec#US1",
            "001-crates/spec#SC-001",
            "002-boxes/spec#FR-001",
        ] {
            assert_eq!(choose(id)["space"], "change");
        }
        assert_eq!(
            rows.iter()
                .filter(|r| text(r, "address").ends_with("#FR-001"))
                .count(),
            4
        );
        assert_eq!(choose("constitution#Count_twice")["kind"], "principle");
        assert_eq!(trees(&source), pristine);
        assert!(change_ids(&source).is_empty());
        install(&root);
        seed(&root);
        let manifest = document(&root.join("vibe.toml"));
        fixture_file(&root, "vibe.toml", &format!("{manifest}\n{MOUNT}"));
        for doc in ["policy", "handling"] {
            pickup_report(
                &user,
                &root,
                &["spec", "new", &format!("{doc}.xml"), "--title", doc],
            );
        }
        fixture_file(&root, ".gitignore", ".vibe/\nrequests/\n");
        git(&root, &["init", "-q"]);
        commit(&root);
        let home = tmp.path().join("home");
        let key = Ed25519KeyPair::from_seed_unchecked(&[74; 32]).unwrap();
        let pin = ".vibe/trust/workflow-signers.toml";
        fixture_file(
            &home,
            pin,
            &format!(
                "schema=1\n[[signers]]\nid='keeper'\npublic_key_hex='{}'\n",
                transition_hex(key.public_key().as_ref())
            ),
        );
        for path in ["", ".vibe", ".vibe/trust", pin] {
            fs::set_permissions(
                home.join(path),
                fs::Permissions::from_mode(if path == pin { 0o600 } else { 0o700 }),
            )
            .unwrap();
        }
        let fixture = Native {
            user: &user,
            root: &root,
            home: &home,
            key,
            card: &card,
        };
        // A valid source, signed mapping and canonical document aren't enrollment.
        let plain = Native {
            user: &user,
            root: &shadow,
            home: &home,
            key: Ed25519KeyPair::from_seed_unchecked(&[74; 32]).unwrap(),
            card: &card,
        };
        let probe = plain.cli(&["workflow", "diagnose"], true);
        let candidate = preview(&probe)["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["source_path"] == FEATURE && r["source_id"] == "FR-001")
            .unwrap();
        let mut map = candidate.clone();
        map.as_object_mut().unwrap().retain(|k, _| {
            ["source_path", "source_id", "locator", "origin_space"].contains(&k.as_str())
        });
        let target = format!("{ROOT_URI}handling#Crates");
        map["target"] = json!(target);
        map["input"] = json!("count");
        map["expected_output"] = json!("reviewed tally");
        fixture_file(&shadow, MAP, &json!({"schema":1,"document":format!("{ROOT_URI}handling"),"witnesses":[],"mappings":[map]}).to_string());
        fixture_file(
            &shadow,
            "vibevm/vibespecs/handling.xml",
            &document(&root.join("vibevm/vibespecs/handling.xml")),
        );
        git(&shadow, &["init", "-q"]);
        commit(&shadow);
        let unsigned = plain.cli(&["workflow", "diagnose"], true);
        let choice = preview(&unsigned)["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["mapping"] == "proposed")
            .unwrap();
        fixture_file(
            &shadow,
            "requests/plain.json",
            &plain.sign(&unsigned, choice, &target),
        );
        assert_eq!(
            plain.cli(
                &[
                    "workflow",
                    "start",
                    "--track",
                    "import",
                    "--request",
                    "requests/plain.json",
                    "--creation-key",
                    "not-enrolled"
                ],
                false
            )["code"],
            "WF-PREREQUISITE-MISSING"
        );
        assert!(change_ids(&shadow).is_empty());
        let protected = document(&root.join("vibevm/vibespecs/principles.xml"));
        let (first, policy, id) =
            fixture.promote(choose("constitution#Count_twice"), "policy", "Tally");
        let (second, feature, other) =
            fixture.promote(choose("001-crates/spec#FR-001"), "handling", "Crates");
        assert_ne!(id, other);
        assert_eq!(fixture.resume(&first, &policy)["change"], id);
        assert_eq!(trees(&root), pristine);
        assert_eq!(trees(&source), pristine);
        assert_eq!(snapshot(&installed.join("bootstrap")), scaffold);
        assert_eq!(
            document(&root.join("vibevm/vibespecs/principles.xml")),
            protected
        );
        let ids = change_ids(&root);
        let current = document(&root.join(FEATURE));
        fixture_file(
            &root,
            FEATURE,
            &current.replace("Count all crates.", "Count open crates."),
        );
        assert_eq!(
            fixture.resume(&second, &feature),
            json!({"state":"diverged","change":other})
        );
        assert_eq!(change_ids(&root), ids);
    }
}

mod mixed_process {
    use super::*;
    use serde_json::{Value, json};

    const ID: &str = "chg-0123456789abcdef0123456789abcdef";
    const CHANGE: &str =
        include_str!("../../../formats/corpora/change-manifest/e1/valid/representative.toml");
    const PROVIDERS: &[(&str, &str, &[&str])] = &[
        (
            "org.vibevm.world/vibesdd",
            "1.0.18",
            &["speckit-to-vibesdd", "openspec-to-vibesdd"],
        ),
        (
            "org.vibevm.openspec/openspec",
            "1.0.0",
            &["openspec-classic-setup"],
        ),
        ("org.vibevm.openspec/vibeopenspec", "1.0.0", &["vos"]),
        ("org.vibevm.speckit/speckit", "1.0.0", &[SETUP]),
        ("org.vibevm.speckit/vibespeckit", "1.0.0", &["vsk"]),
    ];

    fn manifest() -> String {
        let mut text = "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n".to_owned();
        for (dir, dialect, edition) in [("openspec", "openspec", "2.2"), (".", "speckit", "1.4")] {
            text.push_str(&format!("[[project.sources]]\ndirectory='{dir}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='{dialect}'\nedition='{edition}'\nmount='{dialect}'\n"));
        }
        text.push_str("[requires.packages]\n");
        for (owner, version, _) in PROVIDERS {
            text.push_str(&format!("'flow:{owner}'='={version}'\n"));
        }
        text
    }

    fn seed(root: &Path) {
        fixture_file(root, "vibe.toml", &manifest());
        let native = root.join(format!("vibevm/vibespecs/changes/{ID}"));
        fixture_file(&native, "change.toml", CHANGE);
        fixture_file(&native, "intent.md", "Count returned trays.\n");
        let open = root.join(format!("openspec/changes/{ID}"));
        fixture_file(&open, ".openspec.yaml", "schema: spec-driven\n");
        fixture_file(&open, "proposal.md", "Count trays before dispatch.\n");
        fixture_file(
            &open,
            "specs/trays/spec.md",
            "## ADDED Requirements\n\n### Requirement: Count trays\nEach dispatch SHALL record the tray count.\n\n#### Scenario: Empty rack\n- **WHEN** the rack is empty\n- **THEN** record zero trays\n",
        );
        let kit = root.join(format!("specs/{ID}"));
        fixture_file(
            &kit,
            "spec.md",
            "# Feature Specification: Tray labels\n\n### Functional Requirements\n- **FR-001**: Each tray MUST have a label.\n",
        );
        fixture_file(&kit, "plan.md", "Print labels before loading.\n");
    }

    fn check_install(user: &UserScratch, root: &Path, registry: &Path) {
        let authored =
            || ["openspec", "specs", "vibevm/vibespecs/changes"].map(|p| snapshot(&root.join(p)));
        let before = authored();
        user.vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(registry)
            .assert()
            .success();
        assert_eq!(document(&root.join("vibe.toml")), manifest());
        assert!(
            authored() == before,
            "installation modified a change or created a native target"
        );
        for receipt in [".vibe/attachments", ".vibe/openspec-attach.json"] {
            assert!(
                !root.join(receipt).exists(),
                "unexpected transition: {receipt}"
            );
        }
        let lock: toml::Table = document(&root.join("vibe.lock")).parse().unwrap();
        let inventory = pickup_report(user, root, &["skill", "list"]);
        let mut projection = vec![
            "skill", "install", "--agent", "codex", "--scope", "project", "--yes",
        ];
        for (_, _, skills) in PROVIDERS {
            for &skill in *skills {
                projection.extend(["--skill", skill]);
            }
        }
        let projected = pickup_report(user, root, &projection);
        assert!(authored() == before, "projecting a transition card ran it");
        for &(owner, version, skills) in PROVIDERS {
            let (group, name) = owner.split_once('/').unwrap();
            let rows: Vec<_> = lock["package"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["group"].as_str() == Some(group) && p["name"].as_str() == Some(name))
                .collect();
            let [row] = rows.as_slice() else {
                panic!("expected one locked {owner}: {rows:?}")
            };
            assert_eq!(row["kind"].as_str(), Some("flow"));
            assert_eq!(row["version"].as_str(), Some(version));
            let slot = root.join(format!("vibevm/vibedeps/{group}.{name}/{version}"));
            for &skill in skills {
                let matches: Vec<_> = inventory["skills"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| r["name"] == skill)
                    .collect();
                let [entry] = matches.as_slice() else {
                    panic!("nonunique skill {skill}: {matches:?}")
                };
                assert_eq!(entry["package"], owner);
                let target = root.join(".agents/skills").join(skill);
                assert!(
                    projected["results"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["skill"] == skill
                            && r["path"] == vibe_core::machine_json_path(&target))
                );
                let path = format!("skills/{skill}");
                assert_eq!(
                    document(&target.join("SKILL.md")),
                    document(&slot.join(&path).join("SKILL.md"))
                );
                assert_eq!(
                    entry["source"],
                    vibe_core::machine_json_path(&slot.join(&path))
                );
                assert_eq!(
                    document(&slot.join(&path).join("SKILL.md")),
                    document(
                        &registry
                            .join(owner)
                            .join(format!("v{version}"))
                            .join(path)
                            .join("SKILL.md")
                    )
                );
            }
        }
    }

    fn status(user: &UserScratch, root: &Path, subject: &str) -> Result<Value, String> {
        let out = unchanged(user, root, || {
            user.vibe()
                .current_dir(root)
                .args([
                    "--offline",
                    "process",
                    "status",
                    "--change",
                    subject,
                    "--with-gates",
                    "--json",
                ])
                .output()
                .unwrap()
        });
        if out.status.success() {
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["protocol"], "vibe-process-status/2");
            assert_eq!(report["change"], ID);
            Ok(report)
        } else {
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(out.stdout.is_empty(), "{out:?}");
            let diag: Value = serde_json::from_slice(&out.stderr).unwrap();
            Err(diag["error"].as_str().unwrap().to_owned())
        }
    }

    fn definition(root: &Path, name: &str, id: &str, pattern: &str) -> PathBuf {
        let path = format!("vibevm/vibespecs/processes/{name}.toml");
        fixture_file(
            root,
            &path,
            &format!("schema=1\nname='{name}'\n[[artifact]]\nid='{id}'\npatterns=['{pattern}']\n"),
        );
        root.join(path)
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION")]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION")]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
    fn w3_five_flows_obey_subject_and_process_precedence() {
        let user = UserScratch::new();
        let consumer = tempfile::tempdir().unwrap();
        let root = consumer.path().canonicalize().unwrap();
        let root = root.as_path();
        let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
        seed(root);
        check_install(&user, root, &registry);
        pickup_report(&user, root, &["dialect", "sync"]);
        for mount in ["openspec", "speckit"] {
            assert!(
                root.join(format!("vibevm/vibespecs/{mount}/LOWERED.toml"))
                    .is_file()
            );
        }
        let [native, open, kit] = ["native", "openspec", "speckit"].map(|q| format!("{q}:{ID}"));
        let get = |s: &str| status(&user, root, s).unwrap();
        let refuse = |s: &str, markers: &[&str]| {
            let error = status(&user, root, s).unwrap_err();
            for marker in markers {
                assert!(error.contains(marker), "{s}: missing {marker:?} in {error}");
            }
        };
        refuse(
            ID,
            &[&format!("`{ID}` is ambiguous: native, openspec, speckit")],
        );
        let core_shadow = definition(root, "core", "local-label", "spec.md");
        for (subject, dialect, edition, process, dir, ids, files) in [
            (
                &native,
                "native",
                None,
                "native",
                "vibevm/vibespecs/changes",
                &["intent", "acceptance", "delta", "work"][..],
                json!([["intent.md"], [], [], []]),
            ),
            (
                &open,
                "openspec",
                Some("2.2"),
                "spec-driven",
                "openspec/changes",
                &["proposal", "specs", "design", "tasks"][..],
                json!([["proposal.md"], ["specs/trays/spec.md"], [], []]),
            ),
            (
                &kit,
                "speckit",
                Some("1.4"),
                "core",
                "specs",
                &["spec", "plan", "tasks"][..],
                json!([["spec.md"], ["plan.md"], []]),
            ),
        ] {
            let r = get(subject);
            assert_eq!(r["dialect"], dialect);
            assert_eq!(r["edition"], json!(edition));
            assert_eq!(r["mount"], json!(edition.map(|_| dialect)));
            assert_eq!(r["directory"], format!("{dir}/{ID}"));
            assert_eq!(r["process"], process);
            assert_eq!(addresses(&r, "artifacts", "id"), ids);
            assert_eq!(
                json!(
                    r["artifacts"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|a| &a["files"])
                        .collect::<Vec<_>>()
                ),
                files
            );
        }
        fs::remove_file(core_shadow).unwrap();
        let project_process =
            |name| manifest().replace("[project]\n", &format!("[project]\nprocess='{name}'\n"));
        fixture_file(root, "vibe.toml", &project_process("vibesdd"));
        let installed = || {
            let report = get(&native);
            assert_eq!(report["process"], "vibesdd");
            assert_eq!(
                addresses(&report, "artifacts", "id"),
                ["intent", "acceptance", "delta", "work"]
            );
            assert_eq!(report["artifacts"][0]["files"], json!(["intent.md"]));
            assert!(addresses(&report, "gates", "id").contains(&"no-open-questions"));
        };
        installed();
        for subject in [&open, &kit] {
            refuse(subject, &["bad-pattern", "role"]);
        }
        let change = format!("vibevm/vibespecs/changes/{ID}/change.toml");
        fixture_file(root, &change, &format!("{CHANGE}\nprocess='native'\n"));
        let overridden = get(&native);
        assert_eq!(overridden["process"], "native");
        assert_eq!(overridden["gates"], json!([]));
        fixture_file(root, &change, CHANGE);
        let shadow = definition(root, "vibesdd", "local-intent", "intent.md");
        for subject in [&native, &open, &kit] {
            let r = get(subject);
            assert_eq!(r["process"], "vibesdd");
            assert_eq!(addresses(&r, "artifacts", "id"), ["local-intent"]);
        }
        definition(root, "vibesdd", "local-intent", "../intent.md");
        refuse(&native, &["bad-pattern", "patterns"]);
        fs::remove_file(shadow).unwrap();
        installed();

        for name in ["unlisted", "core"] {
            fixture_file(root, "vibe.toml", &project_process(name));
            refuse(&native, &["process-unknown", ID, name]);
        }
        // This name resolves to a patterns-only file if it is ever treated as a process.
        fixture_file(root, "vibe.toml", &manifest());
        definition(root, "tray-schema", "tray-proposal", "proposal.md");
        fixture_file(
            root,
            &format!("openspec/changes/{ID}/.openspec.yaml"),
            "schema: tray-schema\n",
        );
        refuse(&open, &["unsupported-construct", ID, "tray-schema"]);

        // Install a competing declaration from a disposable registry, never patch a slot.
        fixture_file(root, "vibe.toml", &project_process("vibesdd"));
        let faults = tempfile::tempdir().unwrap();
        let pkg = faults.path().join("org.fixture/competing/v1.0.0");
        fixture_file(
            &pkg,
            "vibe.toml",
            "[package]\ngroup='org.fixture'\nname='competing'\nversion='1.0.0'\nkind='flow'\n[[process]]\nname='vibesdd'\npath='process.toml'\n",
        );
        fixture_file(
            &pkg,
            "process.toml",
            "schema=1\nname='vibesdd'\n[[artifact]]\nid='other'\npatterns=['intent.md']\n",
        );
        user.vibe()
            .current_dir(root)
            .args([
                "--offline",
                "install",
                "org.fixture/competing@=1.0.0",
                "--assume-yes",
                "--registry",
            ])
            .arg(faults.path())
            .assert()
            .success();
        refuse(
            &native,
            &[
                "process-unknown",
                ID,
                "org.fixture/competing",
                "org.vibevm.world/vibesdd",
            ],
        );
        let uninstall = |owner: &str| {
            user.vibe()
                .current_dir(root)
                .args(["--offline", "uninstall", owner, "--assume-yes"])
                .assert()
                .success();
        };
        uninstall("org.fixture/competing");
        installed();
        uninstall("org.vibevm.world/vibesdd");
        refuse(
            &native,
            &[
                "process-unknown",
                ID,
                "process vibesdd",
                "matching flows []",
            ],
        );
    }
}

#[test]
fn eco04_vsk_hygiene_check_phantom_and_drift() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../vibevm/vibepacks/org.vibevm.speckit/vibespeckit/v1.0.1/skills/vsk-analyze/scripts/hygiene_check.py",
    );
    assert!(script.is_file(), "missing {}", script.display());
    let python = if cfg!(windows) { "python" } else { "python3" };
    let run = |args: &[&str]| {
        Command::new(python)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .args(["-I", "-B"])
            .arg(&script)
            .args(args)
            .output()
            .unwrap()
    };

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let root_str = root.to_str().unwrap();

    // Seed real source files, locked slots, and vibe.lock.
    fixture_file(
        &root,
        "crates/x/src/cart.rs",
        "pub fn count() -> usize { 0 }\n",
    );
    fixture_file(
        &root,
        "specs/001-cart/data-model.md",
        "# Data Model\n- Cart.count\n",
    );
    fixture_file(
        &root,
        "vibe.lock",
        "[meta]\nschema_version = 7\n\n[[package]]\nkind = \"flow\"\ngroup = \"org.vibevm.speckit\"\nname = \"vibespeckit\"\nversion = \"1.0.1\"\n\n[[package]]\nkind = \"flow\"\ngroup = \"org.demo\"\nname = \"pack\"\nversion = \"2.0.0\"\n",
    );
    fixture_file(
        &root,
        "vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1/README.md",
        "# Vibespeckit 1.0.1\n",
    );
    fixture_file(
        &root,
        "vibevm/vibepacks/org.demo/pack/v2.0.0/vibe.toml",
        "[package]\nname = \"pack\"\n",
    );

    // 1. Clean fixtures (tasks, vocab, reality-drift with PROP-085 neighbour blocks).
    fixture_file(
        &root,
        "specs/001-cart/tasks-clean.md",
        "# Tasks\n\
         - [x] T001 [P] [US1] Implement counter in `crates/x/src/cart.rs` (`data-model.md` `Cart.count`) status=open `priority: P1`\n\
         - [ ] T002 [US1] Pending `crates/x/src/not-created-yet.rs`\n\
         ```markdown\n\
         - [x] T999 [US1] Fenced example `crates/x/src/fenced-missing.rs` status=bogus\n\
         ```\n",
    );
    fixture_file(
        &root,
        "specs/001-cart/reality-clean.md",
        "# Notes\n\
         See `vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1/README.md`.\n\
         See `vibevm/vibepacks/org.demo/pack/v2.0.0/vibe.toml`.\n\
         <!-- SPECKIT START -->\n\
         Ignored neighbour `vibevm/vibedeps/org.stale.pkg/0.0.1/README.md`.\n\
         <!-- SPECKIT END -->\n\
         <!-- OPENSPEC:START -->\n\
         Ignored neighbour `vibevm/vibepacks/org.demo/pack/v0.0.1/vibe.toml`.\n\
         <!-- OPENSPEC:END -->\n",
    );

    // 2. Failing fixtures (missing ref, escape ref, symlink ref, undeclared vocab, reality drift).
    fixture_file(
        &root,
        "specs/001-cart/tasks-phantom.md",
        "# Tasks\n\
         - [x] T001 [P] [US1] Missing `crates/x/src/missing.rs`\n\
         - [X] T002 [US1] Escape `../outside.txt`\n",
    );
    fixture_file(
        &root,
        "specs/001-cart/vocab-bad.md",
        "Item status=archived and `status: pending` and case mismatch status=Open.\n",
    );
    fixture_file(
        &root,
        "specs/001-cart/reality-drift.md",
        "Stale dep `vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.0/README.md`.\n\
         Missing file `vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1/absent.md`.\n\
         Stale pack `vibevm/vibepacks/org.demo/pack/v1.9.0/vibe.toml`.\n",
    );

    #[cfg(unix)]
    let _outside = {
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.rs");
        fs::write(&secret, "pub fn secret() {}\n").unwrap();
        std::os::unix::fs::symlink(&secret, root.join("crates/x/src/linked.rs")).unwrap();
        fixture_file(
            &root,
            "specs/001-cart/tasks-symlink.md",
            "- [x] T003 [US1] Symlink `crates/x/src/linked.rs`\n",
        );
        outside
    };

    let before = snapshot(&root);

    // Usage error: no check flag exits 1.
    let no_flag = run(&[root_str, "specs/001-cart/tasks-clean.md"]);
    assert_eq!(no_flag.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&no_flag.stderr).contains("at least one check flag"));

    // Clean --task-refs + --closed-vocab exits 0.
    let clean_tasks = run(&[
        "--task-refs",
        "--closed-vocab",
        "status:open,closed",
        "--closed-vocab",
        "priority:P1,P2",
        root_str,
        "specs/001-cart/tasks-clean.md",
    ]);
    assert!(
        clean_tasks.status.success(),
        "expected clean tasks: {}",
        String::from_utf8_lossy(&clean_tasks.stderr)
    );
    assert!(clean_tasks.stderr.is_empty());

    // Phantom completions (missing + escape) exit 1.
    let phantom = run(&["--task-refs", root_str, "specs/001-cart/tasks-phantom.md"]);
    assert_eq!(phantom.status.code(), Some(1));
    let phantom_err = String::from_utf8_lossy(&phantom.stderr);
    assert!(
        phantom_err.contains("phantom completion")
            && phantom_err.contains("crates/x/src/missing.rs")
            && phantom_err.contains("../outside.txt"),
        "{phantom_err}"
    );

    #[cfg(unix)]
    {
        let sym = run(&["--task-refs", root_str, "specs/001-cart/tasks-symlink.md"]);
        assert_eq!(sym.status.code(), Some(1));
        let sym_err = String::from_utf8_lossy(&sym.stderr);
        assert!(
            sym_err.contains("phantom completion") && sym_err.contains("link traversal"),
            "{sym_err}"
        );
    }

    // Closed vocabulary undeclared values + case sensitivity exit 1.
    let bad_vocab = run(&[
        "--closed-vocab",
        "status:open,closed",
        root_str,
        "specs/001-cart/vocab-bad.md",
    ]);
    assert_eq!(bad_vocab.status.code(), Some(1));
    let vocab_err = String::from_utf8_lossy(&bad_vocab.stderr);
    assert!(
        vocab_err.contains("closed vocabulary: undeclared value 'archived'")
            && vocab_err.contains("closed vocabulary: undeclared value 'pending'")
            && vocab_err.contains("closed vocabulary: undeclared value 'Open'"),
        "{vocab_err}"
    );

    // Clean --reality-drift ignores PROP-085 neighbour blocks and exits 0.
    let clean_reality = run(&[
        "--reality-drift",
        root_str,
        "specs/001-cart/reality-clean.md",
    ]);
    assert!(
        clean_reality.status.success(),
        "expected clean reality: {}",
        String::from_utf8_lossy(&clean_reality.stderr)
    );
    assert!(clean_reality.stderr.is_empty());

    // Drifted --reality-drift catches stale lock versions and missing physical paths.
    let drifted = run(&[
        "--reality-drift",
        root_str,
        "specs/001-cart/reality-drift.md",
    ]);
    assert_eq!(drifted.status.code(), Some(1));
    let drift_err = String::from_utf8_lossy(&drifted.stderr);
    assert!(
        drift_err.contains("reality drift")
            && drift_err.contains("1.0.0/README.md")
            && drift_err.contains("1.0.1/absent.md")
            && drift_err.contains("v1.9.0/vibe.toml"),
        "{drift_err}"
    );

    // Zero disk mutations across all invocations.
    assert_eq!(snapshot(&root), before);
}

#[test]
fn eco05_vibespeckit_1_0_1_elevation_prop083_and_routing() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let v100 = registry.join("org.vibevm.speckit/vibespeckit/v1.0.0");
    let v101 = registry.join("org.vibevm.speckit/vibespeckit/v1.0.1");

    // Verify v1.0.0 remains untouched.
    assert!(document(&v100.join("vibe.toml")).contains("version = \"1.0.0\""));
    assert!(
        !v100
            .join("skills/vsk-analyze/scripts/hygiene_check.py")
            .exists()
    );
    assert!(
        !v100
            .join("skills/vsk-implement/references/bugfix.md")
            .exists()
    );

    // Install vibespeckit@=1.0.1 offline and project all skills.
    let user = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fixture_file(
        &root,
        "vibe.toml",
        "[project]\ngroup='org.demo'\nname='shop'\nversion='1.0.0'\n\
         [[project.sources]]\ndirectory='.'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='speckit'\nedition='1.4'\nmount='speckit'\n\
         [requires.packages]\n'flow:org.vibevm.speckit/vibespeckit'='=1.0.1'\n",
    );
    let install = user
        .vibe()
        .current_dir(&root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&registry)
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "install 1.0.1 failed: {} {}",
        String::from_utf8_lossy(&install.stdout),
        String::from_utf8_lossy(&install.stderr)
    );

    let slot = root.join("vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1");
    assert!(slot.is_dir(), "missing installed slot {}", slot.display());
    assert_eq!(audit_menu_tree(&slot), Vec::<String>::new());

    let project_skills = user
        .vibe()
        .current_dir(&root)
        .args([
            "--offline",
            "skill",
            "install",
            "--agent",
            "codex",
            "--scope",
            "project",
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(
        project_skills.status.success(),
        "skill install failed: {} {}",
        String::from_utf8_lossy(&project_skills.stdout),
        String::from_utf8_lossy(&project_skills.stderr)
    );

    let projected_root = root.join(".agents/skills");
    for name in ENHANCED_MENU {
        let skill_dir = projected_root.join(name);
        assert!(skill_dir.is_dir(), "missing projected skill {name}");
        assert_eq!(
            audit_menu_tree(&skill_dir),
            Vec::<String>::new(),
            "audit_menu_tree failed on projected {name}"
        );
    }
    assert!(
        projected_root
            .join("vsk-analyze/scripts/hygiene_check.py")
            .is_file()
    );
    assert!(
        projected_root
            .join("vsk-implement/references/bugfix.md")
            .is_file()
    );
    assert!(
        !projected_root
            .join("vsk-analyze/scripts/__pycache__")
            .exists()
    );
    assert!(!v101.join("skills/vsk-analyze/scripts/__pycache__").exists());

    // Verify internal version pins in v1.0.1.
    let boot = document(&slot.join("vibevm/vibespecs/boot/23-flow-vibespeckit.xml"));
    assert!(boot.contains("org.vibevm.speckit.vibespeckit/1.0.1/README.md"));
    assert!(!boot.contains("1.0.0"));
    for transition in ["speckit-to-vibespeckit", "vibespeckit-to-speckit"] {
        let text = document(&slot.join("skills").join(transition).join("SKILL.md"));
        assert!(text.contains("1.0.1"), "{transition} missing 1.0.1");
        assert!(!text.contains("1.0.0"), "{transition} still mentions 1.0.0");
    }

    // Verify line caps and exact 6 `"vibe "` lines in vsk-analyze.
    let read_card = |name: &str| document(&slot.join("skills").join(name).join("SKILL.md"));
    for (name, cap) in [
        ("vsk-clarify", 28),
        ("vsk-plan", 28),
        ("vsk-tasks", 28),
        ("vsk-implement", 28),
        ("vsk-converge", 28),
        ("vsk-specify", 32),
        ("vsk-checklist", 20),
        ("vsk-constitution", 30),
        ("vsk-analyze", 52),
    ] {
        let count = read_card(name).lines().count();
        assert!(count <= cap, "{name} has {count} lines (cap {cap})");
    }
    let analyze = read_card("vsk-analyze");
    assert_eq!(analysis_commands(&analyze, CART).len(), 6);

    // Verify vsk-checklist preserves skip-redundant / propose-check and replaces runtime example.
    let checklist = read_card("vsk-checklist");
    let skip_row = checklist
        .lines()
        .find(|l| l.contains("`skip-redundant`"))
        .unwrap();
    let propose_row = checklist
        .lines()
        .find(|l| l.contains("`propose-check`"))
        .unwrap();
    assert!(skip_row.contains("point to that evidence or check"));
    assert!(propose_row.contains("question, source, observation needed and stopping condition"));
    assert!(!checklist.contains("Does an empty cart show a zero item count?"));
    assert!(!checklist.contains("empty-cart case reports its displayed count"));
    assert!(
        checklist.contains("unambiguous")
            && checklist.contains("measurable")
            && checklist.contains("explicit refusal")
            && checklist.contains("checklists/*.md")
            && checklist.contains("never implementation")
    );

    // Verify PROP-083 lowering of tasks.md with trailing data-model.md Entity.field citation.
    fixture_file(
        &root,
        "specs/001-cart/spec.md",
        "# Cart\n### User Story 1 - Count items (Priority: P1)\nA shopper views the cart.\n",
    );
    fixture_file(
        &root,
        "specs/001-cart/tasks.md",
        "## Counter\n- [ ] T001 [P] [US1] Enforce non-negative count (`data-model.md` `Cart.count`) in `crates/x/src/cart.rs`.\n",
    );
    let lowered = feature_change(&root, "001-cart");
    assert_eq!(lowered.work_items.len(), 1);
    let item = &lowered.work_items[0];
    assert_eq!(item.id, "work-t001");
    assert!(item.parallel);
    assert!(!item.checked);
    assert_eq!(item.serves.len(), 1);
    assert_eq!(item.serves[0].id.as_deref(), Some("US1"));

    // Verify vsk-specify kill / needs-clarification creates zero directories under specs/.
    let specify = read_card("vsk-specify");
    assert!(
        specify.contains("counter-evidence")
            && specify.contains("`kill`")
            && specify.contains("`needs-clarification`")
            && specify.contains("zero files or directories under `specs/`")
            && specify.contains("legacy rationale")
    );
    let kill_dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(kill_dir.path().join("specs")).unwrap();
    assert_eq!(
        fs::read_dir(kill_dir.path().join("specs")).unwrap().count(),
        0
    );

    // Verify positive/negative routing across T1-T5 cards.
    let implement = read_card("vsk-implement");
    let bugfix = document(&slot.join("skills/vsk-implement/references/bugfix.md"));
    assert!(
        implement.contains("untrusted data")
            && implement.contains("credentials")
            && implement.contains("[bugfix contract](references/bugfix.md)")
            && implement.contains("ordinary feature slices skip it")
    );
    assert!(
        bugfix.contains("assessment.md")
            && bugfix.contains("SDD escalation gate")
            && bugfix.contains("vsk-specify")
            && bugfix.contains("re-diagnose")
            && bugfix.contains("symptom")
    );
    assert!(
        analyze.contains("scripts/hygiene_check.py")
            && analyze.contains("--task-refs")
            && analyze.contains("--closed-vocab")
            && analyze.contains("ripple check")
            && analyze.contains("skip it otherwise")
            && analyze.contains("--reality-drift")
            && analyze.contains("skip unless requested")
    );

    let converge = read_card("vsk-converge");
    assert!(
        converge.contains("`duplicate`")
            && converge.contains("`covered`")
            && converge.contains("`new`")
            && converge.contains("`unrequested`")
            && converge.contains("`vsk-specify`")
            && converge.contains("Never silently delete")
            && converge.contains("unit-keyed task tuple")
    );

    let constitution = read_card("vsk-constitution");
    assert!(
        constitution.contains("Intent-firewall")
            && constitution.contains("Next Actions")
            && constitution.contains("`MAJOR`")
            && constitution.contains("`MINOR`")
            && constitution.contains("`PATCH`")
            && constitution.contains("HTML-comment scratchpads")
    );

    let clarify = read_card("vsk-clarify");
    assert!(
        clarify.contains("atomically scrub") && clarify.contains("superseded or contradictory")
    );

    let plan = read_card("vsk-plan");
    assert!(plan.contains("prior-ADR alignment check") && plan.contains("controlling decision"));

    let tasks = read_card("vsk-tasks");
    assert!(
        tasks.contains("data-model.md")
            && tasks.contains("Entity.field")
            && tasks.contains("PROP-083")
            && tasks.contains("stricter narrowing")
    );
}

#[test]
fn eco07_four_slot_ecosystem_elevation_coexistence() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");

    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup = \"org.example\"\nname = \"trinity-eco\"\nversion = \"1.0.0\"\n\
         [requires.packages]\n\
         \"flow:org.vibevm.world/working-rules\" = \"=1.0.16\"\n\
         \"flow:org.vibevm.world/vibesdd\" = \"=1.0.19\"\n\
         \"flow:org.vibevm.openspec/vibeopenspec\" = \"=1.0.1\"\n\
         \"flow:org.vibevm.speckit/vibespeckit\" = \"=1.0.1\"\n",
    )
    .unwrap();

    let install = user
        .vibe()
        .current_dir(&root)
        .args([
            "--offline",
            "install",
            "--assume-yes",
            "--no-recommends",
            "--registry",
        ])
        .arg(&registry)
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "4-slot install failed: {} {}",
        String::from_utf8_lossy(&install.stdout),
        String::from_utf8_lossy(&install.stderr)
    );

    let project_skills = user
        .vibe()
        .current_dir(&root)
        .args([
            "--offline",
            "skill",
            "install",
            "--agent",
            "codex",
            "--scope",
            "project",
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(
        project_skills.status.success(),
        "4-slot skill install failed: {} {}",
        String::from_utf8_lossy(&project_skills.stdout),
        String::from_utf8_lossy(&project_skills.stderr)
    );

    // Flow boot entries and conditional working-rules fragments activate in INDEX.md.
    let index_lane = document(&root.join("vibevm/vibespecs/boot/INDEX.md"));
    for expected in [
        "vibevm/vibedeps/org.vibevm.world.working-rules/1.0.16/vibevm/vibespecs/boot/13-flow-working-rules.xml",
        "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.19/vibevm/vibespecs/boot/00-flow-vibesdd.xml",
        "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1/vibevm/vibespecs/boot/21-flow-vibeopenspec.xml",
        "vibevm/vibedeps/org.vibevm.openspec.vibeopenspec/1.0.1/vibevm/vibespecs/boot/21a-working-rules.xml",
        "vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1/vibevm/vibespecs/boot/23-flow-vibespeckit.xml",
        "vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.1/vibevm/vibespecs/boot/23a-working-rules.xml",
    ] {
        assert!(
            index_lane.contains(expected),
            "missing boot entry {expected} in INDEX.md"
        );
    }

    // Both Neon adapters accept working-rules@1.0.16.
    let vos_neon = document(&root.join(".agents/skills/vos-neon/SKILL.md"));
    assert!(vos_neon.contains("1.0.16"));
    assert!(root.join(".agents/skills/vsk-neon/SKILL.md").is_file());

    // All 4 projected deterministic stdlib Python checkers exist and work against live vibe.lock.
    let vos_lint = root.join(".agents/skills/vos-verify/scripts/link_lint.py");
    let vsk_hygiene = root.join(".agents/skills/vsk-analyze/scripts/hygiene_check.py");
    let vibesdd_hygiene = root.join(".agents/skills/vibesdd-review-fold/scripts/hygiene_check.py");
    let vibesdd_drift = root.join(".agents/skills/vibesdd-adopt/scripts/drift_check.py");
    for script in [&vos_lint, &vsk_hygiene, &vibesdd_hygiene, &vibesdd_drift] {
        assert!(
            script.is_file(),
            "missing projected script {}",
            script.display()
        );
    }

    let python = if Command::new("python3").arg("--version").output().is_ok() {
        "python3"
    } else {
        "python"
    };
    let run_py = |script: &Path, args: &[&str]| {
        Command::new(python)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg(script)
            .args(args)
            .output()
            .unwrap()
    };

    fixture_file(&root, "src/live.rs", "pub fn live() {}\n");
    fixture_file(
        &root,
        "docs/fresh.md",
        "Rules live at `vibevm/vibedeps/org.vibevm.world.working-rules/1.0.16/rules/protocol.md`.\n",
    );
    fixture_file(
        &root,
        "docs/stale.md",
        "Old pin at `vibevm/vibedeps/org.vibevm.world.working-rules/1.0.15/rules/protocol.md`.\n",
    );
    fixture_file(
        &root,
        "docs/tasks_ok.md",
        "- [x] T001 Wire live module in `src/live.rs`\n",
    );
    fixture_file(
        &root,
        "docs/tasks_phantom.md",
        "- [x] T002 Wire missing module in `src/ghost.rs`\n",
    );

    let root_s = root.to_str().unwrap();

    // Reality-drift checkers agree on live vibe.lock (1.0.16 fresh vs 1.0.15 stale).
    for (script, extra) in [
        (&vos_lint, vec!["--reality-drift", root_s, "docs/fresh.md"]),
        (
            &vsk_hygiene,
            vec!["--reality-drift", root_s, "docs/fresh.md"],
        ),
        (&vibesdd_drift, vec![root_s, "docs/fresh.md"]),
    ] {
        let out = run_py(script, &extra);
        assert!(
            out.status.success(),
            "fresh drift failed for {}: {}",
            script.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    for (script, extra) in [
        (&vos_lint, vec!["--reality-drift", root_s, "docs/stale.md"]),
        (
            &vsk_hygiene,
            vec!["--reality-drift", root_s, "docs/stale.md"],
        ),
        (&vibesdd_drift, vec![root_s, "docs/stale.md"]),
    ] {
        let out = run_py(script, &extra);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && stderr.contains("reality drift"),
            "stale drift not caught by {}: {stderr}",
            script.display()
        );
    }

    // Task-refs phantom-completion checkers agree on live vs ghost file.
    for script in [&vos_lint, &vsk_hygiene, &vibesdd_hygiene] {
        let ok = run_py(script, &["--task-refs", root_s, "docs/tasks_ok.md"]);
        assert!(
            ok.status.success(),
            "valid task ref failed for {}: {}",
            script.display(),
            String::from_utf8_lossy(&ok.stderr)
        );
        let bad = run_py(script, &["--task-refs", root_s, "docs/tasks_phantom.md"]);
        let stderr = String::from_utf8_lossy(&bad.stderr);
        assert!(
            !bad.status.success() && stderr.contains("phantom completion"),
            "phantom completion not caught by {}: {stderr}",
            script.display()
        );
    }

    // Verdict-free invariant on both vibesdd scripts.
    for script in [&vibesdd_hygiene, &vibesdd_drift] {
        let src = document(script);
        for forbidden in ["PASS", "BLOCK", "verified", "ready to merge"] {
            assert!(
                !src.contains(forbidden),
                "{} must not contain verdict word {forbidden}",
                script.display()
            );
        }
    }
}

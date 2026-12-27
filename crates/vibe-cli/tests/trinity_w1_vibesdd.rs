//! Exercise VibeSDD as an offline consumer, not as the registry host.
#![deny(unsafe_code)]
mod foreign_consent;
use foreign_consent::ConsentCommand;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use vibe_test_support::UserScratch;

#[path = "trinity_w1_vibesdd/bridge.rs"]
mod bridge;
#[cfg(unix)]
#[path = "trinity_w1_vibesdd/promotion.rs"]
mod promotion;
#[path = "trinity_w1_vibesdd/routes.rs"]
mod routes;

const PACKAGE: &str = "org.vibevm.sdd/vibesdd";
const SLOT: &str = "vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15";
const SKILLS: [&str; 6] = [
    "vibesdd-change",
    "vibesdd-build",
    "vibesdd-review-fold",
    "vibesdd-inspect",
    "vibesdd-adopt",
    "vibe-workflow-driver",
];
const TRANSITION_SKILLS: [&str; 2] = ["openspec-to-vibesdd", "speckit-to-vibesdd"];

struct Consumer {
    project: TempDir,
    user: UserScratch,
    registry: PathBuf,
}

impl Consumer {
    fn new() -> Self {
        Self {
            project: TempDir::new().unwrap(),
            user: UserScratch::new(),
            registry: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../vibevm/vibepacks")
                .canonicalize()
                .unwrap(),
        }
    }

    fn install() -> Self {
        let consumer = Self::new();
        fs::write(
            consumer.root().join("vibe.toml"),
            r#"[project]
group = "org.example"
name = "consumer"
version = "1.0.0"
[requires.packages]
"flow:org.vibevm.sdd/vibesdd" = "=1.0.15"
"#,
        )
        .unwrap();
        consumer
            .command()
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&consumer.registry)
            .assert()
            .success();
        consumer
    }

    fn root(&self) -> &Path {
        self.project.path()
    }

    fn command(&self) -> assert_cmd::Command {
        let mut command = self.user.vibe();
        command.current_dir(self.root());
        command
    }

    fn project_skills(&self) -> serde_json::Value {
        let result = self
            .command()
            .args([
                "--json", "skill", "install", "--agent", "claude", "--scope", "project", "--yes",
            ])
            .approve()
            .assert()
            .success();
        serde_json::from_slice(&result.get_output().stdout).unwrap()
    }
}

fn table(path: PathBuf) -> toml::Table {
    fs::read_to_string(path).unwrap().parse().unwrap()
}

fn assert_status_first(slot: &Path, file: &str) {
    let guide = fs::read_to_string(slot.join(file)).unwrap();
    let first_start = [
        "start a track",
        "workflow-driver.sh ",
        "workflow start --track",
        "creation key",
    ]
    .iter()
    .filter_map(|s| guide.find(s))
    .min()
    .expect("missing track instructions");
    let inspection = &guide[..first_start];
    assert!(
        inspection.contains("`vibe workflow diagnose`") && inspection.contains("vibesdd-inspect"),
        "{file}: expected a session-free inspection route before starting a track"
    );
}

#[test]
fn w1_slot_projects_six() {
    let consumer = Consumer::install();
    let lock = table(consumer.root().join("vibe.lock"));
    let mut locked = lock["package"].as_array().unwrap().iter().filter(|row| {
        row["kind"].as_str() == Some("flow")
            && row["group"].as_str() == Some("org.vibevm.sdd")
            && row["name"].as_str() == Some("vibesdd")
    });
    assert_eq!(locked.next().unwrap()["version"].as_str(), Some("1.0.15"));
    assert!(locked.next().is_none());

    let slot = consumer.root().join(SLOT);
    let manifest = table(slot.join("vibe.toml"));
    assert_eq!(
        manifest["compatibility"]["min_vibe_version"].as_str(),
        Some("1.0.15")
    );
    let requirements = manifest["requires"]["packages"].as_table().unwrap();
    assert_eq!(requirements.len(), 1);
    assert_eq!(
        requirements["flow:org.vibevm.world/git-practices"].as_str(),
        Some("=1.0.13")
    );
    let strings = |values: &[&str]| toml::Value::try_from(values).unwrap();
    assert_eq!(
        manifest["recommends"]["packages"],
        strings(&["org.vibevm.sdd/quickplan@1.0.15"])
    );
    let declarations = manifest["skill"].as_array().unwrap();
    let expected_skills: BTreeSet<_> = SKILLS.into_iter().chain(TRANSITION_SKILLS).collect();
    assert_eq!(declarations.len(), expected_skills.len());
    assert_eq!(
        declarations
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect::<BTreeSet<_>>(),
        expected_skills
    );
    let driver = declarations
        .iter()
        .find(|s| s["name"].as_str() == Some("vibe-workflow-driver"))
        .unwrap();
    assert_eq!(driver["include"], strings(&["SKILL.md", "references/*.md"]));

    for file in ["README.md", "bootstrap/workflow-driver.md"] {
        assert_status_first(&slot, file);
    }
    let boot = manifest["boot_snippet"]["source"].as_str().unwrap();
    assert_eq!(boot, "vibevm/vibespecs/boot/00-flow-vibesdd.xml");
    assert!(slot.join(boot).is_file());
    let provider = consumer.registry.join(PACKAGE);
    let historical = consumer.registry.join("org.vibevm.world/vibesdd");
    for file in [
        "bootstrap/principles.xml",
        "vibevm/vibespecs/processes/vibesdd.toml",
    ] {
        assert_eq!(
            fs::read(slot.join(file)).unwrap(),
            fs::read(historical.join("v1.0.15").join(file)).unwrap(),
            "changed {file}"
        );
    }
    let report = consumer.project_skills();
    let results = report["results"].as_array().unwrap();
    let projected = consumer.root().join(".claude/skills");
    for row in declarations {
        let name = row["name"].as_str().unwrap();
        assert!(
            results.iter().any(|r| r["skill"] == name),
            "missing projection result: {name}"
        );
        let file = projected.join(name).join("SKILL.md");
        let expected = provider
            .join("v1.0.15")
            .join(row["path"].as_str().unwrap())
            .join("SKILL.md");
        assert_eq!(
            fs::read(file).unwrap(),
            fs::read(expected).unwrap(),
            "wrong projected skill: {name}"
        );
    }
    let recipe = fs::read_to_string(projected.join("vibe-workflow-driver/SKILL.md")).unwrap();
    assert!(recipe.contains(&format!("bash {SLOT}/bootstrap/workflow-driver.sh")));
}

fn section<'a>(card: &'a str, heading: &str) -> &'a str {
    let (_, rest) = card.split_once(&format!("\n{heading}\n")).unwrap();
    let level = heading.split_once(' ').unwrap().0;
    rest.split_once(&format!("\n{level} "))
        .map_or(rest, |(s, _)| s)
}

fn examples(section: &str) -> Vec<&str> {
    section
        .split("```")
        .skip(1)
        .step_by(2)
        .flat_map(|s| s.trim().lines())
        .collect()
}

fn run_example(c: &Consumer, line: &str, id: &str) -> serde_json::Value {
    let example = vibe_doc::examples::command::parse(line).unwrap();
    assert_eq!(example.program, vibe_doc::examples::command::Program::Vibe);
    let args = example
        .args
        .iter()
        .map(|arg| if arg == "ID" { id } else { arg });
    let result = c
        .command()
        .args(["--offline", "--json"])
        .args(args)
        .assert()
        .success();
    serde_json::from_slice(&result.get_output().stdout).unwrap()
}

// Keep both the relative names and their bytes: a second change or sidecar is a difference too.
fn project_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(root).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

// Walk parsed links, not just slash-containing paths from the CLI warning scan.
fn flagship_links(file: &Path, text: &str) -> Vec<PathBuf> {
    use vibe_specdoc::commonmark::{CommonMarkDoc, NodeKind};
    CommonMarkDoc::parse(text)
        .nodes()
        .iter()
        .filter_map(|node| match &node.kind {
            NodeKind::Link { destination, .. } | NodeKind::Image { destination, .. } => {
                let path = destination.split(['#', '?']).next().unwrap();
                if path.is_empty() || path.contains(':') || path.starts_with("//") {
                    return None;
                }
                assert!(Path::new(path).is_relative(), "{}: {path}", file.display());
                Some(
                    file.parent()
                        .unwrap()
                        .join(path)
                        .canonicalize()
                        .unwrap_or_else(|e| {
                            panic!("{} links to {destination}: {e}", file.display())
                        }),
                )
            }
            _ => None,
        })
        .collect()
}

fn audit_flagship_tree(root: &Path, source: &Path, driver: bool) {
    let files = project_files(root);
    let expected = project_files(source);
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "{}",
        root.display()
    );
    let mut links = BTreeMap::new();
    let mut classification_tables = Vec::new();
    for (rel, bytes) in &files {
        let file = root.join(rel);
        assert!(bytes == &expected[rel], "wrong bytes: {}", file.display());
        if rel.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let text = std::str::from_utf8(bytes).unwrap();
        for forbidden in [
            "vcode",
            "lingam",
            "Astra",
            "Fable",
            "Opus",
            "--lang ru",
            "/home/",
            "/tmp/",
        ] {
            assert!(!text.contains(forbidden), "{}: {forbidden}", file.display());
        }
        for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
            assert!(
                !matches!(word.as_bytes(), [b'm', b'1'..=b'9'] | b"m10"),
                "{}: {word}",
                file.display()
            );
        }
        for line in text
            .lines()
            .filter(|line| line.trim_start().starts_with("| Code-backed behavior |"))
        {
            classification_tables.push((file.canonicalize().unwrap(), line.to_owned()));
        }
        links.insert(file.canonicalize().unwrap(), flagship_links(&file, text));
    }
    if driver {
        let entry = root.join("SKILL.md").canonicalize().unwrap();
        let classification = root
            .join("references/classification.md")
            .canonicalize()
            .unwrap();
        assert_eq!(classification_tables.len(), 1, "{classification_tables:?}");
        assert_eq!(classification_tables[0].0, classification);
        for track in ["bridge", "upgrade", "deslop", "import", "adopt"] {
            let card = root
                .join(format!("references/{track}.md"))
                .canonicalize()
                .unwrap();
            assert!(
                links[&entry].contains(&card),
                "driver does not link to {track}"
            );
            assert_eq!(
                links[&card]
                    .iter()
                    .filter(|p| **p == classification)
                    .count(),
                1,
                "{track}"
            );
        }
    } else {
        assert!(
            classification_tables.is_empty(),
            "{classification_tables:?}"
        );
    }
}

#[test]
fn w1_flagship_contrasts() {
    use vibe_mcp::agents::{Agent, Scope};
    let c = Consumer::new();
    let pins = [
        ("vibesdd", "1.0.15"),
        ("bounded", "1.0.15"),
        ("quickplan", "1.0.15"),
    ];
    let mut manifest = String::from(
        "[project]\ngroup = 'org.example'\nname = 'consumer'\nversion = '1.0.0'\nprocess = 'vibesdd'\n[requires.packages]\n",
    );
    for (name, version) in pins {
        manifest.push_str(&format!("'flow:org.vibevm.sdd/{name}' = '={version}'\n"));
    }
    fs::write(c.root().join("vibe.toml"), manifest).unwrap();
    c.command()
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();
    let lock = table(c.root().join("vibe.lock"));
    for (name, version) in pins {
        let versions: Vec<_> = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                p["kind"].as_str() == Some("flow")
                    && p["group"].as_str() == Some("org.vibevm.sdd")
                    && p["name"].as_str() == Some(name)
            })
            .map(|p| p["version"].as_str().unwrap())
            .collect();
        assert_eq!(versions, [version], "{name}");
    }
    let output = c
        .command()
        .args([
            "--json", "skill", "install", "--agent", "all", "--scope", "project", "--yes",
        ])
        .approve()
        .assert()
        .success();
    let report: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    let (flagship, other): (Vec<_>, Vec<_>) = report["unresolved_references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["skill"].as_str().unwrap(),
                r["file"].as_str().unwrap(),
                r["reference"].as_str().unwrap(),
            )
        })
        .partition(|(skill, _, _)| SKILLS.contains(skill));
    eprintln!("Other providers' unresolved references (skill, file, reference): {other:?}");
    let results = report["results"].as_array().unwrap();
    assert!(
        results
            .iter()
            .any(|r| r["skill"] == "steward-status" && r["status"] == "created")
    );
    let slot = c.root().join(SLOT);
    let manifest = table(slot.join("vibe.toml"));
    for name in SKILLS {
        let declaration = manifest["skill"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"].as_str() == Some(name))
            .unwrap();
        let source = slot.join(declaration["path"].as_str().unwrap());
        let mut audited = BTreeSet::new();
        for agent in Agent::ALL {
            let mut matching = results
                .iter()
                .filter(|r| r["skill"] == name && r["agent"] == agent.as_str());
            let row = matching
                .next()
                .unwrap_or_else(|| panic!("missing {agent:?} result for {name}"));
            assert!(
                matching.next().is_none(),
                "duplicate {agent:?} result for {name}"
            );
            assert_eq!(row["scope"], "project");
            match agent.skills_root(Scope::Project, Some(c.root())).unwrap() {
                None => {
                    assert_eq!(row["status"], "skipped", "{row}");
                    assert!(row["path"].is_null(), "{row}");
                }
                Some(base) => {
                    let target = base.join(name);
                    assert_eq!(row["status"], "created", "{row}");
                    assert_eq!(row["path"], vibe_core::machine_json_path(&target));
                    if audited.insert(target.clone()) {
                        audit_flagship_tree(&target, &source, name == "vibe-workflow-driver");
                    }
                }
            }
        }
    }
    assert!(
        flagship.is_empty(),
        "unresolved flagship references: {flagship:?}"
    );
}

const CANCEL: &str = "spec://org.example/consumer/common/queue#CANCEL";
const OLD: &str = "Cancel before dispatch.";
const AMENDED: &str = "Cancel before acknowledgement.";

fn cutoff_baseline(c: &Consumer) {
    let root = c.root();
    let xml = format!(
        r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">Queue</title><CANCEL title="Cancellation" kind="req" key="Cancel"><p>{OLD}</p></CANCEL></spec>"#
    );
    for (name, body) in [
        ("vibevm/vibespecs/common/queue.xml", vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&xml).unwrap())),
        ("src/queue.rs", "pub fn cancel(dispatched: bool, cancelled: &mut bool) -> bool {\n    if dispatched { return false; }\n    *cancelled = true; true\n}\n".into()),
        ("tests/cancel.rs", "#[path = \"../src/queue.rs\"] mod queue;\n#[test] fn cancel_before_dispatch() { let mut cancelled = false; assert!(queue::cancel(false, &mut cancelled)); assert!(cancelled); }\n".into()),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    // HEAD is local to this disposable consumer; it contains the unamended domain rule.
    for args in [
        &["init", "-q"][..],
        &[
            "add",
            "vibe.toml",
            "vibe.lock",
            "vibevm/vibespecs",
            "src",
            "tests",
        ],
        &["commit", "-qm", "Queue baseline"],
    ] {
        let git = std::process::Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            git.status.success(),
            "{}",
            String::from_utf8_lossy(&git.stderr)
        );
    }
}

#[test]
fn w1_change_retains_identity() {
    let c = Consumer::install();
    c.project_skills();
    let projected = c.root().join(".claude/skills/vibesdd-change");
    let skill = fs::read_to_string(projected.join("SKILL.md")).unwrap();
    let recipe = fs::read_to_string(projected.join("references/start.md")).unwrap();
    for route in ["Explore", "Start", "Update"] {
        assert!(
            section(&skill, &format!("## {route}"))
                .contains(&format!("references/start.md#{}", route.to_lowercase()))
        );
    }
    let explore = section(&recipe, "## Explore");
    let start = section(&recipe, "## Start");
    let update = section(&recipe, "## Update");
    let preview = section(update, "### Preview");
    let approved = section(update, "### Approved wording edit");
    assert!(!update.contains("change new") && !update.contains("pin --refresh"));
    cutoff_baseline(&c);
    let started = run_example(&c, "vibe change new --title \"Cancel queued requests\"", "");
    let id = started["change_id"].as_str().unwrap();
    let dir = Path::new("vibevm/vibespecs/changes").join(id);
    let manifest = table(c.root().join(&dir).join("change.toml"));
    assert_eq!(manifest["change"]["id"].as_str(), Some(id));
    let doc = |role: &str| {
        let row = manifest["documents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["role"].as_str() == Some(role))
            .unwrap();
        dir.join(row["path"].as_str().unwrap())
    };
    let intent = doc("intent");
    let acceptance = doc("acceptance");
    for (path, body) in [
        (&intent, format!("# Intent\n{OLD}\n")),
        (&acceptance, format!("# Acceptance\n{OLD}\n")),
    ] {
        fs::write(c.root().join(path), body).unwrap();
    }
    run_example(
        &c,
        &format!(
            "vibe change op retext --change ID --target {CANCEL} --body \"{OLD} Leave dispatched requests running.\" --pin"
        ),
        id,
    );
    let delta = table(c.root().join(&dir).join("delta.toml"));
    let [row] = delta["operation"].as_array().unwrap().as_slice() else {
        panic!("expected one retained row")
    };
    assert_eq!(row["target"].as_str(), Some(CANCEL));
    let op_id = row["id"].as_str().unwrap();
    let payload = dir.join(row["payload"].as_str().unwrap());
    let manifest_path = c.root().join(&dir).join("change.toml");
    let mut declaration = fs::read_to_string(&manifest_path).unwrap();
    declaration
        .push_str("\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n");
    fs::write(manifest_path, declaration).unwrap();
    for (file, body) in [
        (
            "work.toml",
            "schema=1\n[[items]]\nid='work-cancel'\nneeds=[{kind='verification',target='tests/cancel.rs'}]\n[[items]]\nid='work-depth'\nneeds=[{kind='implementation',target='src/metrics.rs'}]\n",
        ),
        (
            "completed.md",
            "- [x] Verify queued cancellation: cancel_before_dispatch\n- [x] Publish queue depth\n",
        ),
        ("selection.md", "Accepted cutoff: dispatch.\n"),
    ] {
        fs::write(c.root().join(&dir).join(file), body).unwrap();
    }
    let before = project_files(c.root());
    let [lookup] = examples(explore)[..] else {
        panic!("expected one baseline lookup")
    };
    assert_eq!(
        lookup,
        format!("vibe units --space baseline --address-prefix {CANCEL}")
    );
    assert_eq!(run_example(&c, lookup, id)["units"][0]["address"], CANCEL);
    for (file, item) in [
        ("src/queue.rs", "cancel"),
        ("tests/cancel.rs", "cancel_before_dispatch"),
    ] {
        assert!(explore.contains(&format!("`{file}::{item}`")));
        assert!(
            fs::read_to_string(c.root().join(file))
                .unwrap()
                .contains(item)
        );
    }
    assert_eq!(
        project_files(c.root()),
        before,
        "Explore allocated or edited a file"
    );

    let review = "vibe change review ID --against HEAD";
    assert_eq!(examples(preview), ["vibe change show ID", review]);
    assert!(preview.contains(CANCEL) && preview.contains("`cancel_before_dispatch`"));
    assert!(preview.contains(OLD) && preview.contains(AMENDED));
    let shown = run_example(&c, examples(preview)[0], id);
    assert_eq!(shown["id"], id);
    let work = shown["work"].as_array().unwrap();
    assert!(
        work.iter()
            .any(|w| w["id"] == "work-cancel" && w["needs"][0]["target"] == "tests/cancel.rs")
    );
    assert!(work.iter().any(|w| w["id"] == "work-depth"));
    let prior = run_example(&c, review, id);
    assert_eq!(prior["operations"][0]["id"], op_id);
    assert!(
        prior["operations"][0]["after_text"]
            .as_str()
            .unwrap()
            .contains(OLD)
    );
    assert_eq!(
        project_files(c.root()),
        before,
        "Update preview must not write"
    );

    for (role, path, old) in [
        ("Intent", &intent, OLD),
        ("Acceptance", &acceptance, OLD),
        (
            "Payload",
            &payload,
            "Cancel before dispatch. Leave dispatched requests running.",
        ),
    ] {
        let prefix = format!("- {role}: ");
        let wording = approved
            .lines()
            .find_map(|s| s.strip_prefix(&prefix))
            .unwrap();
        assert!(wording.contains(AMENDED) && !wording.contains(OLD));
        let current = fs::read_to_string(c.root().join(path)).unwrap();
        assert_eq!(current.matches(old).count(), 1);
        fs::write(c.root().join(path), current.replace(old, wording)).unwrap();
    }
    let actions = examples(approved);
    assert_eq!(actions, ["vibe change check ID", review]);
    let check = run_example(&c, actions[0], id);
    assert_eq!(check["changes"][0]["operations"][0]["freshness"], "fresh");
    let amended = run_example(&c, actions[1], id);
    assert_eq!(amended["change"], id);
    assert_eq!(amended["target_ref"], "HEAD");
    let result = &amended["operations"][0];
    assert_eq!(result["id"], op_id);
    assert_eq!(result["target"], CANCEL);
    assert_eq!(result["base_pin"], row["base"].as_str().unwrap());
    assert_eq!(result["freshness"], "fresh");
    assert_eq!(result["outcome"], "apply");
    let candidate = result["after_text"].as_str().unwrap();
    assert!(candidate.contains(AMENDED) && !candidate.contains(OLD));
    let after = project_files(c.root());
    assert!(
        before.keys().eq(after.keys()),
        "amendment changed the file set"
    );
    let changed = after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v))
        .map(|(k, _)| k)
        .collect::<BTreeSet<_>>();
    assert_eq!(changed, BTreeSet::from([&intent, &acceptance, &payload]));
    for path in changed {
        let body = std::str::from_utf8(&after[path]).unwrap();
        assert!(body.contains(AMENDED) && !body.contains(OLD));
    }
    let local = examples(start)[0];
    assert_eq!(local, "vibe change new --title \"Limit retries\"");
    let fresh = run_example(&c, local, "");
    let other = fresh["change_id"].as_str().unwrap();
    assert_ne!(other, id);
    assert!(
        c.root()
            .join(dir.with_file_name(other))
            .join("change.toml")
            .is_file()
    );
}

const FOLD_SCOPE: &str = "spec://org.example/consumer/common/";
const FOLD_FILE: &str = "vibevm/vibespecs/common/window.xml";
const FOLD_ROWS: [(&str, &str, &str); 2] = [
    ("EARLY", "Open at six.", "Open at seven."),
    ("LATE", "Close at four.", "Close at five."),
];

fn fixture_git(c: &Consumer, args: &[&str]) -> String {
    let output = assert_cmd::Command::new("git")
        .current_dir(c.root())
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=",
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .assert()
        .success();
    String::from_utf8_lossy(&output.get_output().stdout)
        .trim()
        .to_owned()
}

fn fold_fixture(c: &Consumer) -> String {
    let mut units = String::new();
    for (key, body, _) in FOLD_ROWS
        .into_iter()
        .chain([("ZONE", "Use local time.", "")])
    {
        units.push_str(&format!(
            r#"<{key} title="{key}" kind="req"><p>`req r1` {body}</p></{key}>"#
        ));
    }
    let doc = format!(r#"<spec xmlns="https://vibevm.org/spec/1">{units}</spec>"#);
    let original = vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&doc).unwrap());
    let base = c.root().join(FOLD_FILE);
    fs::create_dir_all(base.parent().unwrap()).unwrap();
    fs::write(base, &original).unwrap();
    fs::write(c.root().join("specmap.toml"), "namespace='org.example/consumer'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs']\n").unwrap();
    let source = c.root().join("crates/window/src/lib.rs");
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(source, format!("#[specmark::spec(verifies = \"{FOLD_SCOPE}window#LATE\")]\n#[test] fn closing_hour() {{ assert_eq!(closing(), 17); }}\nfn closing() -> u8 {{ 17 }}\n")).unwrap();
    c.command()
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();
    fixture_git(c, &["init", "-q", "-b", "integration"]);
    fixture_git(
        c,
        &[
            "add",
            "--",
            "vibe.toml",
            "specmap.toml",
            FOLD_FILE,
            "crates/window",
        ],
    );
    fixture_git(c, &["commit", "-qm", "Record integration window"]);
    fixture_git(c, &["checkout", "-qb", "proposal"]);
    original
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-REVIEW")]
fn w1_recover_native_fold() {
    let c = Consumer::install();
    c.project_skills();
    let path = c.root().join(".claude/skills/vibesdd-review-fold");
    let card = fs::read_to_string(path.join("SKILL.md")).unwrap();
    assert!(card.contains("references/reconcile.md#recover-after-response-loss"));
    let recipe = fs::read_to_string(path.join("references/reconcile.md")).unwrap();
    let review = section(&recipe, "## Review");
    let [covered, coverage, select, replay, plan] = examples(review)[..] else {
        panic!("expected five read-only commands")
    };
    let [apply] = examples(section(&recipe, "## Reconcile"))[..] else {
        panic!("expected one apply")
    };
    let recover = section(&recipe, "## Recover after response loss");
    let recovery = examples(recover);
    assert_eq!(
        recovery,
        [
            "vibe change show ID",
            "vibe change apply ID --plan-only",
            "vibe change close ID"
        ]
    );
    let original = fold_fixture(&c);
    let base = c.root().join(FOLD_FILE);
    let created = run_example(&c, "vibe change new --title 'Shift service window'", "");
    let id = created["change_id"].as_str().unwrap();
    let change = c.root().join("vibevm/vibespecs/changes").join(id);
    let closure = change.join("closure.toml");
    let delta = change.join("delta.toml");
    fs::write(
        change.join("intent.md"),
        "Shift both endpoints by one hour.",
    )
    .unwrap();
    fs::write(
        change.join("acceptance.md"),
        "Open at seven, close at five, keep local time.",
    )
    .unwrap();
    for (key, _, body) in FOLD_ROWS {
        run_example(
            &c,
            &format!(
                "vibe change op retext --change ID --target {FOLD_SCOPE}window#{key} --op-id op-{} --body '`req r1` {body}' --pin",
                key.to_lowercase()
            ),
            id,
        );
    }
    fixture_git(&c, &["add", "-f", change.to_str().unwrap()]);
    fixture_git(
        &c,
        &["commit", "-qm", "Retain proposed hours and acceptance"],
    );
    let revision = fixture_git(&c, &["rev-parse", "HEAD"]);
    let target = "refs/heads/integration";
    let target_oid = fixture_git(&c, &["rev-parse", target]);
    assert_ne!(revision, target_oid);
    let selected = vibe_workspace::Workspace::discover_selected(c.root()).unwrap();
    let identity = vibe_requirements::change::read_change_model(&selected, id)
        .unwrap()
        .delta_identity;
    let pins = fs::read(&delta).unwrap();
    let run = |cmd: &str| run_example(&c, cmd, id);
    let before = project_files(c.root());
    let report = run(covered);
    let rows = run(coverage);
    assert_eq!(report["coverage"], rows["rows"]);
    let rows = rows["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for ((key, _, _), state) in FOLD_ROWS
        .iter()
        .zip(["present-no-verifies-edge", "edge-present-run-not-observed"])
    {
        let address = format!("{FOLD_SCOPE}window#{key}");
        let row = rows.iter().find(|r| r["address"] == address).unwrap();
        assert_eq!(row["coverage_state"], state, "{row}");
        assert!(row["observations"].as_array().unwrap().is_empty());
    }
    let gaps = run(&select.replace("spec://org.fixture/demo/common/", FOLD_SCOPE));
    let hits: BTreeSet<_> = gaps["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert_eq!(
        hits,
        BTreeSet::from([
            "spec://org.example/consumer/common/window#EARLY",
            "spec://org.example/consumer/common/window#ZONE"
        ])
    );
    assert!(
        review
            .contains("A missing behavioral witness remains an objection even when style passes.")
    );
    assert!(report.get("verdict").is_none());
    let replayed = run(&replay.replace("REF", target));
    assert_eq!(replayed["target_ref"], target);
    assert_eq!(replayed["target_oid"], target_oid);
    let planned = run(plan);
    let reviewed = replayed["operations"].as_array().unwrap();
    assert_eq!(reviewed.len(), 2);
    assert_eq!(planned["operations"].as_array().unwrap().len(), 2);
    let saved = table(delta.clone());
    for (key, _, body) in FOLD_ROWS {
        let addr = format!("{FOLD_SCOPE}window#{key}");
        let op = reviewed.iter().find(|r| r["target"] == addr).unwrap();
        let pin = saved["operation"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["target"].as_str() == Some(&addr))
            .unwrap();
        assert_eq!(op["base_pin"], pin["base"].as_str().unwrap());
        assert!(op["unified_diff"].as_str().unwrap().contains(body));
        let row = planned["operations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == op["id"])
            .unwrap();
        assert_eq!(row["target"], addr);
        assert_eq!(row["outcome"], "apply");
    }
    assert_eq!(project_files(c.root()), before);

    // Contrast two interrupted states without giving either authority to mutate.
    let mixed = original.replace(FOLD_ROWS[0].1, FOLD_ROWS[0].2);
    fs::write(&base, &mixed).unwrap();
    let mixed_rows = run(plan);
    assert_eq!(mixed_rows["operations"][0]["outcome"], "already-applied");
    assert_eq!(mixed_rows["operations"][1]["outcome"], "apply");
    assert_eq!(fs::read_to_string(&base).unwrap(), mixed);
    let drift = FOLD_ROWS
        .iter()
        .fold(original.clone(), |text, (_, old, _)| {
            text.replace(old, "Use holiday hours.")
        });
    fs::write(&base, &drift).unwrap();
    let stale = run(covered);
    for row in stale["operations"].as_array().unwrap() {
        assert_eq!(row["code"], "stale-base");
        assert_eq!(row["outcome"], "refused");
    }
    assert_eq!(fs::read_to_string(&base).unwrap(), drift);
    assert_eq!(fs::read(&delta).unwrap(), pins);
    assert!(!closure.try_exists().unwrap());
    fs::write(&base, &original).unwrap(); // Reset the disposable counterexamples.

    // Authorized fixture write. Lose stdout; recovery may not consult that reply.
    let apply_args = vibe_doc::examples::command::parse(apply).unwrap();
    c.command()
        .args(
            apply_args
                .args
                .iter()
                .map(|a| if a == "ID" { id } else { a }),
        )
        .assert()
        .success();
    let applied = fs::read(&base).unwrap();
    let expected = mixed.replace(FOLD_ROWS[1].1, FOLD_ROWS[1].2);
    assert_eq!(applied, expected.as_bytes()); // Includes the untouched ZONE.
    let snapshot = project_files(c.root());
    assert_eq!(fixture_git(&c, &["rev-parse", "HEAD"]), revision);
    assert!(change.join("change.toml").is_file() && !closure.try_exists().unwrap());
    assert_eq!(run(recovery[0])["id"], id);
    let pending = run(recovery[1]);
    let rows = pending["operations"].as_array().unwrap();
    assert_eq!(rows.len(), reviewed.len());
    for op in reviewed {
        let row = rows.iter().find(|r| r["id"] == op["id"]).unwrap();
        assert_eq!(row["target"], op["target"]);
        assert_eq!(row["outcome"], "already-applied");
    }
    assert_eq!(pending["would_drop"], serde_json::json!([]));
    assert_eq!(fs::read(&delta).unwrap(), pins);
    assert_eq!(project_files(c.root()), snapshot);
    // Separate close authority. A matching retained record needs no further command.
    assert_eq!(run(recovery[2])["outcome"], "closed");
    let closed = project_files(c.root());
    let record = vibe_core::manifest::change::ClosureRecord::parse_str(
        &fs::read_to_string(closure).unwrap(),
    )
    .unwrap();
    assert_eq!(record.change, id);
    assert_eq!(record.delta_identity, identity);
    assert_eq!(record.operations.len(), reviewed.len());
    for row in record.operations {
        let op = reviewed.iter().find(|r| r["id"] == row.id).unwrap();
        assert_eq!(row.target, op["target"].as_str().unwrap());
        assert_eq!(
            row.base.as_deref().unwrap(),
            op["base_pin"].as_str().unwrap()
        );
        assert_eq!(
            row.result.as_deref().unwrap(),
            op["planned_digest"].as_str().unwrap()
        );
    }
    assert_eq!(fs::read(&base).unwrap(), applied);
    assert_eq!(project_files(c.root()), closed);

    // Missing retained state is unknown, even with the accepted bytes on disk.
    let withheld = c.root().join("withheld-change");
    fs::rename(&change, &withheld).unwrap();
    let missing = project_files(c.root());
    c.command()
        .args(["--offline", "--json", "change", "show", id])
        .assert()
        .failure();
    assert!(!change.exists());
    assert_eq!(fs::read(base).unwrap(), applied);
    assert_eq!(project_files(c.root()), missing);
}

const RECEIPT_LIMIT: &str = "spec://org.example/consumer/common/receipts#LIMIT";
const RUST_LANG: &str = "org.vibevm.ai-native/rust-ai-native-lang";
const RUST_TEMPLATE: [&str; 7] = [
    "cargo",
    "test",
    "--locked",
    "--offline",
    "-p",
    "{package}",
    "{test}",
];

fn build_consumer(requirement: &str, registry: Option<&Path>) -> Consumer {
    let c = Consumer::new();
    let controls = if registry.is_none() {
        format!("[extensions]\ndisable=['{RUST_LANG}#build-tools']\n")
    } else {
        String::new()
    };
    let manifest = format!(
        "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n[requires.packages]\n{requirement}\n{controls}"
    );
    fs::write(c.root().join("vibe.toml"), manifest).unwrap();
    c.command()
        .args([
            "--offline",
            "--no-recommends",
            "install",
            "--assume-yes",
            "--registry",
        ])
        .arg(registry.unwrap_or(&c.registry))
        .assert()
        .success();
    c
}

// Model the published decision for this one authorized Rust target. No command dispatch here.
fn build_binding(
    c: &Consumer,
    inventories: &[serde_json::Value],
    binding: &toml::Table,
) -> &'static str {
    let rows = binding["binding"].as_array().unwrap();
    let [b] = rows.as_slice() else {
        return if rows.is_empty() {
            "not-configured"
        } else {
            "blocked"
        };
    };
    if b["enabled"].as_bool() == Some(false) {
        return "skipped";
    }
    let provider = b["provider"].as_str().unwrap();
    let lock = table(c.root().join("vibe.lock"));
    let mut candidates = lock["package"].as_array().unwrap().iter().filter(|r| {
        r["kind"].as_str() == Some("lang")
            && format!(
                "{}/{}",
                r["group"].as_str().unwrap(),
                r["name"].as_str().unwrap()
            ) == provider
    });
    let Some(row) = candidates.next() else {
        return "blocked";
    };
    let version = row["version"].as_str().unwrap();
    let hash = row["content_hash"].as_str().unwrap();
    if candidates.next().is_some()
        || !inventories[1]["packages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| {
                r["name"] == row["name"].as_str().unwrap()
                    && r["version"] == version
                    && r["content_hash"] == hash
            })
    {
        return "blocked";
    }
    let slot = c
        .root()
        .join("vibevm/vibedeps")
        .join(provider.replace('/', "."))
        .join(version);
    let manifest = table(slot.join("vibe.toml"));
    if ["kind", "name", "group", "version"]
        .iter()
        .any(|key| manifest["package"][*key] != row[*key])
    {
        return "blocked";
    }
    // Installed receipt is generated, not a released file. Hash released bytes in lock order.
    use sha2::{Digest, Sha256};
    let mut sha = Sha256::new();
    let files = project_files(&slot);
    for (name, data) in files
        .iter()
        .filter(|(name, _)| name.as_path() != Path::new(".vibe-slot.toml"))
    {
        sha.update(name.to_str().unwrap().replace('\\', "/"));
        sha.update([0]);
        sha.update(data);
        sha.update([0]);
    }
    if format!("sha256:{:x}", sha.finalize()) != hash {
        return "blocked";
    }
    let Some(bytes) = files.get(Path::new("verify-capability.toml")) else {
        return "not-configured";
    };
    let Ok(d) = std::str::from_utf8(bytes).unwrap().parse::<toml::Table>() else {
        return "blocked";
    };
    let verify = &d["verify"];
    if binding["schema"].as_integer() == Some(1)
        && b["enabled"].as_bool() == Some(true)
        && b["target_args"] == toml::Value::try_from(["receipts", "tests::cap"]).unwrap()
        && d["schema"].as_integer() == Some(1)
        && d["provider"].as_str() == Some(provider)
        && d["version"].as_str() == Some(version)
        && d["marker_syntax"].as_str() == Some("specmark")
        && verify["read_only"].as_bool() == Some(true)
        && verify["working_dir"].as_str() == Some(".")
        && verify["evidence_kind"].as_str() == Some("nonzero-test-run")
        && verify["command"] == toml::Value::try_from(RUST_TEMPLATE).unwrap()
    {
        "selected"
    } else {
        "blocked"
    }
}

fn check_inventory(recipe: &str, artifacts: &Path) {
    let lines = examples(section(recipe, "## Capability inventory"));
    assert_eq!(
        lines,
        [
            "vibe list --kind stack --json",
            "vibe list --kind lang --json",
            "vibe extensions --json"
        ]
    );
    let touched = artifacts.join("runner-executed");
    let sentinel = artifacts.join(if cfg!(windows) { "cargo.cmd" } else { "cargo" });
    fs::write(
        &sentinel,
        if cfg!(windows) {
            "@type nul > \"%BUILD_SENTINEL%\"\r\n"
        } else {
            "#!/bin/sh\n: > \"$BUILD_SENTINEL\"\n"
        },
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&sentinel, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::join_paths(
        std::iter::once(artifacts.to_owned())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let inventory = |c: &Consumer| -> Vec<serde_json::Value> {
        lines
            .iter()
            .map(|line| {
                let cmd = vibe_doc::examples::command::parse(line).unwrap();
                let result = c
                    .command()
                    .env("PATH", &path)
                    .env("BUILD_SENTINEL", &touched)
                    .arg("--offline")
                    .args(cmd.args)
                    .assert()
                    .success();
                serde_json::from_slice(&result.get_output().stdout).unwrap()
            })
            .collect()
    };
    let config = format!(
        "schema=1\n[[binding]]\nprovider='{RUST_LANG}'\nenabled=true\ntarget_args=['receipts','tests::cap']\n"
    );
    let direct = format!("'lang:{RUST_LANG}'='=1.0.15'");
    let legacy = "'stack:org.vibevm.ai-native/rust-ai-native'='=1.0.13'";
    for (req, state, ver) in [
        (&direct[..], "selected", "1.0.15"),
        (legacy, "not-configured", "1.0.13"),
    ] {
        let c = build_consumer(req, None);
        let config_path = c.root().join("verification.toml");
        fs::write(&config_path, &config).unwrap();
        let before = project_files(c.root());
        let inv = inventory(&c);
        assert!(
            inv[0]["packages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["name"] == "rust-ai-native")
                == (req == legacy)
        );
        assert!(
            inv[1]["packages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["name"] == "rust-ai-native-lang" && r["version"] == ver)
        );
        assert!(
            inv[2]["declarations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["key"] == format!("{RUST_LANG}#build-tools"))
        );
        assert_eq!(build_binding(&c, &inv, &table(config_path)), state);
        assert_eq!(
            build_binding(
                &c,
                &inv,
                &config
                    .replace("org.vibevm.ai-native", "org.other")
                    .parse()
                    .unwrap()
            ),
            "blocked"
        );
        assert_eq!(
            build_binding(
                &c,
                &inv,
                &config
                    .replace("enabled=true", "enabled=false")
                    .parse()
                    .unwrap()
            ),
            "skipped"
        );
        assert_eq!(project_files(c.root()), before);
    }
    // Install a disposable, self-consistent release so rejection is for unsafe argv, not stale hash.
    let registry = artifacts.join("registry");
    let slot = registry.join(RUST_LANG).join("v1.0.15");
    fs::create_dir_all(&slot).unwrap();
    let src = Consumer::new().registry.join(RUST_LANG).join("v1.0.15");
    fs::write(slot.join("vibe.toml"), "[package]\ngroup='org.vibevm.ai-native'\nname='rust-ai-native-lang'\nkind='lang'\nversion='1.0.15'\n").unwrap();
    let unsafe_descriptor = fs::read_to_string(src.join("verify-capability.toml"))
        .unwrap()
        .replace("\"test\"", "\"fix\"");
    fs::write(slot.join("verify-capability.toml"), unsafe_descriptor).unwrap();
    let c = build_consumer(&direct, Some(&registry));
    assert_eq!(
        build_binding(&c, &inventory(&c), &config.parse().unwrap()),
        "blocked"
    );
    assert!(!touched.exists(), "inventory executed the runner");
}

fn build_head(c: &Consumer) -> String {
    assert!(fixture_git(c, &["status", "--porcelain", "-uall"]).is_empty());
    fixture_git(c, &["rev-parse", "--verify", "HEAD"])
}

// Keep diagnostics even for a run that contributes no observation.
fn build_run(
    c: &Consumer,
    logs: &Path,
    id: &str,
    command: &str,
    edge: &serde_json::Value,
) -> (std::process::Output, Vec<serde_json::Value>) {
    let head = build_head(c);
    let args = vibe_doc::examples::command::parse(command).unwrap();
    let out = std::process::Command::new(env!("CARGO"))
        .args(args.args)
        .current_dir(c.root())
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TARGET_DIR", logs.join("target"))
        .env("CARGO_BUILD_JOBS", "4")
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap();
    let dir = logs.join(id);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("stdout"), &out.stdout).unwrap();
    fs::write(dir.join("stderr"), &out.stderr).unwrap();
    fs::write(dir.join("status"), out.status.to_string()).unwrap();
    assert_eq!(build_head(c), head);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let targets: Vec<_> = stderr
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Running unittests "))
        .collect();
    let cases: Vec<_> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("test ")?.split_once(" ... "))
        .collect();
    let mut rows = Vec::new();
    if let ([target], [(item, result)]) = (targets.as_slice(), cases.as_slice()) {
        let (source, exe) = target.strip_suffix(')').unwrap().rsplit_once(" (").unwrap();
        let file = Path::new(exe).file_name().unwrap().to_str().unwrap();
        let (krate, _) = file.rsplit_once('-').unwrap();
        let symbol = format!("{krate}::{item}");
        let outcome = match (*result, out.status.success()) {
            ("ok", true) if stdout.contains("test result: ok. 1 passed; 0 failed;") => Some("pass"),
            ("FAILED", false)
                if stdout.contains("test result: FAILED. 0 passed; 1 failed;")
                    && stdout.contains("fourth issue must refuse")
                    && stdout.contains("left: Some(4)")
                    && stdout.contains("right: None") =>
            {
                Some("fail")
            }
            _ => None,
        };
        if matches!(
            source.replace('\\', "/").as_str(),
            "crates/receipts/src/lib.rs" | "src/lib.rs"
        ) && edge["crate_name"] == krate
            && edge["symbol"] == symbol
            && let Some(outcome) = outcome
        {
            rows.push(serde_json::json!({"commit":head,"run_id":id,"crate_name":krate,"symbol":symbol,"outcome":outcome}));
        }
    }
    fs::write(
        dir.join("evidence.json"),
        serde_json::to_vec(&rows).unwrap(),
    )
    .unwrap();
    (out, rows)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-BUILD")]
fn w1_build_evidence_boundary() {
    let c = Consumer::install();
    c.project_skills();
    let card = c.root().join(".claude/skills/vibesdd-build");
    let skill = fs::read_to_string(card.join("SKILL.md")).unwrap();
    let recipe = fs::read_to_string(card.join("references/evidence.md")).unwrap();
    let choice = section(&skill, "## Choose a ready slice");
    assert!(
        choice.contains("leave totals blocked")
            && choice.contains("three receipts followed by a refusal")
            && choice.contains("only the issuance path and its named regression")
    );
    let logs = TempDir::new().unwrap();
    check_inventory(&recipe, logs.path());
    let [test] = examples(section(&recipe, "## Observe one caller"))[..] else {
        panic!("expected one scoped test");
    };
    assert_eq!(
        test,
        "cargo test --locked --offline -p receipts --lib tests::cap -- --exact"
    );
    let doc = "vibevm/vibespecs/common/receipts.xml";
    fs::create_dir_all(c.root().join("vibevm/vibespecs/common")).unwrap();
    let xml = "<spec xmlns=\"https://vibevm.org/spec/1\"><LIMIT title=\"Limit\" kind=\"req\"><p>Issue receipts.</p></LIMIT></spec>";
    fs::write(
        c.root().join(doc),
        vibe_specdoc::to_xml(&vibe_specdoc::from_xml(xml).unwrap()),
    )
    .unwrap();
    let created = run_example(&c, "vibe change new --title 'Limit receipt issuance'", "");
    let id = created["change_id"].as_str().unwrap();
    run_example(
        &c,
        &format!(
            "vibe change op retext --change ID --target {RECEIPT_LIMIT} --body 'Issue three receipts then refuse.' --pin"
        ),
        id,
    );
    let change = c.root().join("vibevm/vibespecs/changes").join(id);
    fs::write(
        change.join("intent.md"),
        "Limit receipt issuance; leave reporting alone.",
    )
    .unwrap();
    fs::write(
        change.join("acceptance.md"),
        "The first three calls issue receipts; the fourth refuses.",
    )
    .unwrap();
    let host: toml::Table = include_str!("../../../Cargo.toml").parse().unwrap();
    let mut dep = host["workspace"]["dependencies"]["specmark"].clone();
    dep["path"] = c
        .registry
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(dep["path"].as_str().unwrap())
        .to_str()
        .unwrap()
        .into();
    let lib = c.root().join("crates/receipts");
    fs::create_dir_all(lib.join("src")).unwrap();
    fs::write(
        c.root().join("Cargo.toml"),
        "[workspace]\nmembers=['crates/receipts']\nresolver='2'\n",
    )
    .unwrap();
    fs::write(lib.join("Cargo.toml"),format!("[package]\nname='receipts'\nversion='0.1.0'\nedition='2024'\n[dev-dependencies]\nspecmark={dep}\n")).unwrap();
    fs::write(lib.join("src/lib.rs"),format!("mod issue; pub use issue::issue;\n#[cfg(test)] mod tests {{\n#[test]\n#[specmark::spec(verifies = \"{RECEIPT_LIMIT}\")]\nfn cap() {{ for n in 0..3 {{assert_eq!(super::issue(n),Some(n+1));}} assert_eq!(super::issue(3),None,\"fourth issue must refuse\"); }}\n#[test] fn unrelated() {{ panic!(\"different failure\"); }} }}\n")).unwrap();
    let old = "pub fn issue(n: usize) -> Option<usize> { (n <= 3).then_some(n + 1) }\n";
    fs::write(lib.join("src/issue.rs"), old).unwrap();
    fs::write(c.root().join("specmap.toml"),"namespace='org.example/consumer'\nscan_roots=['crates/receipts']\nspec_roots=['vibevm/vibespecs']\n").unwrap();
    c.command()
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();
    assert!(
        std::process::Command::new(env!("CARGO"))
            .args(["generate-lockfile", "--offline"])
            .current_dir(c.root())
            .status()
            .unwrap()
            .success()
    );
    fixture_git(&c, &["init", "-q"]);
    fixture_git(&c, &["add", "-f", "."]);
    fixture_git(
        &c,
        &[
            "commit",
            "-qm",
            "Exercise fourth issuance against old limit",
        ],
    );
    let red = build_head(&c);
    let coverage = |run: Option<&str>| {
        let cmd = if run.is_some() {
            "vibe coverage --change ID --evidence PATH"
        } else {
            "vibe coverage --change ID"
        };
        assert!(recipe.split('`').any(|span| span == cmd));
        let mut cli = c.command();
        cli.env("VIBE_SETTINGS", c.root().join("settings"))
            .args(["--json", "coverage", "--change", id]);
        if let Some(run) = run {
            cli.arg("--evidence")
                .arg(logs.path().join(run).join("evidence.json"));
        }
        let out = cli.assert().success();
        let report: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
        assert_eq!(report["snapshot"]["evaluation_oid"], build_head(&c));
        let [row] = report["rows"].as_array().unwrap().as_slice() else {
            panic!(
                "{report}: {}",
                run_example(&c, "vibe change review ID --against HEAD", id)
            );
        };
        assert_eq!(row["address"], RECEIPT_LIMIT);
        row.clone()
    };
    let uncovered = coverage(None);
    assert_eq!(
        uncovered["coverage_state"], "edge-present-run-not-observed",
        "{uncovered}"
    );
    let [edge] = uncovered["edges"].as_array().unwrap().as_slice() else {
        panic!("one mapped target required");
    };
    assert_eq!(edge["verb"], "verifies");
    for (run, cmd, success, diagnostic) in [
        (
            "empty",
            test.replace("tests::cap", "tests::absent"),
            true,
            "0 passed; 0 failed;",
        ),
        (
            "setup",
            test.replace("-p receipts", "-p absent"),
            false,
            "absent",
        ),
        (
            "unrelated",
            test.replace("tests::cap", "tests::unrelated"),
            false,
            "different failure",
        ),
    ] {
        let (out, rows) = build_run(&c, logs.path(), run, &cmd, edge);
        assert_eq!(out.status.success(), success);
        assert!(String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).contains(diagnostic));
        assert!(rows.is_empty());
        assert_eq!(coverage(Some(run)), uncovered);
    }
    let (_, failed) = build_run(&c, logs.path(), "red", test, edge);
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["commit"], red);
    assert_eq!(failed[0]["outcome"], "fail");
    assert_ne!(coverage(Some("red"))["coverage_state"], "verified-observed");
    fs::write(lib.join("src/issue.rs"), old.replace("<=", "<")).unwrap();
    fixture_git(
        &c,
        &[
            "commit",
            "-qm",
            "Refuse fourth issuance",
            "--",
            "crates/receipts/src/issue.rs",
        ],
    );
    let green = build_head(&c);
    assert_ne!(red, green);
    assert_eq!(
        fixture_git(&c, &["diff", "--name-only", &red, &green]),
        "crates/receipts/src/issue.rs"
    );
    let (_, passed) = build_run(&c, logs.path(), "green", test, edge);
    assert_eq!(passed.len(), 1);
    assert_eq!(passed[0]["commit"], green);
    assert_eq!(passed[0]["outcome"], "pass");
    let covered = coverage(Some("green"));
    assert_eq!(covered["coverage_state"], "verified-observed");
    assert_eq!(covered["edges"], uncovered["edges"]);
    assert_eq!(covered["observations"], serde_json::json!(passed));
}

// A second, directly installed language slot has consistent release bytes but a descriptor
// claiming the first provider. This keeps the consumer, revision and evidence fixed while
// exercising rejection *after* identity verification, without ever editing an installed slot.
const INSPECT_OTHER: &str = "org.example/receipt-language";
const INSPECT_SOURCE: &str = "crates/receipts/src/lib.rs";

fn inspect_fixture(c: &Consumer, scratch: &Path) -> (String, String, String) {
    let registry = scratch.join("registry");
    let dependencies = format!("'flow:{PACKAGE}'='=1.0.15'\n'lang:{RUST_LANG}'='=1.0.15'");
    let direct = build_consumer(&dependencies, None);
    // Bootstrap a local registry from the exact selected source releases, not slot receipts.
    for row in table(direct.root().join("vibe.lock"))["package"]
        .as_array()
        .unwrap()
    {
        let rel = PathBuf::from(row["group"].as_str().unwrap())
            .join(row["name"].as_str().unwrap())
            .join(format!("v{}", row["version"].as_str().unwrap()));
        for (file, bytes) in project_files(&direct.registry.join(&rel)) {
            let dest = registry.join(&rel).join(file);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::write(dest, bytes).unwrap();
        }
    }
    let other = registry.join(INSPECT_OTHER).join("v1.0.15");
    fs::create_dir_all(&other).unwrap();
    fs::write(
        other.join("vibe.toml"),
        "[package]\ngroup='org.example'\nname='receipt-language'\nkind='lang'\nversion='1.0.15'\n",
    )
    .unwrap();
    fs::copy(
        registry
            .join(RUST_LANG)
            .join("v1.0.15/verify-capability.toml"),
        other.join("verify-capability.toml"),
    )
    .unwrap();
    fs::write(c.root().join("vibe.toml"), format!("[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\nprocess='vibesdd'\n[requires.packages]\n{dependencies}\n'lang:{INSPECT_OTHER}'='=1.0.15'\n[extensions]\ndisable=['{RUST_LANG}#build-tools']\n")).unwrap();
    let source = c.root().join(INSPECT_SOURCE);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::write(
        source
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("Cargo.toml"),
        "[package]\nname='receipts'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(c.root().join("specmap.toml"),"namespace='org.example/consumer'\nscan_roots=['crates/receipts']\nspec_roots=['vibevm/vibespecs']\n").unwrap();
    let doc = c.root().join("vibevm/vibespecs/common/receipts.xml");
    fs::create_dir_all(doc.parent().unwrap()).unwrap();
    let xml = |text| {
        vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&format!("<spec xmlns=\"https://vibevm.org/spec/1\"><LIMIT kind=\"req\" title=\"Limit\"><p>{text}</p></LIMIT></spec>")).unwrap())
    };
    fs::write(&doc, xml("Preserve returned receipts.")).unwrap();
    let baseline_source = format!(
        "#[spec(verifies = \"{RECEIPT_LIMIT}\")]\nfn cap() {{\n    let receipt = Some(1);\n    assert!(true);\n}}\n\n// Unmapped line.\n"
    );
    fs::write(&source, &baseline_source).unwrap();
    c.command()
        .args([
            "--offline",
            "--no-recommends",
            "install",
            "--assume-yes",
            "--registry",
        ])
        .arg(&registry)
        .assert()
        .success();
    c.project_skills();
    fixture_git(c, &["init", "-q"]);
    fixture_git(c, &["add", "-f", "."]);
    fixture_git(c, &["commit", "-qm", "Baseline receipts"]);
    let prior = build_head(c);
    fs::write(doc, xml("Preserve needle; retain needle on refusal.")).unwrap();
    fs::write(
        source,
        baseline_source
            .replace(
                "assert!(true);",
                "assert!(receipt.is_some(), \"caller must retain refused request\");",
            )
            .replace("Unmapped line.", "Refusal note."),
    )
    .unwrap();
    let id = run_example(c, "vibe change new --title 'Preserve refused requests'", "")["change_id"]
        .as_str()
        .unwrap()
        .to_owned();
    run_example(
        c,
        &format!(
            "vibe change op retext --change ID --target {RECEIPT_LIMIT} --body 'Retain the refused request.' --pin"
        ),
        &id,
    );
    let change = c.root().join("vibevm/vibespecs/changes").join(&id);
    fs::write(change.join("intent.md"), "Keep refused requests.").unwrap();
    fs::write(
        change.join("acceptance.md"),
        "A caller must retain a refused request.",
    )
    .unwrap();
    fixture_git(c, &["add", "-f", "."]);
    fixture_git(c, &["commit", "-qm", "Retain refused requests"]);
    (id, prior, build_head(c))
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-INSPECT")]
fn w1_inspect_preserves_axes() {
    let c = Consumer::new();
    let scratch = TempDir::new().unwrap();
    let (id, prior, current) = inspect_fixture(&c, scratch.path());
    let references = c.root().join(".claude/skills/vibesdd-inspect/references");
    let recipe = fs::read_to_string(references.join("report.md")).unwrap();
    let headings: Vec<_> = recipe.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(
        headings,
        [
            "## 1. Change review",
            "## 2. Coverage of expected addresses",
            "## 3. Process status with gates",
            "## 4. Reverse context for touched files",
            "## 5. Project health"
        ]
    );
    let commands = examples(&recipe);
    assert_eq!(
        commands,
        [
            "vibe change review ID",
            "vibe coverage --change ID",
            "vibe coverage --change ID --evidence EVIDENCE --json",
            "vibe list --kind stack --json",
            "vibe list --kind lang --json",
            "vibe extensions --json",
            "vibe process status --change ID --with-gates",
            "vibe where FILE:LINE",
            "vibe where needle --limit 1",
            "vibe tree --json --schema-version 2",
            "vibe check"
        ]
    );
    assert!(recipe.contains("`python3 -IB READER BINDING`"));
    let bin = scratch
        .path()
        .join(if cfg!(windows) { "cargo.cmd" } else { "cargo" });
    fs::write(
        &bin,
        if cfg!(windows) {
            "@type nul > \"%INSPECT_CALLED%\"\r\n"
        } else {
            "#!/bin/sh\n: > \"$INSPECT_CALLED\"\n"
        },
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::join_paths(
        [
            scratch.path().to_owned(),
            Path::new(env!("CARGO_BIN_EXE_vibe"))
                .parent()
                .unwrap()
                .to_owned(),
        ]
        .into_iter()
        .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let sentinel = scratch.path().join("verifier-called");
    let query = |index: usize, location: &str, evidence: &str| {
        let cmd = vibe_doc::examples::command::parse(commands[index]).unwrap();
        c.command()
            // Coverage must be able to witness map policy under the evaluated revision.
            .env("VIBE_SETTINGS", c.root().join("inspect-settings"))
            .env("PATH", &path)
            .env("INSPECT_CALLED", &sentinel)
            .arg("--offline")
            .args(cmd.args.iter().map(|arg| match arg.as_str() {
                "ID" => id.as_str(),
                "FILE:LINE" => location,
                "EVIDENCE" => evidence,
                _ => arg,
            }))
            .output()
            .unwrap()
    };
    let text = |index, loc, ev| {
        let out = query(index, loc, ev);
        assert!(out.status.success(), "{}: {out:?}", commands[index]);
        String::from_utf8(out.stdout).unwrap()
    };
    let diff = fixture_git(
        &c,
        &[
            "diff",
            "--unified=0",
            &prior,
            &current,
            "--",
            INSPECT_SOURCE,
        ],
    );
    let positions: Vec<_> = diff
        .lines()
        .filter(|l| l.starts_with("@@ "))
        .map(|l| {
            format!(
                "{INSPECT_SOURCE}:{}",
                l.split_whitespace().nth(2).unwrap().trim_start_matches('+')
            )
        })
        .collect();
    assert_eq!(positions.len(), 2);
    let evidence = scratch.path().join("recorded.json");
    fs::write(&evidence, "[]").unwrap();
    let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    let base = json(&text(2, "", evidence.to_str().unwrap()));
    let edge = &base["rows"][0]["edges"][0];
    assert_eq!(edge["verb"], "verifies", "{base}");
    let mut records = Vec::new();
    for (name, oid, outcome) in [
        ("prior", &prior, "pass"),
        ("current", &current, "pass"),
        ("failure", &current, "fail"),
    ] {
        let record = serde_json::json!({"run_id":name,"commit":oid,"outcome":outcome,"symbol":edge["symbol"],"crate_name":edge["crate_name"]});
        let file = scratch.path().join(format!("{name}.json"));
        fs::write(&file, serde_json::to_vec(&[&record]).unwrap()).unwrap();
        records.push((file, record));
    }
    let state = || {
        (
            project_files(c.root()),
            project_files(c.user.settings.parent().unwrap()),
            project_files(scratch.path()),
        )
    };
    let mut first_rows = None;
    for (provider, enabled, disposition, reason) in [
        (Some(RUST_LANG), true, "selected", "matched locked release"),
        (Some(RUST_LANG), false, "skipped", "binding disabled"),
        (None, false, "not-configured", "no explicit binding"),
        (
            Some(INSPECT_OTHER),
            true,
            "blocked",
            "descriptor identity mismatch",
        ),
    ] {
        let config = scratch.path().join("binding.toml");
        if let Some(p) = provider {
            fs::write(&config,format!("schema=1\n[[binding]]\nprovider='{p}'\nenabled={enabled}\ntarget_args=['receipts','cap']\n")).unwrap();
        }
        let before = state();
        assert!(text(0, "", "").contains(RECEIPT_LIMIT));
        assert!(text(1, "", "").contains("edge-present-run-not-observed"));
        let mut rows = Vec::new();
        for (file, record) in &records {
            let report = json(&text(2, "", file.to_str().unwrap()));
            assert_eq!(report["snapshot"]["evaluation_oid"], current);
            let row = &report["rows"][0];
            assert_eq!(row["address"], RECEIPT_LIMIT);
            assert_eq!(row["edges"], base["rows"][0]["edges"]);
            if record["run_id"] == "current" {
                assert_eq!(row["coverage_state"], "verified-observed", "{report}");
                assert_eq!(row["observations"], serde_json::json!([record]));
            } else {
                assert_eq!(row, &base["rows"][0]);
            }
            rows.push(row.clone());
        }
        assert_eq!(first_rows.get_or_insert_with(|| rows.clone()), &rows);
        let unavailable = query(
            2,
            "",
            scratch.path().join("missing-evidence").to_str().unwrap(),
        );
        assert!(!unavailable.status.success());
        assert!(String::from_utf8_lossy(&unavailable.stderr).contains("reading coverage evidence"));
        let mut reader = std::process::Command::new("python3");
        reader
            .current_dir(c.root())
            .env("PATH", &path)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("VIBE_SETTINGS", &c.user.settings)
            .env("VIBE_REGISTRY_CACHE", &c.user.cache)
            .env("VIBEVM_SEARCH_CACHE_DIR", &c.user.search_cache)
            .env("INSPECT_CALLED", &sentinel)
            .arg("-IB")
            .arg(references.join("discovery.py"));
        if provider.is_some() {
            reader.arg(&config);
        }
        let discovered = reader.output().unwrap();
        assert!(discovered.status.success(), "{discovered:?}");
        let result: serde_json::Value = serde_json::from_slice(&discovered.stdout).unwrap();
        assert_eq!(result["provider"], serde_json::json!(provider));
        assert_eq!(result["disposition"], disposition, "{result}");
        assert!(
            result["reason"].as_str().unwrap().starts_with(reason),
            "{result}"
        );
        let gates = text(6, "", "");
        assert!(gates.contains("pins-fresh"), "{gates}");
        let unique = text(7, &positions[0], "");
        assert!(
            unique.starts_with("unique: 1 match(es)\n")
                && unique.contains("caller must retain refused request"),
            "{unique}"
        );
        assert_eq!(
            text(7, &positions[1], "").trim_end(),
            "not-found: 0 match(es)"
        );
        let phrase = text(8, "", "");
        assert_eq!(
            phrase.lines().next(),
            Some("ambiguous: 2 match(es)"),
            "{phrase}"
        );
        assert_eq!(json(&text(9, "", ""))["schema_version"], 2);
        assert!(!text(10, "", "").trim().is_empty());
        assert!(
            state() == before,
            "{disposition}: read-only pass changed files or bytes"
        );
        assert!(!sentinel.exists());
    }
}

fn assert_no_verdict_tokens(text: &str, context: &str) {
    for word in ["PASS", "BLOCK", "ready to merge"] {
        assert!(
            !text.contains(word),
            "{context}: unexpected verdict token `{word}` in:\n{text}"
        );
    }
}

fn assert_no_script_verdict_tokens(text: &str, context: &str) {
    assert_no_verdict_tokens(text, context);
    let lower = text.to_ascii_lowercase();
    for word in ["verified", "ready to merge"] {
        assert!(
            !lower.contains(word),
            "{context}: unexpected verdict token `{word}` in:\n{text}"
        );
    }
    for tok in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        assert!(
            !matches!(tok, "pass" | "block"),
            "{context}: unexpected verdict word `{tok}` in:\n{text}"
        );
    }
}

fn assert_clean_portable(path: &Path, text: &str) {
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
        assert!(
            !lower.contains(forbidden),
            "{}: forbidden token `{forbidden}`",
            path.display()
        );
    }
    assert!(
        !text.contains("/ops/") && !text.ends_with("/ops"),
        "{}: forbidden `/ops` token",
        path.display()
    );
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
        assert!(
            !matches!(word.as_bytes(), [b'm', b'1'..=b'9'] | b"m10"),
            "{}: forbidden token `{word}`",
            path.display()
        );
    }
}

#[test]
fn eco06_vibesdd_elevation_no_verdict_and_hygiene() {
    use vibe_mcp::agents::{Agent, Scope};

    let c = Consumer::new();
    fs::write(
        c.root().join("vibe.toml"),
        r#"[project]
group = "org.example"
name = "consumer"
version = "1.0.0"
process = "vibesdd"

[requires.packages]
"flow:org.vibevm.sdd/vibesdd" = "=1.0.15"
"#,
    )
    .unwrap();
    c.command()
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(&c.registry)
        .assert()
        .success();

    let lock = table(c.root().join("vibe.lock"));
    let locked_vibesdd: Vec<_> = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            row["kind"].as_str() == Some("flow")
                && row["group"].as_str() == Some("org.vibevm.sdd")
                && row["name"].as_str() == Some("vibesdd")
        })
        .map(|row| row["version"].as_str().unwrap())
        .collect();
    assert_eq!(locked_vibesdd, ["1.0.15"]);

    let slot = c.root().join(SLOT);
    let manifest = table(slot.join("vibe.toml"));
    assert_eq!(manifest["package"]["version"].as_str(), Some("1.0.15"));

    // Zero [requires.packages] on working-rules or bounded.
    let requires = manifest["requires"]["packages"].as_table().unwrap();
    assert_eq!(requires.len(), 1);
    assert!(
        !requires
            .keys()
            .any(|k| k.contains("working-rules") || k.contains("bounded")),
        "unexpected working-rules/bounded dependency: {requires:?}"
    );
    assert_eq!(
        requires["flow:org.vibevm.world/git-practices"].as_str(),
        Some("=1.0.13")
    );

    // Boot snippet <= 500 tokens.
    let boot = fs::read_to_string(slot.join("vibevm/vibespecs/boot/00-flow-vibesdd.xml")).unwrap();
    let boot_tokens = boot.split_whitespace().count();
    assert!(
        boot_tokens <= 500,
        "00-flow-vibesdd.xml exceeds 500 tokens: {boot_tokens}"
    );

    // Include lists for the two new scripts.
    let strings = |values: &[&str]| toml::Value::try_from(values).unwrap();
    let skill_decl = |name: &str| {
        manifest["skill"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("missing skill declaration {name}"))
    };
    assert_eq!(
        skill_decl("vibesdd-review-fold")["include"],
        strings(&["SKILL.md", "references/**", "scripts/hygiene_check.py"])
    );
    assert_eq!(
        skill_decl("vibesdd-adopt")["include"],
        strings(&["SKILL.md", "references/**", "scripts/drift_check.py"])
    );

    // Updated internal version pins (ESK-001) and status-first check.
    for file in ["README.md", "bootstrap/workflow-driver.md"] {
        assert_status_first(&slot, file);
    }
    assert!(
        fs::read_to_string(slot.join("README.md"))
            .unwrap()
            .contains("Package `org.vibevm.sdd/vibesdd` version `1.0.15`")
    );
    assert!(
        fs::read_to_string(slot.join("bootstrap/workflow-driver.md"))
            .unwrap()
            .contains("vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15/bootstrap/workflow-driver.sh")
    );
    assert!(
        fs::read_to_string(slot.join("skills/vibe-workflow-driver/SKILL.md"))
            .unwrap()
            .contains("vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15/bootstrap/workflow-driver.sh")
    );
    assert!(
        fs::read_to_string(slot.join("skills/speckit-to-vibesdd/SKILL.md"))
            .unwrap()
            .contains("org.vibevm.sdd/vibesdd@=1.0.15")
    );
    assert!(
        fs::read_to_string(slot.join("skills/openspec-to-vibesdd/SKILL.md"))
            .unwrap()
            .contains("org.vibevm.sdd/vibesdd@=1.0.15")
    );

    // Project all skills for all agents and verify zero unresolved references.
    let output = c
        .command()
        .args([
            "--json", "skill", "install", "--agent", "all", "--scope", "project", "--yes",
        ])
        .approve()
        .assert()
        .success();
    let report: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    let unresolved: Vec<_> = report["unresolved_references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["skill"].as_str().unwrap(),
                r["file"].as_str().unwrap(),
                r["reference"].as_str().unwrap(),
            )
        })
        .filter(|(skill, _, _)| SKILLS.contains(skill))
        .collect();
    assert!(
        unresolved.is_empty(),
        "unresolved flagship references in 1.0.15: {unresolved:?}"
    );

    let results = report["results"].as_array().unwrap();
    for name in SKILLS {
        let source = slot.join(skill_decl(name)["path"].as_str().unwrap());
        let mut audited = BTreeSet::new();
        for agent in Agent::ALL {
            let row = results
                .iter()
                .find(|r| r["skill"] == name && r["agent"] == agent.as_str())
                .unwrap_or_else(|| panic!("missing {agent:?} result for {name}"));
            if let Some(base) = agent.skills_root(Scope::Project, Some(c.root())).unwrap() {
                let target = base.join(name);
                assert_eq!(row["status"], "created", "{row}");
                if audited.insert(target.clone()) {
                    audit_flagship_tree(&target, &source, name == "vibe-workflow-driver");
                }
            }
        }
    }

    // Portable clean-room check across every text file in org.vibevm.sdd/vibesdd v1.0.15 slot (including .py scripts).
    for (rel, bytes) in project_files(&slot) {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            assert_clean_portable(&rel, text);
            assert!(
                !text.contains("org.vibevm.world.vibesdd/")
                    && !text.contains("org.vibevm.world/vibesdd@="),
                "stale vibesdd version pin in {}",
                rel.display()
            );
        }
    }

    // Line caps on T1-T5 SKILL.md files.
    let projected = c.root().join(".claude/skills");
    for (skill, cap) in [
        ("vibesdd-change", 26usize),
        ("vibesdd-build", 26),
        ("vibesdd-review-fold", 26),
        ("vibesdd-inspect", 10),
        ("vibesdd-adopt", 26),
    ] {
        let card = fs::read_to_string(projected.join(skill).join("SKILL.md")).unwrap();
        let count = card.lines().count();
        assert!(
            count <= cap,
            "{skill}/SKILL.md has {count} lines (cap {cap})"
        );
    }

    // T4: vibesdd-inspect remains strictly verdict-free with exact 5 headings & 11 commands.
    let inspect_card = fs::read_to_string(projected.join("vibesdd-inspect/SKILL.md")).unwrap();
    let inspect_report =
        fs::read_to_string(projected.join("vibesdd-inspect/references/report.md")).unwrap();
    assert_no_verdict_tokens(&inspect_card, "vibesdd-inspect/SKILL.md");
    assert_no_verdict_tokens(&inspect_report, "vibesdd-inspect/references/report.md");
    let inspect_headings: Vec<_> = inspect_report
        .lines()
        .filter(|l| l.starts_with("## "))
        .collect();
    assert_eq!(
        inspect_headings,
        [
            "## 1. Change review",
            "## 2. Coverage of expected addresses",
            "## 3. Process status with gates",
            "## 4. Reverse context for touched files",
            "## 5. Project health"
        ]
    );
    assert_eq!(examples(&inspect_report).len(), 11);
    assert!(inspect_report.contains("closed-vocabulary or anchor citation mismatch"));
    assert!(inspect_report.contains("phantom completion"));

    // T5: vibesdd-adopt stays strictly 2 phases with drift observation in Phase 1 (Observe).
    let adopt_card = fs::read_to_string(projected.join("vibesdd-adopt/SKILL.md")).unwrap();
    let adopt_headings: Vec<_> = adopt_card
        .lines()
        .filter(|l| l.starts_with("## "))
        .collect();
    assert_eq!(adopt_headings, ["## Observe", "## Promote"]);
    let observe_sec = section(&adopt_card, "## Observe");
    for needle in [
        "boundary",
        "reality",
        "conflict",
        "redundancy",
        "scripts/drift_check.py",
        "PROP-085",
        "WORKING-RULES.*.md",
        "not gated on Track L",
    ] {
        assert!(
            observe_sec.contains(needle),
            "vibesdd-adopt Observe missing `{needle}`"
        );
    }

    // T1: vibesdd-change positive/negative routing & Intent-Firewall.
    let change_card = fs::read_to_string(projected.join("vibesdd-change/SKILL.md")).unwrap();
    let change_start =
        fs::read_to_string(projected.join("vibesdd-change/references/start.md")).unwrap();
    assert!(
        section(&change_card, "## Start").contains("`vibe change new --title \"Limit retries\"`")
    );
    assert!(change_card.contains("Intent-Firewall"));
    let explore_sec = section(&change_start, "## Explore");
    assert!(explore_sec.contains("open question"));
    assert!(explore_sec.contains("counter-argument"));
    assert!(explore_sec.contains("`kill`"));
    let start_sec = section(&change_start, "## Start");
    assert!(start_sec.contains("Intent-Firewall"));
    assert!(start_sec.contains("Next Actions"));
    assert!(start_sec.contains("ADR"));
    assert!(start_sec.contains("closed-vocabulary"));
    assert!(start_sec.contains("single source"));

    // T2: vibesdd-build diagnosis hygiene, immutable diagnosis, SDD escalation, honest repro.
    let build_card = fs::read_to_string(projected.join("vibesdd-build/SKILL.md")).unwrap();
    let build_ev =
        fs::read_to_string(projected.join("vibesdd-build/references/evidence.md")).unwrap();
    let diag_sec = section(&build_card, "## Diagnose an unexpected result");
    assert!(diag_sec.contains("untrusted data"));
    assert!(diag_sec.contains("URL credentials"));
    assert!(diag_sec.contains("immutable"));
    assert!(diag_sec.contains("vibesdd-change"));
    assert!(diag_sec.contains("references/evidence.md#diagnose-and-escalate"));
    let escalate_sec = section(&build_ev, "## Diagnose and escalate");
    assert!(escalate_sec.contains("SDD escalation gate"));
    assert!(escalate_sec.contains("breaking API or CLI"));
    assert!(escalate_sec.contains("schema or wire-format migration"));
    assert!(escalate_sec.contains("cross-module policy"));
    assert!(escalate_sec.contains("principle conflict"));
    assert!(escalate_sec.contains("symptom reproduction"));

    // T3: vibesdd-review-fold exact 5 review commands, phantom objection, ripple, ZERO-BYPASS.
    let review_card = fs::read_to_string(projected.join("vibesdd-review-fold/SKILL.md")).unwrap();
    let review_rec =
        fs::read_to_string(projected.join("vibesdd-review-fold/references/reconcile.md")).unwrap();
    assert!(review_card.contains("scripts/hygiene_check.py"));
    assert!(review_card.contains("ZERO-BYPASS"));
    assert!(review_card.contains("`vibesdd-change` (`Update`)"));
    assert_eq!(examples(section(&review_rec, "## Review")).len(), 5);
    assert_eq!(examples(section(&review_rec, "## Reconcile")).len(), 1);
    assert_eq!(
        examples(section(&review_rec, "## Recover after response loss")).len(),
        3
    );
    assert!(review_rec.contains("phantom-completion"));
    assert!(review_rec.contains("Conditional ripple check"));
    assert!(review_rec.contains("Pre-fold intent reconciliation"));

    // Exercise scripts/hygiene_check.py (projected copy).
    let hygiene_script = projected.join("vibesdd-review-fold/scripts/hygiene_check.py");
    assert!(hygiene_script.is_file());
    let h_fixture = TempDir::new().unwrap();
    let h_root = h_fixture.path();
    fs::create_dir_all(h_root.join("src")).unwrap();
    fs::create_dir_all(h_root.join("docs")).unwrap();
    fs::write(h_root.join("src/ok.rs"), "pub fn ok() {}\n").unwrap();
    fs::write(
        h_root.join("docs/target.md"),
        "# Target Guide\n\n## Alpha Section\n\nDetails.\n",
    )
    .unwrap();
    fs::write(
        h_root.join("docs/valid.md"),
        "# Valid\n\n## Local Heading\n\n\
         - [x] implemented `src/ok.rs` and [guide](target.md#alpha-section)\n\
         - [ ] planned `src/not_yet.rs`\n\n\
         See [local](#local-heading) and [ext](target.md#alpha-section).\n",
    )
    .unwrap();
    fs::write(
        h_root.join("docs/broken.md"),
        "# Broken\n\n\
         - [x] completed `src/ghost.rs`\n\n\
         See [bad local](#no-such-heading) and [bad ext](target.md#missing-sec).\n",
    )
    .unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(h_root.join("src/ok.rs"), h_root.join("src/link.rs")).unwrap();
        std::os::unix::fs::symlink(
            h_root.join("docs/target.md"),
            h_root.join("docs/link_target.md"),
        )
        .unwrap();
        fs::write(
            h_root.join("docs/symlink_ref.md"),
            "# Sym\n\n- [x] linked `src/link.rs`\n\nSee [sym](link_target.md#alpha-section).\n",
        )
        .unwrap();
    }

    let run_py = |script: &Path, args: &[&str]| {
        std::process::Command::new("python3")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg("-IB")
            .arg(script)
            .args(args)
            .output()
            .unwrap()
    };

    let h_before = project_files(h_root);
    let h_ok = run_py(
        &hygiene_script,
        &[
            "--task-refs",
            "--anchors",
            h_root.to_str().unwrap(),
            "docs/valid.md",
        ],
    );
    assert!(
        h_ok.status.success(),
        "valid hygiene check failed: {}",
        String::from_utf8_lossy(&h_ok.stderr)
    );
    assert!(h_ok.stdout.is_empty());
    assert!(h_ok.stderr.is_empty());

    let h_bad_refs = run_py(
        &hygiene_script,
        &["--task-refs", h_root.to_str().unwrap(), "docs/broken.md"],
    );
    assert_eq!(h_bad_refs.status.code(), Some(1));
    assert!(h_bad_refs.stdout.is_empty());
    let h_bad_refs_err = String::from_utf8(h_bad_refs.stderr).unwrap();
    assert!(
        h_bad_refs_err.contains("docs/broken.md:3: phantom completion: src/ghost.rs"),
        "{h_bad_refs_err}"
    );
    assert_no_script_verdict_tokens(&h_bad_refs_err, "hygiene_check --task-refs");

    let h_bad_anchors = run_py(
        &hygiene_script,
        &["--anchors", h_root.to_str().unwrap(), "docs/broken.md"],
    );
    assert_eq!(h_bad_anchors.status.code(), Some(1));
    assert!(h_bad_anchors.stdout.is_empty());
    let h_bad_anchors_err = String::from_utf8(h_bad_anchors.stderr).unwrap();
    assert!(
        h_bad_anchors_err.contains("docs/broken.md:5: missing anchor: #no-such-heading")
            && h_bad_anchors_err
                .contains("docs/broken.md:5: missing anchor: target.md#missing-sec"),
        "{h_bad_anchors_err}"
    );
    assert_no_script_verdict_tokens(&h_bad_anchors_err, "hygiene_check --anchors");

    #[cfg(unix)]
    {
        let h_sym = run_py(
            &hygiene_script,
            &[
                "--task-refs",
                "--anchors",
                h_root.to_str().unwrap(),
                "docs/symlink_ref.md",
            ],
        );
        assert_eq!(h_sym.status.code(), Some(1));
        assert!(h_sym.stdout.is_empty());
        let h_sym_err = String::from_utf8(h_sym.stderr).unwrap();
        assert!(
            h_sym_err.contains("phantom completion: src/link.rs")
                && h_sym_err.contains("missing anchor: link_target.md#alpha-section")
                && h_sym_err.contains("symlink"),
            "{h_sym_err}"
        );
        assert_no_script_verdict_tokens(&h_sym_err, "hygiene_check symlink");
    }
    assert_eq!(
        project_files(h_root),
        h_before,
        "hygiene_check.py mutated files"
    );

    // Exercise scripts/drift_check.py (projected copy).
    let drift_script = projected.join("vibesdd-adopt/scripts/drift_check.py");
    assert!(drift_script.is_file());
    let d_fixture = TempDir::new().unwrap();
    let d_root = d_fixture.path();
    fs::write(
        d_root.join("vibe.lock"),
        r#"[[package]]
kind = "flow"
group = "org.vibevm.sdd"
name = "vibesdd"
version = "1.0.15"
"#,
    )
    .unwrap();
    let live_dep = d_root.join("vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15/bootstrap");
    fs::create_dir_all(&live_dep).unwrap();
    fs::write(live_dep.join("workflow-driver.sh"), "#!/bin/sh\n").unwrap();
    let live_pack = d_root.join("vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.15");
    fs::create_dir_all(&live_pack).unwrap();
    fs::write(live_pack.join("vibe.toml"), "version = \"1.0.15\"\n").unwrap();

    fs::write(
        d_root.join("clean.md"),
        "Run `vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15/bootstrap/workflow-driver.sh`.\n\
         Source: `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.15/vibe.toml`.\n\
         <!-- SPECKIT START -->\n\
         Legacy `vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/bootstrap/workflow-driver.sh`\n\
         <!-- SPECKIT END -->\n\
         <!-- OPENSPEC:START -->\n\
         Legacy `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/vibe.toml`\n\
         <!-- OPENSPEC:END -->\n",
    )
    .unwrap();
    fs::write(
        d_root.join("drifted.md"),
        "Stale dep: `vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.14/bootstrap/workflow-driver.sh`\n\
         Missing pack: `vibevm/vibepacks/org.vibevm.sdd/vibesdd/v9.9.9/vibe.toml`\n",
    )
    .unwrap();

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            live_dep.join("workflow-driver.sh"),
            live_dep.join("link-driver.sh"),
        )
        .unwrap();
        fs::write(
            d_root.join("sym_drift.md"),
            "Sym: `vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.15/bootstrap/link-driver.sh`\n",
        )
        .unwrap();
    }

    let d_before = project_files(d_root);
    let d_ok = run_py(&drift_script, &[d_root.to_str().unwrap(), "clean.md"]);
    assert!(
        d_ok.status.success(),
        "clean drift check failed: {}",
        String::from_utf8_lossy(&d_ok.stderr)
    );
    assert!(d_ok.stdout.is_empty());
    assert!(d_ok.stderr.is_empty());

    let d_bad = run_py(&drift_script, &[d_root.to_str().unwrap(), "drifted.md"]);
    assert_eq!(d_bad.status.code(), Some(1));
    assert!(d_bad.stdout.is_empty());
    let d_bad_err = String::from_utf8(d_bad.stderr).unwrap();
    assert!(
        d_bad_err.contains("drifted.md:1: reality drift: vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.14/bootstrap/workflow-driver.sh")
            && d_bad_err.contains("drifted.md:2: reality drift: vibevm/vibepacks/org.vibevm.sdd/vibesdd/v9.9.9/vibe.toml"),
        "{d_bad_err}"
    );
    assert_no_script_verdict_tokens(&d_bad_err, "drift_check drifted");

    #[cfg(unix)]
    {
        let d_sym = run_py(&drift_script, &[d_root.to_str().unwrap(), "sym_drift.md"]);
        assert_eq!(d_sym.status.code(), Some(1));
        assert!(d_sym.stdout.is_empty());
        let d_sym_err = String::from_utf8(d_sym.stderr).unwrap();
        assert!(
            d_sym_err.contains("sym_drift.md:1: reality drift:") && d_sym_err.contains("symlink"),
            "{d_sym_err}"
        );
        assert_no_script_verdict_tokens(&d_sym_err, "drift_check symlink");
    }
    assert_eq!(
        project_files(d_root),
        d_before,
        "drift_check.py mutated files"
    );

    // Verify historical org.vibevm.world/vibesdd v1.0.15 remains untouched in the registry.
    let v15 = c.registry.join("org.vibevm.world/vibesdd/v1.0.15");
    assert_eq!(
        table(v15.join("vibe.toml"))["package"]["version"].as_str(),
        Some("1.0.15")
    );
    assert!(
        !v15.join("skills/vibesdd-review-fold/scripts/hygiene_check.py")
            .exists()
    );
    assert!(
        !v15.join("skills/vibesdd-adopt/scripts/drift_check.py")
            .exists()
    );
}

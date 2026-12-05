//! Exercise VibeSDD as an offline consumer, not as the registry host.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use vibe_test_support::UserScratch;

#[path = "trinity_w1_vibesdd/bridge.rs"]
mod bridge;

const PACKAGE: &str = "org.vibevm.world/vibesdd";
const SLOT: &str = "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.16";
const SKILLS: [&str; 6] = [
    "vibesdd-change",
    "vibesdd-build",
    "vibesdd-review-fold",
    "vibesdd-inspect",
    "vibesdd-adopt",
    "vibe-workflow-driver",
];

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
"flow:org.vibevm.world/vibesdd" = "=1.0.16"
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
            && row["group"].as_str() == Some("org.vibevm.world")
            && row["name"].as_str() == Some("vibesdd")
    });
    assert_eq!(locked.next().unwrap()["version"].as_str(), Some("1.0.16"));
    assert!(locked.next().is_none());

    let slot = consumer.root().join(SLOT);
    let manifest = table(slot.join("vibe.toml"));
    assert_eq!(
        manifest["compatibility"]["min_vibe_version"].as_str(),
        Some("1.0.14")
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
        strings(&["org.vibevm.world/multi-user-planning@1.0.14"])
    );
    let declarations = manifest["skill"].as_array().unwrap();
    assert_eq!(declarations.len(), SKILLS.len());
    assert_eq!(
        declarations
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(SKILLS)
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
    for file in [
        "bootstrap/principles.xml",
        "vibevm/vibespecs/processes/vibesdd.toml",
    ] {
        assert_eq!(
            fs::read(slot.join(file)).unwrap(),
            fs::read(provider.join("v1.0.15").join(file)).unwrap(),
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
            .join("v1.0.16")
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

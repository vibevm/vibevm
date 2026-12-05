//! Exercise VibeSDD as an offline consumer, not as the registry host.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use vibe_test_support::UserScratch;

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
    fn install() -> Self {
        let consumer = Self {
            project: TempDir::new().unwrap(),
            user: UserScratch::new(),
            registry: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../vibevm/vibepacks")
                .canonicalize()
                .unwrap(),
        };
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

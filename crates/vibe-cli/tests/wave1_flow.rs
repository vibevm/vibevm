#![deny(unsafe_code)]
mod foreign_consent;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE");

use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_specdoc::commonmark::{CommonMarkDoc, NodeKind};
use vibe_test_support::UserScratch;
use walkdir::WalkDir;

const PACKAGE: &str = "org.vibevm.world/vibesdd";
const SKILLS: [&str; 6] = [
    "vibesdd-change",
    "vibesdd-build",
    "vibesdd-review-fold",
    "vibesdd-inspect",
    "vibesdd-adopt",
    "vibe-workflow-driver",
];
const TRACKS: [&str; 5] = ["bridge", "upgrade", "deslop", "import", "adopt"];
const STARTER: &str = "vibevm/vibespecs/principles.xml";
const PROCESS: &str = "vibevm/vibespecs/processes/vibesdd.toml";
const METHOD: &str = "vibevm/vibespecs/flows/vibesdd/PROTOCOL.xml";
const REV: &str = "04a7a88ee48c460d3547cbfea075ed0f06b4e653";

fn ok(out: Output) -> Vec<u8> {
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

fn read(path: impl AsRef<Path>) -> Vec<u8> {
    fs::read(path.as_ref()).unwrap_or_else(|e| panic!("{:?}: {e}", path.as_ref()))
}

fn doc(path: &Path) -> toml::Table {
    fs::read_to_string(path).unwrap().parse().unwrap()
}

fn run(cmd: &mut assert_cmd::Command) -> Vec<u8> {
    ok(cmd.output().unwrap())
}

fn files(root: &Path) -> BTreeSet<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| !e.file_type().is_dir())
        .map(|e| {
            assert!(e.file_type().is_file(), "{e:?}");
            e.path().to_owned()
        })
        .collect()
}

fn frozen_inputs(repo: &Path) {
    let git = |args: &[&str]| run(assert_cmd::Command::new("git").current_dir(repo).args(args));
    let legacy = "vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14";
    let evals = "fixtures/vibesdd-evals";
    for (path, oid) in [
        (legacy, "78c4f625d684d3bdefe8b29af505a263520095d5"),
        (evals, "20363d6926aed6bd2a90fdae86687f92fc9b8ee2"),
    ] {
        let actual = git(&["rev-parse", &format!("{REV}:{path}")]);
        assert_eq!(String::from_utf8(actual).unwrap().trim(), oid);
    }
    for path in [
        legacy,
        evals,
        "vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml",
        "vibevm/vibespecs/common/PROP-092-vibesdd-lessons-evals-and-trials.xml",
    ] {
        let listing = String::from_utf8(git(&["ls-tree", "-rz", REV, "--", path])).unwrap();
        let mut expected = BTreeSet::new();
        for row in listing.split_terminator('\0') {
            let (meta, name) = row.split_once('\t').unwrap();
            let id = meta.split_whitespace().last().unwrap();
            let file = repo.join(name);
            assert!(
                read(&file) == git(&["cat-file", "blob", id]),
                "changed {name}"
            );
            expected.insert(file);
        }
        assert_eq!(files(&repo.join(path)), expected, "frozen inventory {path}");
    }
}

fn links(text: &str) -> Vec<String> {
    CommonMarkDoc::parse(text)
        .nodes()
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Link { destination, .. } | NodeKind::Image { destination, .. } => {
                let target = destination.split('#').next().unwrap();
                (!target.is_empty() && !target.contains("://")).then(|| target.to_owned())
            }
            _ => None,
        })
        .collect()
}

fn closure(projected: &Path, installed: &Path, source: &Path) -> BTreeSet<PathBuf> {
    let root = projected.canonicalize().unwrap();
    let mut pending = vec![PathBuf::from("SKILL.md")];
    let mut seen = BTreeSet::new();
    while let Some(file) = pending.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        let bytes = read(root.join(&file));
        assert_eq!(bytes, read(installed.join(&file)), "installed {file:?}");
        assert_eq!(bytes, read(source.join(&file)), "source {file:?}");
        for link in links(std::str::from_utf8(&bytes).unwrap()) {
            assert!(Path::new(&link).is_relative(), "{link}");
            let p = root
                .join(file.parent().unwrap())
                .join(link)
                .canonicalize()
                .unwrap();
            assert!(
                p.starts_with(root.join("references")),
                "escaped skill: {p:?}"
            );
            pending.push(p.strip_prefix(&root).unwrap().to_owned());
        }
    }
    assert_eq!(files(source), seen.iter().map(|p| source.join(p)).collect());
    seen
}

fn classification(recipe: &str) {
    let table = r#"| Source claim | Status and requirements |
|---|---|
| Code-backed behavior | Stage `spec/done`, `requires="implementation,verification"`; advance only on real edges and green witnesses. |
| Self-carried non-code norm | `spec/done` with the matching single kind: `specification`, `decision`, `research`, `plan` or `disposition`; retain the intended `audience`. |
| Documentation only | `doc/done` (self-carried), or `spec/done` with `requires="documentation"` and `audience`; classify every migrated live fact explicitly. |
| Machine schema | `spec/done` with owner-selected `specification,implementation,verification`, `specification,external` (nonempty `ref`) or `specification`. |
| Retirement or merge | `spec/void`, no `requires`; retain `heir` for a merge. Demotion retires the code claim or explicitly reclassifies it as `decision` or `specification`. |"#;
    assert!(recipe.contains(table), "incorrect classification table");
    for clause in [
        "FactStatus::parse",
        "ArtifactRequirements::parse_csv",
        "resolve_terminal",
        "`specification`, `implementation`, `verification`, `documentation`, `decision`, `research`, `plan`, `disposition`, `external`",
        "Do not emit `unclassified` migrated facts",
        "Preserve `requires`, `audience`, `action`, `actionstage` and `ref` across folds",
        "never attach `requires` to any `*/void` tombstone",
    ] {
        assert!(recipe.contains(clause), "missing recipe rule: {clause}");
    }
}

fn driver(projected: &Path, seen: &BTreeSet<PathBuf>) {
    let refs: BTreeSet<_> = TRACKS
        .into_iter()
        .chain(["antigravity-claude-antislop"])
        .map(|n| format!("references/{n}.md"))
        .collect();
    let entry = fs::read_to_string(projected.join("SKILL.md")).unwrap();
    assert_eq!(links(&entry).into_iter().collect::<BTreeSet<_>>(), refs);
    assert_eq!(seen.len(), 1 + refs.len());
    for track in TRACKS {
        classification(
            &fs::read_to_string(projected.join(format!("references/{track}.md"))).unwrap(),
        );
    }
}

fn guide(slot: &Path, xml: bool) {
    let readme =
        fs::read_to_string(slot.join(if xml { "README.xml" } else { "README.md" })).unwrap();
    let text = if xml {
        use vibe_specdoc::doc::Block;
        let doc = vibe_specdoc::from_xml(&readme).unwrap();
        doc.preamble
            .into_iter()
            .find_map(|n| match n.block {
                Block::Paragraph(unit) if unit.text.contains("bootstrap/workflow-driver.md") => {
                    Some(unit.text)
                }
                _ => None,
            })
            .unwrap()
    } else {
        readme
    };
    let dest = links(&text)
        .into_iter()
        .find(|p| p == "bootstrap/workflow-driver.md")
        .unwrap();
    let instructions = fs::read_to_string(slot.join(dest)).unwrap();
    for required in [
        "consumer root",
        "vibe workflow diagnose",
        "WF-UNSUPPORTED-TRACK",
        "vibe workflow start",
        "vibe workflow status",
        "vibe workflow next",
        "awaiting-owner",
        "decision sheet",
        "vibe workflow decide",
    ] {
        assert!(instructions.contains(required), "guide missing {required}");
    }
}

fn project(user: &UserScratch, root: &Path, slot: &Path, src: &Path, names: &[&str]) {
    let manifest = doc(&slot.join("vibe.toml"));
    let rows = manifest["skill"].as_array().unwrap();
    assert!(
        rows.iter()
            .map(|r| r["name"].as_str().unwrap())
            .eq(names.iter().copied())
    );
    let mut cmd = user.vibe();
    cmd.current_dir(root)
        .args(["--json", "skill", "install", "--assume-yes"])
        .args(["--agent", "claude", "--scope", "project"]);
    for name in names {
        cmd.args(["--skill", name]);
    }
    let receipt: Value = serde_json::from_slice(&run(foreign_consent::approve(&mut cmd))).unwrap();
    assert_eq!(receipt["unresolved_references"], json!([]));
    let results = receipt["results"].as_array().unwrap();
    assert_eq!(results.len(), rows.len());
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let rel = Path::new(row["path"].as_str().unwrap());
        let dest = root.join(".claude/skills").join(name);
        let result = results.iter().find(|r| r["skill"] == name).unwrap();
        assert_eq!(result["status"], "created", "{result}");
        assert_eq!(Path::new(result["path"].as_str().unwrap()), dest);
        let seen = closure(&dest, &slot.join(rel), &src.join(rel));
        if name == "vibe-workflow-driver" {
            driver(&dest, &seen);
        } else {
            let old = src
                .with_file_name("v1.0.14")
                .join("vibevm/vibespecs/skills")
                .join(name);
            for file in seen {
                assert_eq!(read(old.join(&file)), read(dest.join(file)));
            }
        }
    }
}

fn consumer(reg: &Path, version: &str, xml: bool) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let pin = format!("{PACKAGE}@={version}");
    let init = |name| {
        user.vibe()
            .current_dir(tmp.path())
            .args(["--offline", "init", name, "--group", "org.fixture"])
            .args(["--from-flow", &pin, "--registry"])
            .arg(reg)
            .output()
            .unwrap()
    };
    ok(init("demo"));
    let root = tmp.path().join("demo");
    let package = reg.join(PACKAGE);
    let legacy = package.join("v1.0.14");
    let src = package.join(format!("v{version}"));
    let slot = root
        .join("vibevm/vibedeps/org.vibevm.world.vibesdd")
        .join(version);
    let manifest = root.join("vibe.toml");
    let starter = root.join(STARTER);
    let original = read(legacy.join("bootstrap/principles.xml"));
    assert_eq!(read(&starter), original);
    let owned = b"<spec xmlns=\"https://vibevm.org/spec/1\"><title>Owned</title></spec>\n";
    fs::write(&starter, owned).unwrap();
    if xml {
        let mut m = doc(&manifest);
        m["project"]
            .as_table_mut()
            .unwrap()
            .insert("spec_format".into(), "xml".into());
        fs::write(&manifest, toml::to_string(&m).unwrap()).unwrap();
    }
    run(user
        .vibe()
        .current_dir(&root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(reg));
    assert_eq!(read(&starter), owned);
    let collision = tmp.path().join("collision").join(STARTER);
    fs::create_dir_all(collision.parent().unwrap()).unwrap();
    fs::write(&collision, owned).unwrap();
    let refused = init("collision");
    assert!(
        !refused.status.success()
            && String::from_utf8_lossy(&refused.stderr).contains("target-exists"),
        "{refused:?}"
    );
    assert_eq!(read(&collision), owned);
    assert_eq!(
        doc(&manifest)["project"]["process"].as_str(),
        Some("vibesdd")
    );
    let m = doc(&slot.join("vibe.toml"));
    let old = doc(&legacy.join("vibe.toml"));
    let mut expected = old;
    expected["package"]["version"] = version.into();
    expected.remove("skill");
    for (key, value) in expected {
        assert_eq!(m[&key], value, "{key}");
    }
    let process = m["process"][0]["path"].as_str().unwrap();
    assert_eq!(process, PROCESS);
    for file in [
        process,
        METHOD,
        "vibevm/vibespecs/flows/vibesdd/AUTHORING-GUIDE.xml",
        "bootstrap/principles.xml",
    ] {
        assert_eq!(read(slot.join(file)), read(legacy.join(file)));
    }
    let lock = doc(&root.join("vibe.lock"));
    let mut matches = lock["package"].as_array().unwrap().iter().filter(|p| {
        p["name"].as_str() == Some("vibesdd") && p["group"].as_str() == Some("org.vibevm.world")
    });
    let p = matches.next().unwrap();
    assert!(matches.next().is_none());
    assert_eq!(p["version"].as_str(), Some(version));
    let hash = p["content_hash"].as_str().unwrap();
    let digest = hash.strip_prefix("sha256:").unwrap();
    assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        doc(&slot.join(".vibe-slot.toml"))["source_hash"].as_str(),
        Some(hash)
    );
    let names = if version == "1.0.14" {
        &SKILLS[..5]
    } else {
        guide(&slot, xml);
        &SKILLS[..]
    };
    let router =
        fs::read_to_string(slot.join(m["boot_snippet"]["source"].as_str().unwrap())).unwrap();
    assert!(
        router.len() <= 500 && router.lines().count() == 1 && router.contains(&names.join(" "))
    );
    project(&user, &root, &slot, &src, names);
    hash.to_owned()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn two_release_skill_closures() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let reg = repo.join("vibevm/vibepacks").canonicalize().unwrap();
    frozen_inputs(repo);
    let old = consumer(&reg, "1.0.14", false);
    let mixed = consumer(&reg, "1.0.15", false);
    assert_ne!(old, mixed);
    assert_eq!(mixed, consumer(&reg, "1.0.15", true));
}

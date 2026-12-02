mod common;
use common::UserScratch;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

fn flow(registry: &Path, name: &str, requires: &str) {
    let package = registry.join("org.example").join(name).join("v1.0.0");
    let src = common::spec_rel(&format!("boot/{name}.md"));
    let lane = package.join(&src);
    fs::create_dir_all(lane.parent().unwrap()).unwrap();
    fs::write(package.join("vibe.toml"), format!("[package]\ngroup='org.example'\nname='{name}'\nkind='flow'\nversion='1.0.0'\n{requires}[boot_snippet]\nsource='{src}'\n")).unwrap();
    fs::write(
        lane,
        format!(
            "# {name} {{#{name}}}\n\n{name}_marker {}\n",
            "x".repeat(300)
        ),
    )
    .unwrap();
}

fn install(
    user: &UserScratch,
    project: &Path,
    registry: &Path,
    preview: bool,
    package: &str,
) -> Vec<Value> {
    let mut cmd = user.vibe();
    cmd.args(["install", "--json", "--path"])
        .arg(project)
        .arg("--registry")
        .arg(registry)
        .arg(package);
    if preview {
        cmd.args(["--plan-only", "--boot-delta"]);
    } else {
        cmd.arg("--assume-yes");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap()
}

type Snapshot = BTreeMap<String, Vec<u8>>;
fn snapshot(root: &Path, skip_top: Option<&str>) -> Snapshot {
    fn walk(root: &Path, dir: &Path, skip: Option<&str>, entries: &mut Snapshot) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if skip.is_some_and(|name| entry.file_name() == name) {
                continue;
            }
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if entry.file_type().unwrap().is_dir() {
                entries.insert(format!("{rel}/"), vec![]);
                walk(root, &path, None, entries);
            } else {
                entries.insert(rel, fs::read(path).unwrap());
            }
        }
    }
    let mut entries = BTreeMap::new();
    walk(root, root, skip_top, &mut entries);
    entries
}

fn assert_unchanged(label: &str, before: &Snapshot, after: &Snapshot) {
    let changed: BTreeSet<_> = before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    assert!(
        changed.is_empty(),
        "{label} paths changed during preview: {changed:?}"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-073#BOOT-DELTA-PREVIEW")]
fn boot_delta_preview_matches_real_install_and_leaves_project_unchanged() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let registry = tempfile::tempdir().unwrap();
    flow(registry.path(), "shared", "");
    for name in ["a", "b"] {
        flow(
            registry.path(),
            name,
            "[requires.packages]\n'org.example/shared'={version='=1.0.0',link='static'}\n",
        );
    }
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\ngroup='org.host'\nname='host'\nversion='1.0.0'\nspec_format='xml'\n",
    )
    .unwrap();
    install(
        &user,
        project.path(),
        registry.path(),
        false,
        "org.example/a@=1.0.0",
    );
    let p = snapshot(project.path(), None);
    let u = snapshot(&user.settings, Some("cache"));
    let preview = install(
        &user,
        project.path(),
        registry.path(),
        true,
        "org.example/b@=1.0.0",
    );
    assert_unchanged("project", &p, &snapshot(project.path(), None));
    assert_unchanged("settings", &u, &snapshot(&user.settings, Some("cache")));
    let plan = preview
        .iter()
        .find(|doc| doc["command"] == "install:plan")
        .expect("install plan");
    assert!(
        plan["boot_delta"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty()),
        "{plan}"
    );
    let applied = install(
        &user,
        project.path(),
        registry.path(),
        false,
        "org.example/b@=1.0.0",
    );
    let diff = applied
        .iter()
        .find(|doc| doc["command"] == "install:closure-diff")
        .expect("install closure diff");
    assert_eq!(plan["boot_delta"], diff["lanes"]);
}

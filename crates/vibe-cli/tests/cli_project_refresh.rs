//! A project refresh replaces bytes at the held source; it is not a version upgrade.
mod common;
use common::UserScratch;
use std::{fs, path::Path};
use vibe_core::manifest::Lockfile;

fn publish(reg: &Path, version: &str, body: &str) {
    let pkg = reg.join("org.demo/tool").join(format!("v{version}"));
    let spec = pkg.join(common::spec_rel("flows/tool"));
    fs::create_dir_all(&spec).unwrap();
    fs::write(spec.join("RULES.md"), body).unwrap();
    fs::write(
        pkg.join("vibe.toml"),
        format!("[package]\ngroup='org.demo'\nname='tool'\nkind='flow'\nversion='{version}'\n"),
    )
    .unwrap();
}
#[test]
fn refresh_keeps_held_version_and_only_updates_bytes_on_request() {
    let user = UserScratch::new();
    let reg = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    publish(reg.path(), "1.0.0", "first");
    fs::write(
        user.settings.join("registry.toml"),
        format!(
            "[[registry]]\nname='test'\ntype='localdir'\nurl='file://{}'\n",
            reg.path().display()
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let o = user
            .vibe()
            .args(args)
            .arg("--assume-yes")
            .arg("--path")
            .arg(project.path())
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        assert!(o.status.success(), "{args:?}: {text}");
        text
    };
    let lock = project.path().join("vibe.lock");
    let slot = project
        .path()
        .join(common::slot_dir("org.demo.tool", "1.0.0"))
        .join(common::spec_rel("flows/tool/RULES.md"));
    run(&["install", "org.demo/tool@^1.0.0"]);
    let original = fs::read(&lock).unwrap();
    let row = Lockfile::read(&lock).unwrap().packages.remove(0);
    assert_eq!(fs::read_to_string(&slot).unwrap(), "first");
    publish(reg.path(), "1.0.0", "second");
    for cmd in [
        vec!["install"],
        vec!["update", "org.demo/tool"],
        vec!["update", "--all"],
    ] {
        let note = run(&cmd);
        assert!(
            note.contains("--refresh") && note.contains(&row.content_hash.as_str()[..19]),
            "{note}"
        );
        assert_eq!(fs::read(&lock).unwrap(), original, "{cmd:?}");
        assert_eq!(fs::read_to_string(&slot).unwrap(), "first");
    }
    let review = run(&["update", "--all", "--refresh"]);
    for cell in ["Installed", "Target", "Action", "Source", "refresh"] {
        assert!(review.contains(cell), "{review}");
    }
    assert_eq!(fs::read_to_string(&slot).unwrap(), "second");
    let newer = Lockfile::read(&lock).unwrap().packages.remove(0);
    assert_ne!(newer.content_hash, row.content_hash);
    assert_eq!(newer.source_url, row.source_url);
    publish(reg.path(), "1.0.0", "third");
    publish(reg.path(), "1.1.0", "wrong version");
    run(&["install", "--refresh"]);
    let refreshed = Lockfile::read(&lock).unwrap().packages.remove(0);
    assert_eq!(refreshed.version, row.version);
    assert_ne!(refreshed.content_hash, newer.content_hash);
    assert_eq!(fs::read_to_string(&slot).unwrap(), "third");
    assert!(!run(&["install"]).contains("--refresh"));
    let upgrade = run(&["update", "--all"]);
    for cell in ["1.0.0", "1.1.0", "upgrade"] {
        assert!(upgrade.contains(cell), "{upgrade}");
    }
    publish(reg.path(), "1.2.0", "json upgrade");
    let out = user
        .vibe()
        .args(["update", "--all", "--json", "--assume-yes", "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    let docs = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<serde_json::Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(!docs.is_empty());
    assert_eq!(
        Lockfile::read(&lock).unwrap().packages[0]
            .version
            .to_string(),
        "1.2.0"
    );
}

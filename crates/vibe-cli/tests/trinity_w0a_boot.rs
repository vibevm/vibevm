//! Host boot membership follows the source policy across regeneration.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-BOOT");

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const PACKAGE: &str = "org.vibevm.world/git-conventional-commits";
const BOOT: &str = "vibevm/vibespecs/boot";
const AUTHORED: [(&str, &str); 3] = [
    ("00-core.md", "# Core instructions\n"),
    (
        "50-extra.xml",
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title>Extra instructions</title></spec>\n",
    ),
    ("90-user.md", "# User instructions\n"),
];

fn dialect(name: &str, edition: &str) -> String {
    format!(
        "[[project.sources]]\ndirectory='{name}'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='{name}'\nedition='{edition}'\nmount='{name}'\n"
    )
}

fn host_entries(root: &Path) -> Vec<String> {
    let index = fs::read_to_string(root.join(BOOT).join("INDEX.md")).unwrap();
    let parsed: toml::Value = toml::from_str(&index).unwrap();
    let mut paths: Vec<_> = parsed
        .get("entry")
        .into_iter()
        .flat_map(|entries| entries.as_array().unwrap())
        .map(|entry| entry["path"].as_str().unwrap())
        .filter(|path| !path.starts_with("vibevm/vibedeps/"))
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths
}

#[test]
fn boot_policy_survives_last_uninstall() {
    let native = format!(
        "[[project.sources]]\nfile='{BOOT}/50-extra.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
    );
    for (case, rows, files, admitted) in [
        ("absent", String::new(), &AUTHORED[..], &AUTHORED[..]),
        (
            "openspec",
            dialect("openspec", "2.2"),
            &AUTHORED[..],
            &AUTHORED[..],
        ),
        (
            "speckit",
            dialect("speckit", "1.4"),
            &AUTHORED[..],
            &AUTHORED[..],
        ),
        (
            "empty",
            "sources=[]\n".to_owned(),
            &AUTHORED[..],
            &AUTHORED[..0],
        ),
        ("native", native, &AUTHORED[..2], &AUTHORED[1..2]),
    ] {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        if matches!(case, "openspec" | "speckit") {
            fs::create_dir(root.join(case)).unwrap();
        }
        fs::write(
            root.join("vibe.toml"),
            format!("[project]\nname='host'\nversion='1.0.0'\n{rows}"),
        )
        .unwrap();
        let boot = root.join(BOOT);
        fs::create_dir_all(&boot).unwrap();
        for (name, body) in files {
            fs::write(boot.join(name), body).unwrap();
        }
        let expected: Vec<_> = admitted
            .iter()
            .map(|(name, _)| format!("{BOOT}/{name}"))
            .collect();
        cycle(&user, root, |action| {
            assert_eq!(host_entries(root), expected, "{case} after {action}");
            for (name, body) in files {
                assert_eq!(
                    fs::read(boot.join(name)).unwrap(),
                    body.as_bytes(),
                    "{case} {name} after {action}"
                );
            }
        });
    }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let bytes = entry
                .file_type()
                .is_file()
                .then(|| fs::read(entry.path()).unwrap());
            (entry.into_path(), bytes)
        })
        .collect()
}

/// Check the selected node without changing any file in the workspace.
fn check(user: &UserScratch, root: &Path, node: &Path, exit: Option<i32>, missing: &[&str]) {
    let before = snapshot(root);
    let output = user
        .vibe()
        .current_dir(node)
        .args(["check", "--json"])
        .output()
        .unwrap();
    assert_eq!(snapshot(root), before);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    if let Some(code) = exit {
        assert_eq!(output.status.code(), Some(code), "{report}");
    }
    let paths: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["check"] == "boot_index_missing_entry")
        .map(|f| {
            assert_eq!(f["severity"], "error");
            f["path"].as_str().unwrap()
        })
        .collect();
    assert_eq!(paths, missing, "{report}");
}

#[test]
fn check_names_missing_eligible_boot_path_without_lock() {
    let user = UserScratch::new();
    let selected = format!("{BOOT}/guide.note");
    let native = format!(
        "[[project.sources]]\nfile='{selected}'\nmedia='text/markdown'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n"
    );
    for (rows, explicit, member) in [
        (dialect("openspec", "2.2"), false, false),
        (native.clone(), true, false),
        (String::new(), false, true),
        (native, true, true),
    ] {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let node = if member {
            root.join("member")
        } else {
            root.to_owned()
        };
        fs::create_dir_all(&node).unwrap();
        let init = user
            .vibe()
            .current_dir(&node)
            .args(["init", "--name", "node", "--no-registry", "--unattended"])
            .output()
            .unwrap();
        assert!(init.status.success(), "{init:?}");
        let boot = node.join(BOOT);
        fs::create_dir(node.join("openspec")).unwrap();
        fs::write(
            node.join("vibe.toml"),
            format!("[project]\nname='node'\nversion='1.0.0'\n{rows}"),
        )
        .unwrap();
        let name = if explicit { "guide.note" } else { "guide.md" };
        fs::write(boot.join(name), "# Member instructions\n").unwrap();
        if explicit {
            fs::write(boot.join("excluded.xml"), "<broken").unwrap();
        }
        if member {
            fs::write(
                root.join("vibe.toml"),
                "[project]\nname='host'\nversion='1.0.0'\n[workspace]\nmembers=['member']\n",
            )
            .unwrap();
            fs::create_dir_all(root.join(BOOT)).unwrap();
            fs::write(root.join(BOOT).join(name), "# Root instructions\n").unwrap();
        }
        cycle(&user, root, |_| {});
        fs::remove_file(root.join("vibe.lock")).unwrap();
        let index = boot.join("INDEX.md");
        let intact = fs::read_to_string(&index).unwrap();
        let clean_exit = (!explicit).then_some(0);
        check(&user, root, &node, clean_exit, &[]);
        let rel = format!("{BOOT}/{name}");
        let expected = if member {
            format!("member/{rel}")
        } else {
            rel.clone()
        };
        let decoy = if member { rel } else { format!("other/{rel}") };
        let mut doc: toml::Value = toml::from_str(&intact).unwrap();
        let row = doc["entry"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row["path"].as_str() == Some(&expected))
            .unwrap();
        row["path"] = decoy.into();
        fs::write(&index, toml::to_string(&doc).unwrap()).unwrap();
        check(&user, root, &node, Some(1), &[&expected]);
        fs::write(index, intact).unwrap();
        check(&user, root, &node, clean_exit, &[]);
    }
}

fn cycle(user: &UserScratch, root: &Path, mut verify: impl FnMut(&str)) {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let boot = root.join(BOOT);
    for action in ["install", "reinstall", "uninstall"] {
        let mut cmd = user.vibe();
        cmd.current_dir(root).arg(action);
        match action {
            "install" => {
                cmd.arg(format!("{PACKAGE}@=1.0.13"))
                    .arg("--offline")
                    .arg("--registry")
                    .arg(&registry);
            }
            "reinstall" => {
                fs::remove_file(boot.join("INDEX.md")).unwrap();
                cmd.arg(".");
            }
            "uninstall" => {
                cmd.arg(PACKAGE);
            }
            _ => unreachable!(),
        }
        let output = cmd.arg("--assume-yes").output().unwrap();
        assert!(output.status.success(), "{action}: {output:?}");
        verify(action);
    }
}

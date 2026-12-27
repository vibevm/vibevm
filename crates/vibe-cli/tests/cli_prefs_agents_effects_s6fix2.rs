#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root.join("repo"))
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("VIBE_SETTINGS", root)
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env("VWT_CONFIG_PATH", root.join("config.toml"))
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("repo")).unwrap();
    for cmd in [
        "init -q -b main",
        "-c user.name=Test -c user.email=test@example.org commit -qm base --allow-empty",
        "worktree add -q -b external ../external",
    ] {
        assert!(
            Command::new("git")
                .current_dir(root.join("repo"))
                .args(cmd.split_whitespace())
                .status()
                .unwrap()
                .success()
        );
    }
    run(
        root,
        &["agents", "repo", "add", ".", "--name", "demo", "--json"],
    );
    tmp
}
#[test]
fn repo_settings_list_external_visibility() {
    let tmp = fixture();
    let root = tmp.path();
    let count = || {
        serde_json::from_str::<Value>(&run(root, &["wt", "list", "--json"])).unwrap()["worktrees"]
            .as_array()
            .unwrap()
            .len()
    };
    let set = |rule| {
        run(
            root,
            &[
                "agents",
                "repo",
                "set",
                "demo",
                "--external-worktree-visibility",
                rule,
                "--json",
            ],
        )
    };
    let prefs = |rule, layer| {
        run(
            root,
            &[
                "prefs",
                "set",
                "agents.repo.external_worktree_visibility",
                &format!("{{external='{rule}'}}"),
                "--layer",
                layer,
            ],
        )
    };
    let host = root.join("settings.toml");
    let local = root.join("repo/.vibe");
    fs::create_dir_all(&local).unwrap();
    fs::write(
        local.join("settings.toml"),
        "agents.repo.external_worktree_visibility={external='show'}",
    )
    .unwrap();
    assert_eq!(count(), 1);
    prefs("show", "L1");
    assert_eq!(count(), 2);
    set("hide");
    assert_eq!(count(), 1);
    set("show");
    assert_eq!(count(), 2);
    prefs("hide", "L3");
    assert_eq!(count(), 1);
    prefs("show", "L3");
    assert_eq!(count(), 2);
    for file in [host.clone(), local.join("settings.local.toml")] {
        let raw = fs::read_to_string(file).unwrap();
        assert!(!raw.contains("external_worktrees"), "{raw}");
    }
    set("inherit");
    let path = root.join("repo").canonicalize().unwrap();
    fs::write(&host,format!("[agents.general.external_worktrees]\nroots=[{{path={path:?},visibility='show'}},{{path='/other',visibility='hide'}}]" )).unwrap();
    assert_eq!(count(), 2);
    run(
        root,
        &[
            "agents",
            "repo",
            "set",
            "demo",
            "--upstream",
            "none",
            "--json",
        ],
    );
    assert_eq!(count(), 2);
    let after = fs::read_to_string(host).unwrap();
    assert!(
        after.contains("/other") && !after.contains("repo"),
        "{after}"
    );
}
#[test]
fn repo_settings_avatar_unlink() {
    let tmp = fixture();
    let root = tmp.path();
    let catalog = root.join("state/catalog.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
    let id = data["projects"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    for (label, custom, keep) in [
        (" acme/WEB ", false, false),
        ("other/repo", false, true),
        ("Acme/Web", true, true),
    ] {
        let row = &mut data["projects"][&id];
        row["forge_repo"] = json!("github.com/Acme/Web");
        row["forge_avatar"] = json!({"label":label});
        row["forge_avatar_url"] = json!("avatar");
        fs::write(&catalog, data.to_string()).unwrap();
        fs::write(
            root.join("config.toml"),
            "[[forge_repos]]\nrepo='github.com/acme/web'\nsign_in='first'",
        )
        .unwrap();
        if custom {
            fs::create_dir_all(root.join("repo/.vibe")).unwrap();
            fs::write(
                root.join("repo/.vibe/settings.local.toml"),
                "agents.repo.icon='AW'",
            )
            .unwrap();
        }
        run(
            root,
            &[
                "agents",
                "repo",
                "set",
                "demo",
                "--upstream",
                "none",
                "--json",
            ],
        );
        let result: Value = serde_json::from_slice(&fs::read(&catalog).unwrap()).unwrap();
        let actual = &result["projects"][&id];
        assert!(actual.get("forge_repo").is_none());
        for field in ["forge_avatar", "forge_avatar_url"] {
            assert_eq!(
                actual.get(field),
                if keep {
                    data["projects"][&id].get(field)
                } else {
                    None
                }
            );
        }
    }
}

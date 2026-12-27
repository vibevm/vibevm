#![deny(unsafe_code)]
use super::*;

#[test]
fn folder_removal_consent() {
    let r = Rig::new();
    let folder = r.0.path().join("keep");
    fs::create_dir(&folder).unwrap();
    r.json(&["project", "register", "keep"]);
    let rm = ["worktree", "rm", "keep"];
    let out = r.call(&rm);
    assert_eq!(out.status.code(), Some(8), "{out:?}");
    let plan: Value = serde_json::from_slice(&out.stderr).unwrap();
    let hash = plan["plan_hash"].as_str().unwrap();
    assert!(hash.starts_with("sha256:"));
    r.json(&["worktree", "rm", "keep", "--apply", hash]);
    assert!(folder.exists());
    r.json(&["project", "register", "keep"]);
    fs::create_dir_all(r.0.path().join(".vibe")).unwrap();
    fs::write(
        r.0.path().join(".vibe/settings.toml"),
        "[agents.workspaces]\nskip_delete_confirm=true",
    )
    .unwrap();
    assert!(
        !r.call(&["worktree", "rm", "keep", "--apply", "bad"])
            .status
            .success()
    );
    assert!(
        !r.command()
            .current_dir(&folder)
            .args(rm)
            .output()
            .unwrap()
            .status
            .success()
    );
    r.json(&rm);
    assert!(
        r.json(&["project", "list"])["result"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn registration_scope_and_remote_paths() {
    let r = Rig::new();
    let remote = r.call(&[
        "project",
        "setup-existing-folder",
        "--host",
        "ssh",
        "--path",
        ".",
    ]);
    assert!(
        String::from_utf8_lossy(&remote.stderr).contains("absolute --path"),
        "{remote:?}"
    );
    fs::create_dir(r.0.path().join("child")).unwrap();
    let old = r.json(&["project", "register", "child"]);
    let renamed = r.json(&["project", "update", "child", "--name", "new"]);
    assert_eq!(renamed["result"]["id"], old["result"]["id"]);
    assert_eq!(
        r.json(&["worktree", "show", "new"])["scope"]["host_omitted"],
        true
    );
    assert_eq!(r.json(&["worktree", "list"])["scope"]["local_only"], true);
    assert!(
        r.json(&["worktree", "list", "--host", "local"])
            .get("scope")
            .is_none()
    );
    r.json(&["project", "delete", "--project", "new"]);
    assert!(r.0.path().join("child").exists());
    assert!(
        r.json(&["project", "list"])["result"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
#[test]
fn repository_settings_roundtrip() {
    let r = Rig::new();
    let root = r.0.path();
    for args in ["init", "remote add origin https://github.com/acme/demo.git"] {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args.split_whitespace())
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let config = root.join("config.toml");
    fs::write(
        &config,
        r#"[[forge_repos]]
repo="github.com/acme/demo"
sign_in="first"
[[forge_repos]]
repo="github.com/acme/other"
sign_in="second"
"#,
    )
    .unwrap();
    r.json(&["repo", "add", ".", "--name", "demo"]);
    for flags in [
        "",
        "--upstream bad",
        "--external-worktree-visibility maybe",
        "--browser-profile work",
    ] {
        let cmd = format!("repo set --repo demo {flags}");
        assert!(
            !r.call(&cmd.split_whitespace().collect::<Vec<_>>())
                .status
                .success()
        );
    }
    for rule in ["show", "hide", "inherit"] {
        r.json(&[
            "repo",
            "set",
            "--repo",
            "demo",
            "--external-worktree-visibility",
            rule,
        ]);
        let show = r.json(&["repo", "show", "demo"]);
        assert_eq!(
            show["result"]["settings"]["external_worktree_visibility"],
            rule
        );
    }
    let out = r
        .command()
        .env("VWT_CONFIG_PATH", &config)
        .args(["repo", "set", "demo", "--upstream", "none", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let after = fs::read_to_string(config).unwrap();
    assert!(
        after.contains("acme/other") && !after.contains("acme/demo"),
        "{after}"
    );
    r.json(&["repo", "show", "demo"]);
}

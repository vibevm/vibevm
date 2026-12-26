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

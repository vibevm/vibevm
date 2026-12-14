//! Real-binary launch grammar and L1 persistence, with no inherited TTY or project.
use std::{
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::tempdir;
fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(args)
        .current_dir(root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}
fn error(out: Output) -> String {
    assert!(!out.status.success());
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    )
}
#[test]
fn vfs4_default_mode_cli_persists_without_project_or_tty_and_one_shot_does_not_overwrite() {
    let d = tempdir().unwrap();
    let p = d.path();
    let result = run(p, &["files", "--default-mode", "simple"]);
    assert!(result.status.success(), "{:?}", result);
    assert!(error(run(p, &["files", ".", "."])).contains("+full/+zen"));
    assert!(error(run(p, &["files", "+zen", ".", "."])).contains("terminal"));
    assert!(error(run(p, &["files", ".", "."])).contains("+full/+zen"));
}
#[test]
fn vfs4_files_non_tty_refuses_cleanly_handles_double_dash_plus_zen_and_rejects_simple_second_pane()
{
    let d = tempdir().unwrap();
    let p = d.path();
    assert!(error(run(p, &["files", "--", "+zen"])).contains("not a directory"));
    std::fs::create_dir(p.join("+zen")).unwrap();
    assert!(error(run(p, &["files", "--", "+zen"])).contains("terminal"));
    assert!(error(run(p, &["files", "+simple", ".", "."])).contains("+full/+zen"));
}
#[test]
fn vfs4_wt_worktree_and_tree_mode_precedence_chdir_and_conflict_rejection() {
    let d = tempdir().unwrap();
    let p = d.path();
    for cmd in ["wt", "worktree", "tree"] {
        let r = run(p, &[cmd, "--default-mode", "zen"]);
        assert!(r.status.success(), "{r:?}");
        assert!(
            !run(p, &[cmd, "+simple", "--default-mode", "zen"])
                .status
                .success()
        );
    }
    for cmd in ["wt", "worktree"] {
        assert!(error(run(p, &[cmd])).contains("Usage: vibe wt <command>"));
        for mode in ["+simple", "+full", "+zen"] {
            assert!(error(run(p, &[cmd, "-C", ".", mode])).contains("terminal"));
        }
        assert!(
            !run(p, &[cmd, "--default-mode", "full", "prune"])
                .status
                .success()
        );
    }
    assert!(
        !run(p, &["tree", "--default-mode", "wrong"])
            .status
            .success()
    );
}

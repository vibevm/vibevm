#![deny(unsafe_code)]
use super::*;
use vibe_wt::{WtEnv, repo_settings::Settings};

fn check_roster(path: &Path, sessions: &Value) -> Result<()> {
    for session in sessions.as_array().context("invalid roster")? {
        let cwd = Path::new(text(session, "cwd")?);
        ensure!(cwd.is_absolute(), "unknown session location");
        ensure!(
            !cwd.starts_with(path)
                && !cwd
                    .canonicalize()
                    .context("unknown session location")?
                    .starts_with(path),
            "live sessions in workspace"
        );
    }
    Ok(())
}
fn idle(path: &Path) -> Result<()> {
    if runtime::root()?.try_exists()? {
        ensure!(
            runtime::health(None)?["running"] == true,
            "daemon liveness unverifiable"
        );
        check_roster(path, &rpc("pty.roster", json!({}))?)?;
    }
    Ok(())
}
fn target(item: &Value) -> Result<PathBuf> {
    let path = Path::new(text(item, "path")?);
    ensure!(local(item) && path.is_absolute(), "invalid local workspace");
    let path = path.canonicalize()?;
    ensure!(
        !std::env::current_dir()?.canonicalize()?.starts_with(&path),
        "cannot remove own workspace"
    );
    Ok(path)
}
// Only the personal settings file may waive ordinary confirmation. An explicit
// approval must match even when the preference is enabled.
fn approve(p: &Value, plan: &Value) -> Result<()> {
    if p.get("apply").is_some() || !Settings::load(&WtEnv::from_process())?.skip_delete_confirm() {
        confirm_plan(p, plan)?;
    }
    Ok(())
}
pub(super) fn unregister(item: &Value, params: Option<&Value>) -> Result<Value> {
    let path = target(item)?;
    let id = text(item, "id")?;
    let snapshot = || -> Result<Value> {
        ensure!(target(item)? == path, "workspace path changed");
        let meta = fs::metadata(&path)?;
        ensure!(meta.is_dir(), "not a directory");
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            json!([meta.dev(), meta.ino()])
        };
        #[cfg(not(unix))]
        let identity = json!(meta.created()?);
        Ok(
            json!({"action":"unregister folder","registration":item,"path":path,"identity":identity}),
        )
    };
    let plan = snapshot()?;
    if let Some(p) = params {
        approve(p, &plan)?;
    }
    idle(&path)?;
    catalog(|data| {
        ensure!(
            data["projects"][id] == *item && snapshot()? == plan,
            "workspace changed"
        );
        data["projects"]
            .as_object_mut()
            .context("invalid projects")?
            .remove(id);
        Ok(json!({"removed":path,"unregistered":id,"files_preserved":true}))
    })
}
pub(super) fn remove(root: &Path, p: &Value, explicit: bool) -> Result<Value> {
    let id = text(p, "worktree")?;
    ensure!(
        !matches!(id, "active" | "current"),
        "explicit worktree required"
    );
    let item = select(rows(root)?, id, &std::env::current_dir()?, explicit)?;
    if item["kind"] == "folder" {
        return unregister(&item, Some(p));
    }
    ensure!(item["kind"] == "git", "unknown workspace kind");
    let path = target(&item)?;
    let repo = Repo::discover(root)?;
    let snapshot = || -> Result<Value> {
        ensure!(target(&item)? == path, "workspace path changed");
        let head = repo.git_checked(&path, &["rev-parse", "HEAD"])?;
        let gitdir = repo.git_checked(&path, &["rev-parse", "--absolute-git-dir"])?;
        let admin = Path::new(gitdir.trim());
        for marker in [
            "MERGE_HEAD",
            "REVERT_HEAD",
            "CHERRY_PICK_HEAD",
            "BISECT_START",
            "rebase-apply",
            "rebase-merge",
            "sequencer",
            "index.lock",
        ] {
            ensure!(
                !admin.join(marker).try_exists()?,
                "active Git state: {marker}"
            );
        }
        repo.git_checked(root, &["merge-base", "--is-ancestor", head.trim(), "HEAD"])
            .context("worktree HEAD is not merged into the selected root")?;
        Ok(json!({"action":"worktree rm","root":root,"worktree":path,"head":head,"gitdir":gitdir}))
    };
    let plan = snapshot()?;
    approve(p, &plan)?;
    idle(&path)?;
    ensure!(plan == snapshot()?, "worktree changed");
    repo.git_checked(
        root,
        &[
            "worktree",
            "remove",
            "--",
            path.to_str().context("invalid path")?,
        ],
    )?;
    Ok(json!({"removed":path}))
}
#[test]
fn roster_refuses_nested_and_unknown_sessions() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    assert!(check_roster(&path, &json!([{"cwd":path.join("nested")}])).is_err());
    assert!(check_roster(&path, &json!([{}])).is_err());
    assert!(check_roster(&path, &json!([])).is_ok());
}

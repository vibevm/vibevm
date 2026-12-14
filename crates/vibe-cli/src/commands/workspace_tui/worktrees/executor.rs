//! Invoke only the guarded library operations, once, on the immutable reviewed checkout.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{actions::*, *};
use anyhow::ensure;
use std::path::Path;
use vibe_wt::{MergeOptions, RemoveOptions, SwitchOptions, WtEnv};

pub(super) fn remove_options(mode: Removal) -> RemoveOptions {
    RemoveOptions {
        reparent: mode == Removal::Reparent,
        recursive: mode == Removal::Recursive,
        foreground: true,
        no_cd: true,
        force: false,
        force_delete: false,
        yes: false,
        is_tty: false,
        ..Default::default()
    }
}
impl WorktreeJobRequest {
    pub(in crate::commands::workspace_tui) fn execute(&self, env: &WtEnv) -> Result<String> {
        self.execute_inner(env)
            .map_err(crate::commands::wt::sanitize_wt_anyhow)
    }
    fn execute_inner(&self, env: &WtEnv) -> Result<String> {
        let repo = self.verify()?;
        let cwd = &self.target.canonical_path;
        self.check_cwd(&Path::new(".").canonicalize()?)?;
        Ok(match &self.operation {
            Operation::Create {
                branch,
                child,
                no_stash,
            } => {
                ensure!(
                    vibe_wt::is_valid_literal_branch_name(branch),
                    "Invalid literal branch name"
                );
                let report = vibe_wt::run_switch(
                    cwd,
                    env,
                    &SwitchOptions {
                        target: branch.clone(),
                        create: true,
                        require_new_branch: true,
                        child: *child,
                        no_stash: *no_stash,
                        defer_family_publish: *child,
                        no_cd: true,
                        is_tty: false,
                        ..Default::default()
                    },
                )?;
                if *child {
                    crate::commands::wt::hydrate_and_finalize_child(&repo, &report)?;
                }
                format!("Created {branch} at {}", report.target_path.display())
            }
            Operation::Merge { target, keep } => {
                ensure!(
                    !self.target.is_detached
                        && self.merge_target(&repo)? == *target
                        && self.target.expected_target_oid.is_some(),
                    "Merge target changed"
                );
                let r = vibe_wt::run_merge(
                    cwd,
                    env,
                    &MergeOptions {
                        expected_target_oid: self.target.expected_target_oid.clone(),
                        // Bind the reviewed branch as well as its OID: two refs may share a tip.
                        target: Some(target.clone()),
                        keep: *keep,
                        foreground: true,
                        is_tty: false,
                        ..Default::default()
                    },
                )?;
                format!(
                    "Merged {} -> {} at {}; {}",
                    r.source_branch,
                    r.target_branch,
                    r.new_target_oid,
                    r.preserved_reason
                        .as_deref()
                        .unwrap_or(if r.worktree_removed {
                            "source removed"
                        } else {
                            "source kept"
                        })
                )
            }
            Operation::PurgeNow => {
                let r = vibe_wt::ops_remove::run_remove_observed_with_purge(
                    cwd,
                    env,
                    &remove_options(Removal::Leaf),
                    None,
                    true,
                    None,
                )?;
                format!("Permanently removed {}", r.worktree_path.display())
            }
            Operation::Remove(mode) => {
                ensure!(
                    *mode != Removal::Leaf || self.descendants.is_empty(),
                    "Non-leaf removal requires an explicit subtree choice"
                );
                let r = vibe_wt::run_remove(cwd, env, &remove_options(*mode))?;
                format!(
                    "Removed {}; branch deleted: {}",
                    r.worktree_path.display(),
                    r.branch_deleted
                )
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn execute_formats_worktree_errors() -> Result<()> {
        use std::{
            process::Command,
            time::{Duration, Instant},
        };
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        for args in [
            vec!["init", "-qb", "main"],
            vec![
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--allow-empty",
                "-qm",
                "base",
            ],
        ] {
            ensure!(
                Command::new("git")
                    .current_dir(&root)
                    .args(args)
                    .status()?
                    .success()
            );
        }
        let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
        ensure!(app.refresh_worktrees(Some((root.join(".git"), root))));
        let start = Instant::now();
        while app.worktrees.focus.is_some() {
            app.probe_tick();
            ensure!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(5));
        }
        let job = app.lifecycle_request(WorktreeCommand::Remove)?;
        let msg = job.execute(&WtEnv::empty()).unwrap_err().to_string();
        assert!(
            msg.contains("Why:") && msg.contains("Fix:") && !msg.contains("spec://"),
            "{msg}"
        );
        Ok(())
    }
}
